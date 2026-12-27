//! The hub without a window: a symbol beside the clock, the same checks, messages and automatic
//! updates as with a window.
//!
//! It never runs beside a window: whoever opens one asks the background to end, and the closed
//! window starts it again. Two small files in the settings folder arrange that.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::app::HubApp;
use crate::language::tr;
use crate::view::Action;

/// Command-line argument for the hub without a window.
pub const ARG: &str = "--background";
/// How often it looks whether there is something to do.
pub const PAUSE: Duration = Duration::from_millis(500);

/// Held as long as the hub runs in the background.
const LOCK: &str = "background.lock";
/// Exists while the background is asked to end.
const STOP: &str = "background.stop";

/// Shared by all open windows.
const WINDOW: &str = "window.lock";

/// Notes in the folder `dir` that a window is open, until the result is dropped. Do that before
/// [`end`]: then no background begins beside the window.
pub fn window(dir: &Path) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    let file = File::create(dir.join(WINDOW))?;
    file.lock_shared()?;
    Ok(file)
}

/// The right to run in the background; one program has it at a time.
#[derive(Debug)]
pub struct Turn {
    stop: PathBuf,
    /// Locked until it is dropped.
    _lock: File,
}

impl Turn {
    /// Takes the right, noted in the folder `dir`; `None` if another program has it or a window
    /// is open. One that was asked to end but still installs something is waited for: `wait`
    /// is called again and again.
    pub fn take(dir: &Path, mut wait: impl FnMut()) -> io::Result<Option<Self>> {
        fs::create_dir_all(dir)?;
        let lock = File::create(dir.join(LOCK))?;
        let stop = dir.join(STOP);
        while lock.try_lock().is_err() {
            if !stop.exists() {
                return Ok(None);
            }
            wait();
        }
        if File::create(dir.join(WINDOW))?.try_lock().is_err() {
            return Ok(None);
        }
        // Left over from a request that nobody took back.
        let _ = fs::remove_file(&stop);
        Ok(Some(Turn { stop, _lock: lock }))
    }

    /// Whether a window asks the background to end.
    fn is_over(&self) -> bool {
        self.stop.exists()
    }
}

/// Asks the hub in the background to end, and waits for it as long as `wait` says so; whether
/// none runs any more. An install it has begun it finishes first.
pub fn end(dir: &Path, mut wait: impl FnMut() -> bool) -> io::Result<bool> {
    let file = dir.join(LOCK);
    // It never ran here.
    if !file.exists() {
        return Ok(true);
    }
    let lock = File::create(file)?;
    let mut asked = false;
    while lock.try_lock().is_err() {
        if !asked {
            fs::write(dir.join(STOP), "")?;
            asked = true;
        }
        if !wait() {
            return Ok(false);
        }
    }
    if asked {
        // Not deleted means nothing: the next background deletes it.
        let _ = fs::remove_file(dir.join(STOP));
    }
    Ok(true)
}

/// The symbol beside the clock with its menu.
struct Symbol {
    icon: TrayIcon,
    open: MenuId,
    look: MenuId,
    quit: MenuId,
}

impl Symbol {
    /// Shows it; `picture`: a PNG file.
    fn show(picture: &[u8]) -> anyhow::Result<Self> {
        let picture = eframe::icon_data::from_png_bytes(picture)?;
        let icon = Icon::from_rgba(picture.rgba, picture.width, picture.height)?;
        let open = MenuItem::new(tr("Open Creative Hub"), true, None);
        let look = MenuItem::new(tr("Look for new builds"), true, None);
        let quit = MenuItem::new(tr("Quit"), true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &look, &quit])?;
        let icon = TrayIconBuilder::new()
            .with_id("creative-hub")
            .with_title("Creative Hub")
            .with_tooltip("Creative Hub")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()?;
        Ok(Symbol {
            icon,
            open: open.id().clone(),
            look: look.id().clone(),
            quit: quit.id().clone(),
        })
    }
}

/// The running hub without a window.
pub struct Background {
    app: HubApp,
    turn: Turn,
    symbol: Option<Symbol>,
    /// Opens the window.
    open: Box<dyn Fn()>,
    /// What the symbol says when the mouse is over it.
    text: String,
    /// It ends as soon as nothing is being installed.
    ending: bool,
}

impl Background {
    /// A hub without a window; `open` opens one.
    pub fn new(app: HubApp, turn: Turn, open: Box<dyn Fn()>) -> Self {
        Background {
            app: app.without_window(),
            turn,
            symbol: None,
            open,
            text: String::new(),
            ending: false,
        }
    }

    /// Shows the symbol with the PNG file `picture`. Some desktops have no place for one: the
    /// messages about new builds come all the same.
    pub fn show_symbol(&mut self, picture: &[u8]) {
        self.symbol = Symbol::show(picture).ok();
    }

    /// Does what there is to do; `false` once the program may end.
    pub fn go_on(&mut self) -> bool {
        self.app.step_without_window();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            let Some(symbol) = &self.symbol else {
                continue;
            };
            if event.id == symbol.open {
                // The window asks this program to end.
                (self.open)();
            } else if event.id == symbol.look {
                self.app.execute(Action::Refresh);
            } else if event.id == symbol.quit {
                self.ending = true;
            }
        }
        let text = self.app.news_text();
        if let Some(symbol) = self.symbol.as_ref().filter(|_| text != self.text) {
            // The desktop message says the same.
            let _ = symbol.icon.set_tooltip(Some(&text));
            self.text = text;
        }
        self.ending |= self.turn.is_over();
        !(self.ending && self.app.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_background_at_a_time_and_none_beside_a_window() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("creative-hub");
        assert!(end(&dir, || panic!("nothing to wait for")).unwrap());
        assert!(!dir.exists());

        let take = || Turn::take(&dir, || panic!("nothing to wait for")).unwrap();
        let turn = take().unwrap();
        assert!(take().is_none());
        assert!(!turn.is_over());
        // It installs something and does not end in time.
        assert!(!end(&dir, || false).unwrap());
        assert!(turn.is_over());

        let mut turn = Some(turn);
        let ended = end(&dir, || {
            assert!(turn.take().unwrap().is_over());
            true
        });
        assert!(ended.unwrap());
        assert!(!dir.join(STOP).exists());
        fs::write(dir.join(STOP), "").unwrap();
        let old = take().unwrap();
        assert!(!old.is_over(), "an old request");

        // The window is closed before the old background has ended: the new one waits for it.
        assert!(!end(&dir, || false).unwrap());
        let mut old = Some(old);
        let new = Turn::take(&dir, || drop(old.take())).unwrap().unwrap();
        assert!(!new.is_over());
        drop(new);

        // Of two windows only the last one leaves room for a background.
        let (one, two) = (window(&dir).unwrap(), window(&dir).unwrap());
        drop(one);
        assert!(take().is_none());
        drop(two);
        assert!(take().is_some());
    }
}
