#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
cd "$root"
version="$(awk '/^\[workspace.package\]/{found=1;next} /^\[/{found=0} found && /^version = /{gsub(/"/, "", $3);print $3;exit}' Cargo.toml)"
arch="$(dpkg --print-architecture)"
case "$arch" in amd64|arm64) ;; *) echo "Unsupported Debian architecture: $arch" >&2; exit 2 ;; esac

cargo build --release --locked -p pdfcraft --bin carmine
if [ ! -f assets/models/text-detection.rten ]; then cargo xtask models; fi
printf '%s\n' \
  'f15cfb56bd02c4bf478a20343986504a1f01e1665c2b3a0ad66340f054b1b5ca  assets/models/text-detection.rten' \
  'e484866d4cce403175bd8d00b128feb08ab42e208de30e42cd9889d8f1735a6e  assets/models/text-recognition.rten' \
  | sha256sum --check --status
mkdir -p dist/release
stage="$root/dist/carmine-deb-root"
portable="$root/dist/Carmine-linux-$arch"
rm -rf "$stage" "$portable"
install -Dm755 target/release/carmine "$stage/usr/bin/carmine"
install -Dm644 assets/app-icon/carmine-256.png "$stage/usr/share/icons/hicolor/256x256/apps/local.carmine.app.png"
install -Dm644 assets/models/text-detection.rten "$stage/usr/share/carmine/models/text-detection.rten"
install -Dm644 assets/models/text-recognition.rten "$stage/usr/share/carmine/models/text-recognition.rten"
for file in LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md ATTRIBUTION.toml assets/brand/LICENSE-K-CORP.txt; do
  install -Dm644 "$file" "$stage/usr/share/doc/carmine/$(basename "$file")"
done
for file in assets/fonts/OFL-*.txt assets/models/*.LICENCE.txt; do
  install -Dm644 "$file" "$stage/usr/share/doc/carmine/$(basename "$file")"
done
if [ -n "${CRAFT_FONTS_DIR:-}" ]; then
  for file in "$CRAFT_FONTS_DIR"/fonts/*/OFL.txt; do
    [ -f "$file" ] || continue
    install -Dm644 "$file" "$stage/usr/share/doc/carmine/OFL-$(basename "$(dirname "$file")").txt"
  done
fi
for file in assets/icons/LICENSE-lucide.txt vendor/hayro-interpret/assets/LICENSE_FOXIT vendor/hayro-interpret/assets/CGATS_LICENSE.txt vendor/wgpu-hal/LICENSE.MIT vendor/wgpu-hal/LICENSE.APACHE; do
  install -Dm644 "$file" "$stage/usr/share/doc/carmine/$(basename "$file")"
done
for file in assets/fonts/*.ttf; do
  install -Dm644 "$file" "$stage/usr/share/carmine/fonts/$(basename "$file")"
done
mkdir -p "$stage/usr/share/applications"
cat >"$stage/usr/share/applications/local.carmine.app.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Carmine
GenericName=PDF Editor
Comment=Offline PDF fill and sign
Exec=carmine %U
TryExec=carmine
Icon=local.carmine.app
Terminal=false
StartupNotify=true
Categories=Office;Viewer;
MimeType=application/pdf;
DESKTOP
if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate "$stage/usr/share/applications/local.carmine.app.desktop"
fi
mkdir -p "$stage/DEBIAN"
installed_size="$(du -sk "$stage/usr" | cut -f1)"
cat >"$stage/DEBIAN/control" <<CONTROL
Package: carmine
Version: $version
Section: graphics
Priority: optional
Architecture: $arch
Maintainer: Carmine contributors <noreply@localhost>
Installed-Size: $installed_size
Depends: libc6 (>= 2.39), libgcc-s1, libxkbcommon0, libvulkan1 | libegl1
Recommends: libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2, mesa-vulkan-drivers
Description: Offline desktop PDF editor
 Carmine reads, annotates, fills, signs, and organizes PDF files locally.
CONTROL
for file in LICENSE-MIT LICENSE-APACHE NOTICE FORK.md; do
  cp "vendor/carmine-docconv/$file" "$stage/usr/share/doc/carmine/carmine-docconv-$file"
done
deb="$root/dist/release/Carmine-$version-linux-$arch.deb"
dpkg-deb --build --root-owner-group "$stage" "$deb"
mkdir -p "$portable/models" "$portable/fonts" "$portable/licenses"
install -m755 target/release/carmine "$portable/carmine"
cp assets/models/*.rten "$portable/models/"
cp assets/fonts/*.ttf "$portable/fonts/"
cp assets/fonts/OFL-*.txt assets/models/*.LICENCE.txt LICENSE-MIT LICENSE-APACHE NOTICE ATTRIBUTION.md ATTRIBUTION.toml assets/brand/LICENSE-K-CORP.txt "$portable/licenses/"
if [ -n "${CRAFT_FONTS_DIR:-}" ]; then
  for file in "$CRAFT_FONTS_DIR"/fonts/*/OFL.txt; do
    [ -f "$file" ] || continue
    cp "$file" "$portable/licenses/OFL-$(basename "$(dirname "$file")").txt"
  done
