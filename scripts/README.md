# scripts/

- `make-linux-packages.sh <build>`: builds the `.deb`, `.rpm` and `.tar.gz` from
  `target/release/creative-hub`; needs `dpkg-deb` and `rpmbuild`. The workflow `installer.yml` runs it.
- `make-icon.py`: draws the app icon into `crates/hub-app/assets/`; needs Python with Pillow. Run it
  from the main folder, only after changing the drawing.
