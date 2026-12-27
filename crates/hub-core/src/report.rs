//! The text of a problem report, ready to paste into a chat.

use crate::catalog::AppInfo;
use crate::install::{InstallKind, Installed, PackageSystem};

/// Most lines of an app's output in a report.
const LINES: usize = 40;

/// What a report tells.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// The app.
    pub app: &'a AppInfo,
    /// Its install.
    pub installed: &'a Installed,
    /// The newest release, as the card names it.
    pub newest: Option<&'a str>,
    /// Build of the running hub.
    pub hub: Option<u64>,
    /// Name of the system.
    pub system: &'a str,
    /// What the card says went wrong.
    pub message: Option<&'a str>,
    /// What the app wrote when the hub started it last.
    pub output: &'a str,
    /// The home folder: it holds the user's name and is replaced by `~`.
    pub home: Option<&'a str>,
}

/// The report about `facts`.
pub fn report(facts: &Facts<'_>) -> String {
    let installed = match facts.installed {
        Installed::NotInstalled => "not installed".to_owned(),
        Installed::Installed { build, kind, .. } => {
            let build = build.map_or("build unknown".to_owned(), |b| format!("build {b}"));
            format!("{build}, {}", kind_text(*kind))
        }
    };
    let hub = facts.hub.map_or("unknown".to_owned(), |b| b.to_string());
    let mut text = format!(
        "Problem with {} ({})\nInstalled: {installed}\nNewest: {}\nSystem: {}\nCreative Hub build: {hub}\n",
        facts.app.name,
        facts.app.repo,
        facts.newest.unwrap_or("unknown"),
        facts.system,
    );
    if let Some(message) = facts.message {
        text += &format!("Message: {message}\n");
    }
    let lines: Vec<&str> = facts.output.lines().collect();
    let last = &lines[lines.len().saturating_sub(LINES)..];
    if last.iter().any(|l| !l.trim().is_empty()) {
        text += &format!("Last output of the app:\n{}\n", last.join("\n"));
    }
    text += "What I did before it happened: ";
    match facts.home.filter(|h| h.len() > 1) {
        Some(home) => hide(text, home),
        None => text,
    }
}

/// `text` with every spelling of the folder `home` replaced by `~`: programs also write Windows
/// paths with doubled or forward slashes, or in other case.
fn hide(mut text: String, home: &str) -> String {
    for home in [
        home.replace('\\', r"\\"),
        home.replace('\\', "/"),
        home.to_owned(),
    ] {
        let home = home.to_ascii_lowercase();
        // Lower case letters of ASCII take as many bytes, so the places are the same.
        while let Some(at) = text.to_ascii_lowercase().find(&home) {
            text.replace_range(at..at + home.len(), "~");
        }
    }
    text
}

/// How an app was installed.
fn kind_text(kind: InstallKind) -> &'static str {
    match kind {
        InstallKind::Setup => "by its setup",
        InstallKind::Portable => "portable copy",
        InstallKind::ChosenFolder => "folder chosen by hand",
        InstallKind::LinuxPackage(PackageSystem::Rpm) => ".rpm package",
        InstallKind::LinuxPackage(_) => ".deb package",
        InstallKind::Unmanaged => "by hand",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{app, AppId};

    #[test]
    fn a_report_has_the_facts_but_not_the_users_name() {
        let output: String = (1..=50).map(|n| format!("line {n}\n")).collect();
        let installed = Installed::Installed {
            dir: "/opt/musiton".into(),
            build: Some(42),
            kind: InstallKind::LinuxPackage(PackageSystem::Deb),
        };
        let facts = Facts {
            app: app(AppId::Musiton).unwrap(),
            installed: &installed,
            newest: Some("build 43"),
            hub: Some(12),
            system: "Zorin OS 17",
            message: Some("cannot open /home/anna/song.mus"),
            output: &output,
            home: Some("/home/anna"),
        };
        let text = report(&facts);
        assert!(text.starts_with("Problem with Musiton (spoerkfabian-oss/Musiton)\n"));
        assert!(text.contains("Installed: build 42, .deb package\nNewest: build 43\n"));
        assert!(text.contains("Message: cannot open ~/song.mus\n"));
        assert!(text.contains("app:\nline 11\n") && text.contains("line 50\n"));
        assert!(!text.contains("anna"));

        let quiet = Facts {
            output: " \n",
            message: None,
            ..facts
        };
        let text = report(&quiet);
        assert!(!text.contains("Message") && !text.contains("output"));
    }

    #[test]
    fn every_spelling_of_the_home_folder_is_hidden() {
        let text = r#"C:\Users\Änna\a "C:\\Users\\Änna\\b" c:/users/Änna/c"#;
        assert_eq!(hide(text.to_owned(), r"C:\Users\Änna"), r#"~\a "~\\b" ~/c"#);
    }
}
