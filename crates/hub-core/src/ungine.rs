//! Ungine's editor can open with one of its windows in front.

use crate::install::Installed;

/// Arguments that open the editor with the terrain window in front. Without a project it first
/// asks for one.
pub const TERRAIN: [&str; 2] = ["--window", "terrain"];

/// The first released build that knows them.
const SINCE: u64 = 77;

/// Whether the `installed` Ungine can open with the terrain window in front.
pub fn has_terrain(installed: &Installed) -> bool {
    matches!(installed, Installed::Installed { build: Some(build), .. } if *build >= SINCE)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::install::InstallKind;

    #[test]
    fn only_builds_that_surely_know_it() {
        for (build, knows) in [(None, false), (Some(76), false), (Some(77), true)] {
            let installed = Installed::Installed {
                dir: PathBuf::from("Ungine"),
                build,
                kind: InstallKind::Setup,
            };
            assert_eq!(has_terrain(&installed), knows, "{build:?}");
        }
        assert!(!has_terrain(&Installed::NotInstalled));
    }
}
