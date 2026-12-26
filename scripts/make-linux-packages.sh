#!/usr/bin/env bash
# Builds the Linux packages from target/release/creative-hub into target/packages, under the
# names that `catalog::HUB` expects:
#   CreativeHub-linux-amd64.deb      (Ubuntu, Zorin, Mint, Debian)
#   CreativeHub-linux-x86_64.rpm     (Fedora)
#   CreativeHub-linux-x86_64.tar.gz  (portable folder, any distribution)
# Usage: scripts/make-linux-packages.sh <build number>   (needs dpkg-deb and rpmbuild)
set -euo pipefail

cd "$(dirname "$0")/.."
build="${1:?usage: scripts/make-linux-packages.sh <build number>}"
base="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
version="$base.$build"
out="$PWD/target/packages"
work="$PWD/target/linux-pkg"

rm -rf "$work"
mkdir -p "$out" "$work"
strip -o "$work/creative-hub" target/release/creative-hub
echo "$build" > "$work/build.txt"

# The installed file tree, shared by both packages.
stage() {
    local dest="$1"
    install -Dm755 "$work/creative-hub" "$dest/opt/creative-hub/creative-hub"
    install -Dm644 "$work/build.txt" "$dest/opt/creative-hub/build.txt"
    mkdir -p "$dest/usr/bin"
    ln -s /opt/creative-hub/creative-hub "$dest/usr/bin/creative-hub"
    install -Dm644 packaging/linux/creative-hub.desktop \
        "$dest/usr/share/applications/creative-hub.desktop"
    install -Dm644 packaging/linux/creative-hub.metainfo.xml \
        "$dest/usr/share/metainfo/io.github.spoerkfabian_oss.CreativeHub.metainfo.xml"
    install -Dm644 crates/hub-app/assets/icon-256.png \
        "$dest/usr/share/icons/hicolor/256x256/apps/creative-hub.png"
    install -Dm644 -t "$dest/usr/share/doc/creative-hub" LICENSE-MIT LICENSE-APACHE \
        crates/hub-app/assets/fonts/OFL.txt
}

# Refreshes the menu and icon caches after installing and removing.
caches='command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true'

# --- .deb ---
deb="$work/deb"
stage "$deb"
size="$(du -sk "$deb" | cut -f1)"
mkdir "$deb/DEBIAN"
# The window libraries are loaded while the program runs, so no tool finds them.
cat > "$deb/DEBIAN/control" <<CONTROL
Package: creative-hub
Version: $version
Architecture: amd64
Maintainer: Creative Hub <creative-hub@users.noreply.github.com>
Installed-Size: $size
Section: utils
Priority: optional
Homepage: https://github.com/spoerkfabian-oss/Creative-Hub
Depends: libc6 (>= 2.35), libgcc-s1, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1, libegl1, libgl1
Recommends: xdg-desktop-portal, zenity, pkexec | policykit-1, libnotify-bin
Description: Creative Hub - launcher for the Creative suite
 Shows which apps of the suite are installed and which build is the newest, and
 installs, updates and starts them.
CONTROL
for name in postinst postrm; do
    printf '#!/bin/sh\nset -e\n%s\n' "$caches" > "$deb/DEBIAN/$name"
    chmod 755 "$deb/DEBIAN/$name"
done
dpkg-deb -Zxz --root-owner-group --build "$deb" "$out/CreativeHub-linux-amd64.deb"

# --- .rpm ---
rpm="$work/rpm"
stage "$rpm/stage"
cat > "$rpm/creative-hub.spec" <<SPEC
Name:           creative-hub
Version:        $version
Release:        1
Summary:        Launcher for the Creative suite
License:        (MIT OR Apache-2.0) AND OFL-1.1
URL:            https://github.com/spoerkfabian-oss/Creative-Hub
BuildArch:      x86_64
AutoReqProv:    no
Requires:       glibc >= 2.35, libgcc, libxkbcommon-x11, libX11, libX11-xcb, libXcursor, libXi, libXrandr, libwayland-client, libwayland-cursor, libwayland-egl, libglvnd-egl, libglvnd-glx
Recommends:     xdg-desktop-portal, zenity, /usr/bin/pkexec, libnotify

%description
Shows which apps of the suite are installed and which build is the newest, and
installs, updates and starts them.

%install
cp -a $rpm/stage/. %{buildroot}/

%post
$caches

%postun
$caches

%files
/opt/creative-hub
/usr/bin/creative-hub
/usr/share/applications/creative-hub.desktop
/usr/share/metainfo/io.github.spoerkfabian_oss.CreativeHub.metainfo.xml
/usr/share/icons/hicolor/256x256/apps/creative-hub.png
%doc /usr/share/doc/creative-hub
SPEC
rpmbuild --quiet -bb --define "_topdir $rpm" --define "debug_package %{nil}" \
    --define "__strip /bin/true" --define "_build_id_links none" "$rpm/creative-hub.spec"
cp "$rpm"/RPMS/x86_64/*.rpm "$out/CreativeHub-linux-x86_64.rpm"

# --- .tar.gz ---
port="$work/CreativeHub"
install -Dm755 -t "$port" "$work/creative-hub"
install -m644 "$work/build.txt" LICENSE-MIT LICENSE-APACHE \
    crates/hub-app/assets/fonts/OFL.txt "$port/"
tar -czf "$out/CreativeHub-linux-x86_64.tar.gz" --owner=0 --group=0 -C "$work" CreativeHub
ls -l "$out"
