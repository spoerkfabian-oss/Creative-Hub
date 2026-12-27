//! Creative Hub: starts the window.
//!
//! `--demo` shows stored release answers and made-up installs (no network);
//! `--screenshot <file.png>` saves the first complete frame and quits.

// No console window beside the hub on Windows; a debug build keeps it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use anyhow::{bail, Context as _};
use hub_app::app::{HubApp, Services};
use hub_app::computer::{real_time, Computer};
use hub_app::demo::DemoInstaller;
use hub_app::github::GithubSource;
use hub_app::system::RealSystem;
use hub_app::worker::{FolderPicker, Wanted};
use hub_core::source::MockSource;

/// The window's icon.
const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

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
fn folder_dialog() -> FolderPicker {
    Arc::new(|wanted| {
        let title = match wanted {
            Wanted::App(app) => format!("Where is {} installed?", app.name),
            Wanted::Backups => "Where shall backups go?".to_owned(),
            Wanted::Extra => "Which folder shall be backed up too?".to_owned(),
        };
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

/// Opens the window and waits until it is closed.
fn run() -> anyhow::Result<()> {
    let args = parse_args(std::env::args().skip(1))?;
    let services = if args.demo {
        demo_services()?
    } else {
        Services {
            source: Arc::new(GithubSource::default()),
            computer: Arc::new(Computer::real().context("your home folder is unknown")?),
            installer: Arc::new(RealSystem::default()),
            pick_folder: folder_dialog(),
        }
    };
    let system_frame = services.computer.store().settings().prefs().system_frame;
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