fi
cp assets/icons/LICENSE-lucide.txt vendor/hayro-interpret/assets/LICENSE_FOXIT vendor/hayro-interpret/assets/CGATS_LICENSE.txt vendor/wgpu-hal/LICENSE.MIT vendor/wgpu-hal/LICENSE.APACHE "$portable/licenses/"
printf '%s\n' 'Carmine is an offline desktop PDF editor.' 'Run ./carmine, then open or drop a PDF.' 'Documents stay on your device. No network is required.' >"$portable/README.txt"
cp "$stage/usr/share/doc/carmine"/carmine-docconv-* "$portable/licenses/"
tar -C "$root/dist" -czf "$root/dist/release/Carmine-$version-linux-$arch.tar.gz" "$(basename "$portable")"
"$portable/carmine" --version
dpkg-deb --info "$deb"
printf 'Built %s\n' "$deb"

if [[ "$arch" == amd64 ]]; then
work="$root/dist"
payload="$stage"
dest="$work/release"
size="$installed_size"
url=https://kcorp404.github.io/CarminePDF/
# Fedora. Let rpmbuild inspect the linked libraries and add the dlopen dependencies.
mkdir -p "$work/rpm"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
cat > "$work/carmine.spec" <<EOF
Name: carmine
Version: $version
Release: 1
Summary: Carmine PDF editor
License: MIT OR Apache-2.0
URL: $url
Requires: glibc >= 2.39, libglvnd-glx, libglvnd-egl, libxkbcommon, libX11, libwayland-client
Recommends: xdg-desktop-portal
%description
Offline PDF editing, annotations and forms.
%install
mkdir -p "%{buildroot}"
cp -a "$payload/usr" "%{buildroot}/"
%files
/usr/bin/carmine
/usr/share/applications/local.carmine.app.desktop
/usr/share/icons/hicolor/256x256/apps/local.carmine.app.png
/usr/share/carmine
/usr/share/doc/carmine
EOF
rpmbuild -bb --define "_topdir $work/rpm" --define '_build_id_links none' "$work/carmine.spec"
rpmfile="carmine-$version-1.x86_64.rpm"
cp "$work/rpm/RPMS/x86_64/$rpmfile" "$dest/"
rpm -qpi "$dest/$rpmfile"
rpm -K "$dest/$rpmfile"

# Arch Linux package in pacman's native format. Include the file integrity manifest.
(
  cd "$payload"
  cat > .PKGINFO <<EOF
pkgname = carmine
pkgbase = carmine
pkgver = $version-1
pkgdesc = Carmine PDF editor
url = $url
builddate = $(date +%s)
packager = K-CORP <kcorp404@users.noreply.github.com>
size = $((size * 1024))
arch = x86_64
license = MIT OR Apache-2.0
depend = glibc>=2.39
depend = gcc-libs
depend = libglvnd
depend = libxkbcommon
depend = libx11
depend = wayland
optdepend = xdg-desktop-portal: native file dialogs
EOF
  bsdtar --uid 0 --gid 0 --format=mtree --options='!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' -cf - .PKGINFO usr | gzip -n > .MTREE
  pkg="$dest/carmine-$version-1-x86_64.pkg.tar.zst"
  bsdtar --uid 0 --gid 0 --zstd -cf "$pkg" .PKGINFO .MTREE usr
  bsdtar -xOf "$pkg" usr/bin/carmine | cmp - usr/bin/carmine
  bsdtar -xOf "$pkg" .MTREE | gzip -t
)

fi
