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

## History
- 2026-12-23: phase 0 (workspace, CI, docs, agents).
