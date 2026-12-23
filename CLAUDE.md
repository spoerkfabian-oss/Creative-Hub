# CLAUDE.md — Rules for this repo

You are building **Creative Hub**, a tiny, fast launcher in **Rust** for the owner's software suite
(Ungine, Musiton, Ambiton, Soundify, Timesaver): it shows each app's installed and newest build and
installs, updates and starts them. The owner does not program; you write all the code.
Read `ARCHITECTURE.md`, `ROADMAP.md` and `NOTES.md` before every session.

## Workflow
- Work phase by phase from `ROADMAP.md`. Never start phase N+1 while phase N's acceptance
  criteria are unmet.
- Small, logical commits (Conventional Commits: `feat:`, `fix:`, `refactor:`, `test:`, `docs:`).
- Before every commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` must pass.
- At the end of each phase: tick the boxes in `ROADMAP.md`, add a short entry to `NOTES.md`
  (what was built, decisions, known issues), push.
- Only ask the owner when a decision is irreversible (file format, licence, public API),
  costs money, or something is truly blocking. Otherwise decide and record it in `NOTES.md`.
- Agents: `planner` plans non-trivial tasks; always one `code-reviewer` after every change;
  all three reviewers (`team-review` skill) only when the owner asks; `coder-a` + `coder-b`
  (`pair-coding` skill) for big tasks or when the owner asks (owner decision 2026-12-23: the hub
  is built with the agents).
- Explain user-visible results in plain language (what to click to test it).

## Hard rules
- The window must stay responsive: never do network or disk work that can take long on the UI
  thread. Background threads report back over channels; the UI polls them every frame.
- Updates are safe or not at all: every download is checked against its SHA-256 before it is
  used; temporary files live in `%TEMP%` (Windows) or `~/.cache/creative-hub-update` with mode
  `700` (Linux), never in a shared `/tmp` folder; Linux packages install with `pkexec`.
- Never install over a running app: check first and ask the user to close it.
- Tests never use the real network, real clocks or `sleep`: release data comes from a mock
  source or stored JSON files.

## Code conventions
- Rust stable, edition 2021, version pinned in `rust-toolchain.toml`.
- Cargo workspace; crate boundaries as in `ARCHITECTURE.md`. `hub-core` never depends on the UI
  or on network code.
- Errors: `thiserror` in libraries, `anyhow` only in the app binary. No crashes on bad input
  (damaged JSON, missing files, no network): show a message instead.
- Public items get doc comments. No dead code, no commented-out code.
- IDs are typed (`AppId`), never raw indices across boundaries.
- The UI never changes state directly: it returns `Action`s that one place executes; headless
  UI tests check them.

## Platform
- Windows 10/11 x64 first, Linux (Ubuntu/Zorin, Fedora KDE) too. CI builds and tests both.

## Documentation
- Keep `README.md`, `ARCHITECTURE.md`, `ROADMAP.md` and `NOTES.md` current whenever behaviour,
  structure or decisions change. Every non-code folder has a short `README.md`.
- Documentation in English. Answers to the owner in German.
