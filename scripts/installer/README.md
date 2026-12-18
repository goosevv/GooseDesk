# Windows setup

Build a setup executable from the staged Windows x64 portable folder. Requires
NSIS 3.x (`makensis`) and Bash:

```sh
./scripts/installer/build.sh 0.1.0 release/GooseDesk
```

An optional third argument overrides the output path. An optional `MAKENSIS`
environment variable overrides the compiler. Standalone Debian packages also
need `NSISDIR` and `NSISCONFDIR` pointing at their extracted data and config.
The build embeds the installed app, not a downloader. Only the launcher,
Windows executable, README and generated web distribution are packaged.

## Install, update, uninstall

Run `GooseDesk-Setup-<version>-windows-x64.exe`. No administration is required.
The app is installed under `%LOCALAPPDATA%\Programs\GooseDesk`, exposed as
**GooseDesk** in Start and in Windows Settings > Apps > Installed apps. It
uses the same launcher and localhost port as the portable package.

For a manual update, close the old GooseDesk **server window** before running
the new setup file. Closing the browser tab alone does not stop the server.
The installer stages a new app payload before switching directories and
avoids overwriting the installed server if Windows reports it locked. It does
not forcibly stop the application or run any downloads. The app's update
link opens the private GitHub release page in the browser. The browser may
need a GitHub login with access to the repository; GooseDesk itself does not.

The launcher uses `%LOCALAPPDATA%\GooseDesk\workspace.sqlite`, separate from
the installed program files. Neither setup, upgrade, nor uninstall deletes
it. It may be copied with the server stopped for an independent backup.
Older database filenames are also never touched.

Setup is not code-signed. Use the copy from your private project release or
the verified handoff, and do not disable your system's security controls.

## Windows smoke before release

1. Run setup as a standard user. Confirm the Start menu and Installed apps
   entries; from Start, the app opens the local browser and can edit a tree.
2. With the server running, run the same setup again. Setup should stop
   without replacing the installed binary or the existing data.
3. Stop the server, apply the newer setup, and reopen from Start. Check that
   the same record is present and the displayed version reflects the update.
4. Stop the server and uninstall from Installed apps. The app files and shortcut
   should disappear, but the database and the edited record should persist
   after reinstall.
