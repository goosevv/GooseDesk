# Native GooseDesk for Linux

Download the [Linux amd64 DEB and its SHA-256 checksum](https://github.com/goosevv/GooseDesk/releases/tag/v0.6.12-macos-linux) from GitHub Releases.

The Ubuntu 24.04 x86-64 build uses a native GTK window and WebKitGTK 4.1.
GooseDesk runs the local Rust API in the same process; a browser and login are
not required. The application stores work locally at
`${XDG_DATA_HOME:-$HOME/.local/share}/GooseDesk/workspace.sqlite`.
Removing the package doesn't remove this user data. Native provider handoff and
automatic updating are not available in the Linux app; manual AI prompt export
is available.

## Package

Run the manual **Linux native preview** GitHub Actions workflow. Once the native
smoke test passes, download the `GooseDesk-Linux-amd64-preview` artifact. It
contains the `.deb` and its SHA-256 checksum. Extract that artifact first,
then verify the checksum and install the package through your normal package
manager. Use the package manager if runtime libraries are missing rather than
manually copying system libraries. The package adds GooseDesk to the desktop
application menu, and `goosedesk` is also a terminal command.

The package is not distributed through a signed apt repository and is not a Windows updater asset.
Ubuntu 24.04 x86-64 is the compatibility baseline; other distributions,
architectures and desktop setups aren't covered by this CI check.

## Build and test

Use Ubuntu 24.04 x86-64, current stable Rust with the
`wasm32-unknown-unknown` target, Trunk 0.22.2, and the
[Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux).
The build also needs `dpkg-dev`, Python 3, and the smoke test uses Xvfb,
`xauth`, `dbus-run-session` and `desktop-file-validate`.

```sh
bash scripts/linux/build-preview.sh
LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a dbus-run-session -- \
  python3 scripts/linux/smoke-preview.py release/*-linux-amd64-preview.deb
```

The smoke test extracts the package without installing it, uses an isolated
XDG profile, launches the actual WebKitGTK map twice, checks SQLite persistence,
and verifies the loopback port is released. No global browser settings or
WebKit sandbox settings are changed.

If a supported official Codex Desktop or Claude Desktop app is installed, GooseDesk can open a locally reviewed card as an unsent draft. The Linux Claude Desktop app is [in beta for Debian and Ubuntu](https://code.claude.com/docs/en/desktop-linux). No Windows updater or terminal fallback is used; copy the full draft if a compatible desktop app cannot be verified.
