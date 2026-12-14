#!/bin/bash
set -euo pipefail
umask 022

bindir=$1 window=$2 outdir=$3 clidir=${4:-} cache=${5:-${XDG_CACHE_HOME:-$HOME/.cache}/asagiri-appimage}
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1 | tr -d '\r')
[ -n "$version" ] || { echo "could not read version from Cargo.toml" >&2; exit 1; }

for b in "$bindir/asagiri" "$bindir/asagiri-init" "$window"; do
  [ -x "$b" ] || { echo "no $b" >&2; exit 1; }
done
if [ -n "$clidir" ]; then
  for b in docker docker-compose docker-buildx; do
    [ -x "$clidir/$b" ] || { echo "no $clidir/$b (run fetch-cli.sh)" >&2; exit 1; }
  done
fi

mkdir -p "$outdir" "$cache"
outdir=$(cd "$outdir" && pwd) cache=$(cd "$cache" && pwd)

get() { # url file sum
  local f=$cache/$2
  if [ ! -f "$f" ]; then
    curl -fsSL --proto '=https' --proto-redir '=https' --retry 3 -o "$f.$$.part" "$1" || { rm -f "$f.$$.part"; echo "could not download $1" >&2; exit 1; }
    mv "$f.$$.part" "$f"
  fi
  echo "$3  $f" | sha256sum -c --quiet - || { echo "$2 does not match the pinned SHA-256; delete $f and retry" >&2; exit 1; }
}

arch=$(uname -m)
case $arch in
  x86_64) tool_sum=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64) tool_sum=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158 runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  *) echo "no AppImage for $arch" >&2; exit 1 ;;
esac

get "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" "appimagetool-1.9.1-$arch.AppImage" "$tool_sum"
get "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" "runtime-20251108-$arch" "$runtime_sum"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/Asagiri.AppDir

mkdir -p "$app/usr/bin"
install -m 755 "$bindir/asagiri" "$app/usr/bin/asagiri"
install -m 755 "$bindir/asagiri-init" "$app/usr/bin/asagiri-init"
install -m 755 "$window" "$app/usr/bin/asagiri-window"
if [ -x "$bindir/asagiri-forge" ]; then
  install -m 755 "$bindir/asagiri-forge" "$app/usr/bin/asagiri-forge"
else
  ln -sf asagiri "$app/usr/bin/asagiri-forge"
fi
ln -sf asagiri-forge "$app/usr/bin/kfg"

if [ -n "$clidir" ]; then
  mkdir -p "$app/usr/libexec/asagiri/bin" "$app/usr/libexec/asagiri/cli-plugins"
  install -m 755 "$clidir/docker" "$app/usr/libexec/asagiri/bin/docker"
  install -m 755 "$here/docker-wrapper" "$app/usr/libexec/asagiri/docker"
  install -m 755 "$clidir/docker-compose" "$app/usr/libexec/asagiri/cli-plugins/docker-compose"
  install -m 755 "$clidir/docker-buildx" "$app/usr/libexec/asagiri/cli-plugins/docker-buildx"
fi

install -m 755 "$here/AppRun" "$app/AppRun"

# The launcher runs `asagiri` (AppRun) and picks up the bundled PNG and hicolor icons.
update="gh-releases-zsync|libracoder|asagiri|latest|Asagiri-*-$arch.AppImage.zsync"
sed -e 's|^Exec=.*|Exec=asagiri|' -e 's|^Icon=.*|Icon=asagiri|' "$root/contrib/linux/asagiri.desktop" > "$app/asagiri.desktop"
printf 'X-AppImage-Name=Asagiri\nX-AppImage-Version=%s\nX-AppImage-Arch=%s\nX-AppImage-UpdateInformation=%s\n' "$version" "$arch" "$update" >> "$app/asagiri.desktop"
install -D -m 644 "$app/asagiri.desktop" "$app/usr/share/applications/asagiri.desktop"

# AppImage Type 2 expects a 256x256 PNG at .DirIcon; hicolor carries every size.
install -m 644 "$root/brand/icon/png/asagiri-app-icon-256.png" "$app/asagiri.png"
ln -sf asagiri.png "$app/.DirIcon"
for s in 16 32 64 128 256 512; do
  install -D -m 644 "$root/brand/icon/png/asagiri-app-icon-$s.png" "$app/usr/share/icons/hicolor/${s}x${s}/apps/asagiri.png"
done
install -D -m 644 "$root/brand/icon/asagiri-app-icon.svg" "$app/usr/share/icons/hicolor/scalable/apps/asagiri.svg"

mkdir -p "$app/usr/share/metainfo" "$app/usr/share/doc/asagiri"
sed -e "s/@VERSION@/$version/" -e "s/@DATE@/$(date -u +%Y-%m-%d)/" "$root/contrib/linux/dev.asagiri.Asagiri.metainfo.xml" > "$app/usr/share/metainfo/dev.asagiri.Asagiri.metainfo.xml"
chmod 644 "$app/usr/share/metainfo/dev.asagiri.Asagiri.metainfo.xml"
install -m 644 "$root/LICENSE" "$root/NOTICE" "$app/usr/share/doc/asagiri/"

tool=$work/appimagetool
install -m 755 "$cache/appimagetool-1.9.1-$arch.AppImage" "$tool"
out=$outdir/Asagiri-$version-$arch.AppImage

# Extract-and-run: build machines and containers often have no FUSE.
# OWD tells appimagetool where to write the sibling .zsync file.
cd "$outdir"
ARCH=$arch OWD=$outdir APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream --updateinformation "$update" --runtime-file "$cache/runtime-20251108-$arch" "$app" "$out" >&2
[ -f "$out" ] || { echo "appimagetool made no $out" >&2; exit 1; }
[ -f "$out.zsync" ] || { echo "appimagetool made no $out.zsync" >&2; exit 1; }
echo "$out"
