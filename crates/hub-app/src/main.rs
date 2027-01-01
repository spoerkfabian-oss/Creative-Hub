//! Creative Hub: starts the window.
//!
//! `--background` runs without a window, as a symbol beside the clock;
//! `--demo` shows stored release answers and made-up installs (no network);
//! `--screenshot <file.png>` saves the first complete frame and quits.

// No console window beside the hub on Windows; a debug build keeps it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use anyhow::{bail, Context as _};
use hub_app::activity;
use hub_app::app::{HubApp, Services};
use hub_app::background::{self, Background, Turn};
use hub_app::computer::{real_time, settings_folder, Computer};
use hub_app::demo::DemoInstaller;
use hub_app::github::GithubSource;
use hub_app::job::Installer as _;
use hub_app::language::translate;
use hub_app::system::RealSystem;
use hub_app::worker::{FolderPicker, Wanted};
use hub_core::source::MockSource;

/// Longest time a window waits for the hub in the background to end.
const LONGEST_WAIT: Duration = Duration::from_secs(3);

/// The window's icon.
const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

/// The command line.
#[derive(Debug, Default)]
struct Args {
    demo: bool,
    screenshot: Option<PathBuf>,
    background: bool,
}

/// Reads the command line.
fn parse_args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {
    let mut parsed = Args::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => parsed.demo = true,
            background::ARG => parsed.background = true,
            "--screenshot" => {
                let path = args.next().context("--screenshot needs a .png file")?;
                parsed.screenshot = Some(PathBuf::from(path));
            }
            other => bail!(
                "unknown argument {other:?} (known: --background, --demo, --screenshot <file.png>)"
            ),
        }
    }
    if parsed.background && (parsed.demo || parsed.screenshot.is_some()) {
        bail!("--background shows no window and has no demo");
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
        .with_user(hub_app::demo::user_dirs(&root), real_time)
        .with_hub(Some(hub_app::demo::own_copy(&root)));
    Ok(Services {
        source: Arc::new(MockSource::demo()),
        computer: Arc::new(computer),
        installer: Arc::new(DemoInstaller {
            pause: Duration::from_millis(50),
        }),
        pick_folder: Arc::new(move |wanted| Some(hub_app::demo::picked_folder(&root, wanted))),
    })
}

/// The system's window for choosing a folder.
fn folder_dialog(computer: Arc<Computer>) -> FolderPicker {
    Arc::new(move |wanted| {
        let title = match wanted {
            Wanted::App(app) => format!("Where is {} installed?", app.name),
            Wanted::Backups => "Where shall backups go?".to_owned(),
            Wanted::Extra => "Which folder shall be backed up too?".to_owned(),
            Wanted::Package => "Where shall the .zip file go?".to_owned(),
        };
        let language = computer.store().settings().prefs().language;
        let title = translate(language, &title);
        rfd::FileDialog::new().set_title(title).pick_folder()
    })
}

/// Shows why the hub could not start: without a console nobody would see it otherwise.
fn show_problem(problem: &anyhow::Error) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Creative Hub")
        .set_description(format!("Creative Hub could not start: {problem:#}"))
        .show();
}

fn main() -> anyhow::Result<()> {
    let result = run();
    if let (Err(problem), false) = (&result, cfg!(debug_assertions)) {
        show_problem(problem);
    }
    result
}

/// The real network and computer.
fn real_services() -> anyhow::Result<Services> {
    let computer = Arc::new(Computer::real().context("your home folder is unknown")?);
    Ok(Services {
        source: Arc::new(GithubSource::default()),
        computer: computer.clone(),
        installer: Arc::new(RealSystem::default()),
        pick_folder: folder_dialog(computer),
    })
}

/// Runs without a window until the user quits or opens one. `program`: the hub's own file.
fn run_in_background(program: PathBuf) -> anyhow::Result<()> {
    let dir = settings_folder().context("your home folder is unknown")?;
    let Some(turn) = Turn::take(&dir, || std::thread::sleep(background::PAUSE))? else {
        return Ok(());
    };
    let app = HubApp::new(real_services()?, egui::Context::default());
    let open = move || {
        // The user sees that no window comes, and can start the hub as always.
        let _ = RealSystem::default().start(&program);
    };
    wait_in_background(Background::new(app, turn, Box::new(open)))
}

