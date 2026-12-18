# Windows setup

Build a setup executable from a staged Windows x64 app folder containing
`GooseDesk.exe`, `web/`, and `README.md`. Requires
NSIS 3.x (`makensis`) and Bash:

```sh
./scripts/installer/build.sh X.Y.Z release/GooseDesk-native
```

An optional third argument overrides the output path. An optional `MAKENSIS`
environment variable overrides the compiler. Standalone Debian packages also
need `NSISDIR` and `NSISCONFDIR` pointing at their extracted data and config.
The build embeds the installed app, not a downloader. For a GNU Windows
build, stage the official x64 `WebView2Loader.dll` beside `GooseDesk.exe`;
setup detects and packages it without including the Evergreen runtime. The
MSVC build can omit this DLL when its loader is linked statically. If there is no native
`GooseDesk.exe`, it can still package the older portable staging layout with
`goosedesk-server.exe` and `Start-GooseDesk.cmd`. No project data is packaged.

## Install, update, uninstall

Run `GooseDesk-Setup-<version>-windows-x64.exe`. No administration is required.
The app is installed under `%LOCALAPPDATA%\Programs\GooseDesk`, exposed as
**GooseDesk** in Start and in Windows Settings > Apps > Installed apps. It
opens its own Windows window, using Microsoft Edge WebView2. Its internal
loopback origin is stable across native launches. Setup checks that WebView2
is registered before touching the existing app. If it is missing, install the
[Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
and rerun setup; the existing app files and projects are untouched.

For an update, close GooseDesk before running the new setup file. When moving
from the old browser version, close its **server window** as well. Closing
the browser tab alone does not stop that server.
The installer stages a new app payload before switching directories and
avoids overwriting the installed server if Windows reports it locked. It does
not forcibly stop the application or run any downloads. The native update flow uses signed metadata from the primary public GooseDesk repository starting with 0.5.1. The legacy repository mirrors the current signed release so older installations can update directly. When explicitly confirmed, GooseDesk starts setup with a bounded
wait for its own process to close. There are no repository credentials or
background checks.

The native app reuses `%LOCALAPPDATA%\GooseDesk\workspace.sqlite`, separate from
the installed program files. Neither setup, upgrade, nor uninstall deletes
it. It may be copied with the server stopped for an independent backup.
Older database filenames are also never touched.

Setup is not code-signed. Use the copy from the official GooseDesk release or
the verified handoff, and do not disable your system's security controls.

## Windows smoke before release

1. Run setup as a standard user. Confirm the Start menu and Installed apps
   entries; from Start, the app opens a native window and can edit a tree.
2. With GooseDesk running, run the same setup again. Setup should stop
   without replacing the installed binary or the existing data.
3. Stop the server, apply the newer setup, and reopen from Start. Check that
   the same record is present and the displayed version reflects the update.
4. Stop the server and uninstall from Installed apps. The app files and shortcut
   should disappear, but the database and the edited record should persist
   after reinstall.
