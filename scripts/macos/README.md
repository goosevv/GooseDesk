# Native GooseDesk for macOS

Download the [macOS universal ZIP and its SHA-256 checksum](https://github.com/goosevv/GooseDesk/releases/tag/v0.6.10-macos-linux) from GitHub Releases.

The Rust desktop shell opens the map in a native WKWebView with standard Mac window controls. The local server and window share a process; closing the window or quitting ends both. Data stays in `~/Library/Application Support/GooseDesk/workspace.sqlite` (an existing legacy `.sqlite3` file is reused). The shell serves the packaged UI on loopback port 4320; if another app occupies it, GooseDesk stops instead of connecting to it.

## Build on a Mac

Install Xcode Command Line Tools and a recent stable Rust toolchain. Set up the app's targets and frontend builder once:

```sh
rustup target add wasm32-unknown-unknown aarch64-apple-darwin x86_64-apple-darwin
cargo install trunk --version 0.22.2 --locked
```

From the repository root:

```sh
bash scripts/macos/build-preview.sh
python3 scripts/macos/smoke-preview.py release/GooseDesk-<version>-macos-universal-preview.zip
```

Replace `<version>` with the built version. The ZIP contains `GooseDesk.app`, a universal binary with an arm64 and an x86_64 slice. The build target is macOS 13 or later. The manual **macOS native preview** workflow builds on an Apple Silicon Mac, checks that the shipped app renders its WASM interface and preserves its SQLite database across restarts, then repeats the launch check on an Intel Mac. Inspect both jobs, not just artifact availability.

This macOS build uses ad-hoc signing only: it is not signed with an Apple Developer ID and is not notarized. It is not a Windows updater asset. For general distribution, separately authorize Developer ID signing, notarization and a clean-Mac Gatekeeper check. Do not disable Gatekeeper to run a CI build.

The macOS app can open a reviewed card as an unsent draft in an installed, verified Codex or Claude desktop app. Choose a local project folder with or without Git, confirm the draft, then send it in that app. The Windows updater and CLI settings are not used. Manual AI prompt export remains available.
