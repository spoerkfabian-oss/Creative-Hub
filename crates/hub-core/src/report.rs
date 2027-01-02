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
    let installed = state(facts.installed);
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

/// The state of the hub and of every app, for questions about the hub itself; `apps`: each app
/// with its install (`None` = not looked for yet) and its newest release, as the card names it.
pub fn overview(
    hub: Option<u64>,
    system: &str,
    apps: &[(&AppInfo, Option<Installed>, String)],
) -> String {
    let hub = hub.map_or("unknown".to_owned(), |b| b.to_string());
    let mut text = format!("Creative Hub build: {hub}\nSystem: {system}\n");
    for (app, installed, newest) in apps {
        let installed = installed.as_ref().map_or("unknown".to_owned(), state);
        text += &format!("{}: {installed}; newest: {newest}\n", app.name);
    }
    text
}

/// Whether and how an app is installed.
fn state(installed: &Installed) -> String {
    match installed {
        Installed::NotInstalled => "not installed".to_owned(),
        Installed::Installed { build, kind, .. } => {
            let build = build.map_or("build unknown".to_owned(), |b| format!("build {b}"));
            format!("{build}, {}", kind_text(*kind))
        }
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
        let home: String = home.chars().flat_map(char::to_lowercase).collect();
        let mut hidden = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(first) = rest.chars().next() {
            if let Some(after) = without(rest, &home) {
                hidden.push('~');
                rest = after;
            } else {
                hidden.push(first);
                rest = &rest[first.len_utf8()..];
            }
        }
        text = hidden;
    }
    text
}

/// What follows `start`, written in lower case, at the start of `text`, whatever the case there.
fn without<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let mut wanted = start.chars();
    let mut rest = text.chars();
    while !wanted.as_str().is_empty() {
        // One letter may become several in lower case.
        if !rest
            .next()?
            .to_lowercase()
            .all(|c| wanted.next() == Some(c))
        {
            return None;
        }
    }
    Some(rest.as_str())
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
    fn the_overview_names_every_app() {
        let musiton = app(AppId::Musiton).unwrap();
        let ungine = app(AppId::Ungine).unwrap();
        let none = Some(Installed::NotInstalled);
        let apps = [
            (musiton, none, "build 43".to_owned()),
            (ungine, None, "checking".to_owned()),
        ];
        assert_eq!(
            overview(Some(12), "Zorin", &apps),
            "Creative Hub build: 12\nSystem: Zorin\nMusiton: not installed; newest: build 43\n\
             Ungine: unknown; newest: checking\n"
        );
    }

    #[test]
    fn every_spelling_of_the_home_folder_is_hidden() {
        let text = r#"C:\Users\Änna\a "C:\\Users\\Änna\\b" c:/users/Änna/c"#;
        assert_eq!(hide(text.to_owned(), r"C:\Users\Änna"), r#"~\a "~\\b" ~/c"#);
        // Also in another case, and with letters that take more bytes in the other case.
        assert_eq!(hide("c:/users/änna/c Ä".into(), r"C:\Users\Änna"), "~/c Ä");
        assert_eq!(hide("İ C:/USERS/İ/c".into(), r"C:\Users\İ"), "İ ~/c");
        assert_eq!(
            hide("C:/Users/Änn".into(), r"C:\Users\Änna"),
            "C:/Users/Änn"
        );
    }
}