/// Goes on until the background may end.
#[cfg(not(windows))]
fn wait_in_background(mut background: Background) -> anyhow::Result<()> {
    background.show_symbol(ICON);
    while background.go_on() {
        std::thread::sleep(background::PAUSE);
    }
    Ok(())
}

/// Goes on until the background may end. Windows hands clicks on the symbol only to a program
/// that takes in its messages.
#[cfg(windows)]
fn wait_in_background(background: Background) -> anyhow::Result<()> {
    use winit::event::{StartCause, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::WindowId;

    struct Waiting(Background);

    impl winit::application::ApplicationHandler for Waiting {
        fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
            if cause == StartCause::Init {
                self.0.show_symbol(ICON);
            }
        }

        fn resumed(&mut self, _: &ActiveEventLoop) {}

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

        fn about_to_wait(&mut self, events: &ActiveEventLoop) {
            if !self.0.go_on() {
                events.exit();
            }
            let next = std::time::Instant::now() + background::PAUSE;
            events.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }

    let events = EventLoop::new()?;
    Ok(events.run_app(&mut Waiting(background))?)
}

/// Opens the window and waits until it is closed.
fn run() -> anyhow::Result<()> {
    let args = parse_args(std::env::args().skip(1))?;
    // Asked now: after an update Linux gives another path for the running program.
    let program = std::env::current_exe()?;
    if args.background {
        return run_in_background(program);
    }
    // Held while the window is open.
    let mut window = None;
    let services = if args.demo {
        demo_services()?
    } else {
        if let Some(dir) = settings_folder() {
            // Without it a background may run beside the window; that does no harm.
            window = background::window(&dir).ok();
            let start = Instant::now();
            // If it still installs something, both go on: they do not undo each other's changes.
            let _ = background::end(&dir, || {
                std::thread::sleep(Duration::from_millis(50));
                start.elapsed() < LONGEST_WAIT
            });
        }
        real_services()?
    };
    let prefs = services.computer.store().settings().prefs();
    let measured = (prefs.measure && !args.demo).then(|| {
        let build = services.computer.hub.as_ref().map(|h| h.build);
        let build = build.map_or(String::new(), |b| b.to_string());
        trace_client::set_program("Creative Hub", &build);
        // The last seconds before a crash stay on the disk; Timesaver shows and reports them.
        trace_client::enable_crash_memory();
        // Not `Session::live`: that one also starts the measuring, even of a Timesaver too old for
        // it. `HubApp::keep_measuring` does it. Without a session the hub works as always.
        let viewer = (Ipv4Addr::LOCALHOST, trace_client::DEFAULT_PORT).into();
        let config = trace_client::Config::default();
        let session = trace_client::Session::connect(viewer, config).ok()?;
        session.handle().register_thread("Window");
        activity::record_into(session.handle().clone());
        Some(session)
    });
    let system_frame = prefs.system_frame;
    let (after_tx, after_rx) = mpsc::channel();
    let (shot_tx, shot_rx) = mpsc::channel::<anyhow::Result<()>>();
    let screenshot = args.screenshot.clone();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_title("Creative Hub")
            // The name of the start-menu entry on Linux.
            .with_app_id("creative-hub")
            .with_icon(eframe::icon_data::from_png_bytes(ICON).context("damaged icon")?)
            .with_decorations(system_frame)
            .with_min_inner_size([520.0, 320.0])
            .with_inner_size([720.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Creative Hub",
        options,
        Box::new(move |cc| {
            let mut app = HubApp::new(services, cc.egui_ctx.clone());
            let _ = after_tx.send(app.after_window());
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
    drop(window);
    if let Some(session) = measured.flatten() {
        // Lost measurements do no harm.
        let _ = session.finish();
    }
    if !args.demo && after_rx.try_recv().is_ok_and(|wanted| wanted()) {
        std::process::Command::new(program)
            .arg(background::ARG)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("the hub could not go on in the background")?;
    }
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
        assert!(args(&["--background"]).unwrap().background);
        assert!(args(&["--background", "--demo"]).is_err());
        assert!(args(&["--what"]).is_err());
    }
}
