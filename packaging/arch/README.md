# Asagiri UI on Arch Linux

`asagiri-ui` packages the Linux desktop window (`asagiri --features window`) for Arch
Linux (`x86_64` and `aarch64`, including Omarchy and Asahi). It installs the
executable at `/usr/lib/asagiri/asagiri-window`, where `asagiri ui` launches it, along
with the desktop entry and icons.

The package intentionally leaves the Asagiri engine, CLI, Docker context, and
container store untouched. Install it alongside an existing Asagiri Linux engine
and CLI. GTK 3 and WebKitGTK 4.1 are required to build and run the window.

Build and install locally:

```sh
cd packaging/arch
makepkg -si
asagiri ui --view containers
```

When updating `pkgver`, update `sha256sums` to the matching upstream release tag
archive (`v${pkgver}.tar.gz`) and keep the offline workspace version stamp in
`prepare()` so the window reports the installed package version.
