**English** · [Русский](README.ru.md) · [Українська](README.uk.md)

# <img src="apps/desktop/icons/icon.png" width="36" height="36" alt=""> GooseDesk

A desktop map for projects that have outgrown a checklist. Break a goal into branches, keep the next step beside the task, and review AI suggestions before they change your plan. No GooseDesk account required.

**[Download for Windows x64](https://github.com/goosevv/GooseDesk/releases/latest)** · [Install](#install) · [Work with AI](#work-with-ai) · [Build from source](#build-from-source)

[![Watch a walkthrough of the English GooseDesk interface](docs/media/goosedesk-demo-en.webp)](docs/media/goosedesk-demo-en.mp4)

[Watch the 25-second demo in English (MP4, no sound)](docs/media/goosedesk-demo-en.mp4)

## From a goal to its next step

| On the map | What you can do |
| :--- | :--- |
| **Structure a project** | Start a tree for a goal. Give it branches for milestones, ideas or tasks, then use **Add subtask** to add the next level. Right-click empty map space to create a top-level node. Right-click projects in the sidebar to rename or delete them. Deleting a project does not delete files on disk. |
| **Arrange the work** | Drag a card without changing its parent. If the spot is occupied, the card lands nearby. Drag empty space to pan; scroll to zoom around the pointer. |
| **Keep the details close** | Add notes or a comment from a card’s menu. Change its status among **Planned**, **In progress**, **Done** and **Frozen**. Open the cross-project **In progress** view to find a task and jump back to its branch. |
| **Export the map** | Choose **Export tree** to download Markdown, the full PNG, or a PNG of a rectangular area. The full image includes collapsed branches and is independent of zoom. |
| **Find a branch** | Press **Ctrl+K** to search projects, trees and cards. Selecting a result reveals its branch, even when its parents are collapsed. |

## Install

1. Open the [latest release](https://github.com/goosevv/GooseDesk/releases/latest) and download `GooseDesk-Setup-<version>-windows-x64.exe` under **Assets**.
2. Run the installer. Keep the suggested location or choose a new or empty folder named `GooseDesk` on a local drive. Open **GooseDesk** from the Start menu.
3. Explore the sample projects or create your own. The app starts in Russian; the language picker offers **English**, **Русский** and **Українська**. Choose a white and pale-blue light theme or a charcoal dark theme.

The Windows app runs in its own window and needs [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/), not an open browser tab. The Windows installer is the stable desktop download.

**macOS preview (13+).** The native preview targets Apple silicon and Intel. It has the local map and manual AI export, but not the Windows AI app integrations or in-app updater. It is not Developer ID signed or notarized. To try it, build it on a Mac using the [preview instructions](scripts/macos/README.md).

**Updates.** Choose **Check for updates** in the app. GooseDesk checks the signed release information and only downloads and installs an update after you confirm. It keeps the install location and your projects. Versions 0.1–0.2 require one manual update; [older release channels and upgrade notes](scripts/README.md) are documented separately.

**Backups.** On Windows, close GooseDesk and copy `%LOCALAPPDATA%\GooseDesk\workspace.sqlite` to back up your projects and restore points. Card positions and window settings are stored separately. There is no account-based sync; neither the local database nor exported files are encrypted by default.

## Work with AI

**To edit the map:** Open **For AI** and choose **Entire tree** or **Selected branch**. Copy the Markdown for reference, or copy the editing prompt into your preferred AI chat and add a request, for example: *“Add a launch checklist to this branch with separate tasks for testing and release notes.”* Paste the returned JSON into GooseDesk. **Preview** shows what would change; **Apply** saves it and creates a restore point. GooseDesk rejects edits outside the chosen branch and edits based on an outdated revision. To share only what changed since a milestone, switch to **Entire tree**, set the baseline, and copy the change report later. Comments stay out of exports.

**To work on code in Windows:** Right-click a card and choose **Open in Codex Desktop**. Pick the local Git project folder and review the draft. The card title is the *requested* chat name; **Notes** is the task, so write the actual instructions there. GooseDesk opens an unsent draft in Codex, not an existing conversation. You press **Send** there. The CLI connection is not required for this route. If the draft is too long for a link, copy it and open the folder-only draft instead.

**To open a card in Claude Code:** In Windows, choose **Open in Claude Code** from the card menu, check the folder and draft, and confirm. The [Code tab in Claude Desktop](https://support.claude.com/en/articles/14729294-open-claude-desktop-with-a-link) opens with the reviewed text. Confirm folder access and press **Send** in Claude when ready. This uses the installed desktop app, not Claude’s CLI; for a long draft, open the folder and paste the full text yourself.

Choose the folder containing your code and its hidden `.git` directory, not the GooseDesk or Codex installation folder. For a new project, run `git init` inside the new folder before selecting it. A GitHub repository is not required.

**Prefer a terminal?** The optional Codex CLI integration supports the official Windows x64 npm package at version `0.179.0`. It can check the CLI connection and open a read-only terminal in the chosen project. [CLI setup, model selection and handoff limits](apps/desktop/CODEX_REVIEW.md).

## Build from source

The map is a Rust/Leptos interface compiled to WebAssembly. An Axum service stores projects in SQLite; the Windows desktop shell uses Tauri and WebView2. To run the development version in a browser, start from the repository root with stable Rust installed:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cd crates/ui
trunk build --release --locked
cd ../..
cargo run --release --locked -p goosedesk-server
```

Open the local address printed by the server. Set `GOOSEDESK_DB_PATH` to use a separate database or `GOOSEDESK_SEED_DEMO=0` before the first run to start without sample projects.

[Build and test](scripts/README.md) · [Windows desktop shell](apps/desktop/README.md) · [Project structure](AGENTS.md) · [Design decisions](docs/design/decision.md)

**Bundled assets:** [Onest font license](crates/ui/fonts/OFL.txt) · [Lucide icon licenses](crates/ui/iconify-lucide-LICENSE.txt).

[Provider trademark notices](crates/ui/provider-marks/NOTICE.md).
