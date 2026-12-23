# Notes

## Owner decisions
- 2026-12-23: Creative Hub is written in Rust, Windows first, Linux too. Built with the agents (planner, coder-a + coder-b, code-reviewer).
- 2026-12-23: Licence MIT OR Apache-2.0 (like Musiton).

## Contracts with the app projects
- Each app writes `build.txt` (only the build number and a newline) next to its program, in every kind of install. Agreed with the Ambiton and Musiton sessions; still to be added in each app.
- Releases are tagged `build-<n>`; Ungine also publishes `v<version>` releases. SHA-256 comes from GitHub's asset `digest`, or from a `SHA256SUMS`/`SHA256SUMS.txt` file.

## Open issues
- Install folders and file names of Ungine, Ambiton, Soundify and Timesaver are partly guessed (`verified: false` in the catalog); confirm with each project before phase 2.
- `releases/latest` skips pre-releases: check that Ungine's `build-<n>` releases are not pre-releases.

## Technical decisions
- Release files are matched by prefix + suffix; an empty suffix means the exact name (so `Musiton-setup.exe` does not match `Musiton-setup.exe.sig`).
- Tags: `build-<n>`, `v<major>.<minor>[.<patch>][-<prerelease>]`, optionally ending `-build.<n>`. Only a build number is compared; a semver-only release shows its version but offers no update.
- A fresh Windows install takes the setup file, or the portable zip when the release has no setup.
- Installs found outside the package folder on Linux, or by hand, are "Unmanaged": shown, never updated by the hub.
- `build.txt` may start with a UTF-8 BOM (Notepad, PowerShell 5).

## History
- 2026-12-23: phase 0 (workspace, CI, docs, agents).
- 2026-12-23: phase 1 (coder-a: hub-core; coder-b: hub-app; cross-reviewed): cards, local status, release query, `--demo`, `--screenshot`. 45 + 20 tests.
