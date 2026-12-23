//! Creative Hub: starts the window.
//!
//! `--demo` shows stored release answers and made-up installs (no network);
//! `--screenshot <file.png>` saves the first complete frame and quits.

// No console window next to the released program; a debug build keeps it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use anyhow::{bail, Context as _};
use hub_app::app::{HubApp, Services};
use hub_app::computer::Computer;
use hub_app::demo::DemoInstaller;
use hub_app::github::GithubSource;
use hub_app::own_update;
use hub_app::system::RealSystem;
use hub_app::worker::FolderPicker;
use hub_core::source::MockSource;

/// The command line.
#[derive(Debug, Default)]
struct Args {
    demo: bool,
    screenshot: Option<PathBuf>,
}

/// Reads the command line.
fn parse_args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => parsed.demo = true,
            "--screenshot" => {
                let path = args.next().context("--screenshot needs a .png file")?;
                parsed.screenshot = Some(PathBuf::from(path));
            }
            other => bail!("unknown argument {other:?} (known: --demo, --screenshot <file.png>)"),
        }
    }
    Ok(parsed)
}

/// Writes `image` as a PNG file.
fn save_png(image: &egui::ColorImage, path: &Path) -> anyhow::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let [w, h] = image.size;
    let mut encoder = png::Encoder::new(file, u32::try_from(w)?, u32::try_from(h)?);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    writer.write_image_data(&bytes)?;
    Ok(())
}

/// The made-up services of `--demo`.
fn demo_services() -> anyhow::Result<Services> {
    let root = hub_app::demo::default_root().context("no folder for the demo")?;
    let env = hub_app::demo::prepare(&root)
        .with_context(|| format!("could not prepare the demo in {}", root.display()))?;
    let computer = Computer::new(env, Some(root.join("work")), root.join("settings.json"))
        .with_own(hub_app::demo::own_folder(&root), Some(1));
    Ok(Services {
        source: Arc::new(MockSource::demo()),
        computer: Arc::new(computer),
        installer: Arc::new(DemoInstaller {
            pause: Duration::from_millis(50),
        }),
        pick_folder: Arc::new(move |app| Some(hub_app::demo::chosen_folder(&root, app))),
    })
}

/// This computer, with the running hub on it.
fn real_computer() -> anyhow::Result<Computer> {
    let computer = Computer::real().context("your home folder is unknown")?;
    let exe = std::env::current_exe().ok();
    // Without its folder the hub only does not update itself.
    Ok(match exe.as_deref().and_then(Path::parent) {
        Some(dir) => computer.with_own(dir.to_path_buf(), own_update::current_build()),
        None => computer,
    })
}

/// The system's window for choosing a folder.
fn folder_dialog() -> FolderPicker {
    Arc::new(|app| {
        rfd::FileDialog::new()
            .set_title(format!("Where is {} installed?", app.name))
            .pick_folder()
    })
}

/// Tells the user why the program ends: in a window where it has no console.
fn main() -> anyhow::Result<()> {
    let result = run();
    if let (Err(e), true) = (&result, cfg!(all(windows, not(debug_assertions)))) {
        show_message(&format!("{e:#}"));
    }
    result
}

/// Shows `text` in the system's own window.
fn show_message(text: &str) {
    rfd::MessageDialog::new()
        .set_title("Creative Hub")
        .set_description(text)
        .show();
}

/// The whole program: the window, or the helper of the hub's own update.
fn run() -> anyhow::Result<()> {
    let mut raw = std::env::args_os().skip(1);
    if raw.next().is_some_and(|arg| arg == own_update::APPLY) {
        return own_update::run_helper(raw);
    }
    let args = parse_args(std::env::args().skip(1))?;
    let services = if args.demo {
        demo_services()?
    } else {
        let computer = real_computer()?;
        if computer.own_update_runs() {
            // No window to click away: the helper waits until every hub is closed, and starts
            // the new one itself.
            eprintln!("Creative Hub is being updated and starts by itself afterwards.");
            return Ok(());
        }
        Services {
            source: Arc::new(GithubSource::default()),
            computer: Arc::new(computer),
            installer: Arc::new(RealSystem::default()),
            pick_folder: folder_dialog(),
        }
    };
    let (shot_tx, shot_rx) = mpsc::channel::<anyhow::Result<()>>();
    let screenshot = args.screenshot.clone();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("Creative Hub")
            .with_inner_size([720.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Creative Hub",
        options,
        Box::new(move |cc| {
            let mut app = HubApp::new(services, cc.egui_ctx.clone());
            if let Some(path) = screenshot {
                let ctx = cc.egui_ctx.clone();
                app = app.with_screenshot(Box::new(move |image| {
                    let _ = shot_tx.send(save_png(&image, &path));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }));
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("the window could not be opened: {e}"))?;
    if let Some(path) = args.screenshot {
        shot_rx
            .try_recv()
            .context("the window closed before the screenshot was taken")?
            .with_context(|| format!("could not save {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> anyhow::Result<Args> {
        parse_args(list.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn the_command_line_is_read() {
        let parsed = args(&["--demo", "--screenshot", "shot.png"]).unwrap();
        assert!(parsed.demo);
        assert_eq!(parsed.screenshot, Some(PathBuf::from("shot.png")));
        assert!(args(&["--screenshot"]).is_err());
        assert!(args(&["--what"]).is_err());
    }
}
