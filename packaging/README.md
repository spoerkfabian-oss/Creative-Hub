# packaging/

`linux/`: files for the Linux packages, used by `scripts/make-linux-packages.sh`.

- `creative-hub.desktop`: the start-menu entry.
- `creative-hub.metainfo.xml`: the description that software centres show.

The Windows setup is described in `crates/hub-app/Cargo.toml` (`package.metadata.packager`).
