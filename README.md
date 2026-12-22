<p align="center"><strong>English</strong> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a></p>

<h1 align="center"><img src="docs/media/goosedesk-readme-hero.svg" alt="GooseDesk" width="960"></h1>

<p align="center"><strong>See the whole project. Know what to do next.</strong><br>Arrange goals, ideas and tasks on a desktop map. Share a branch with AI or keep the entire plan on your device.</p>

<p align="center"><strong><a href="https://github.com/goosevv/GooseDesk/releases/tag/windows-v2-0.6.17">Download for Windows x64</a></strong> · <a href="https://github.com/goosevv/GooseDesk/releases/tag/v0.6.15-macos-linux">macOS and Linux</a> · <a href="#install">Install</a> · <a href="#work-with-ai">Work with AI</a> · <a href="#build-from-source">Build from source</a></p>

<p align="center"><a href="docs/media/goosedesk-demo-en.mp4"><img src="docs/media/goosedesk-demo-en.webp" alt="Play the 25-second English demo. GooseDesk shows a launch plan on a dark project map." width="960"></a><br><a href="docs/media/goosedesk-demo-en.mp4">Watch in English · 25 sec · MP4, no sound</a></p>


## Install

1. Download the Windows installer (`GooseDesk-Setup-<version>-windows-x64.exe`) from **Assets** on the [latest release](https://github.com/goosevv/GooseDesk/releases/tag/windows-v2-0.6.17).
2. Run it and open **GooseDesk** from the Start menu. Keep the default install location or choose a new or empty folder named `GooseDesk` on a local drive. The app opens in its own window and uses [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
3. Explore a sample project or start from an empty map. Use the language picker to switch from Russian to English or Ukrainian. Windows 0.6.17 uses neutral light and dark surfaces with orange for actions, selection and keyboard focus. Status colors and line patterns are separate.

**Version note:** Claude Code handoff, PNG export and right-clicking empty map space to add a card require **0.6.9 or later**.

**macOS (13+).** Apple silicon and Intel in one download. The app is not signed with Developer ID or notarized. [Download for macOS](https://github.com/goosevv/GooseDesk/releases/tag/v0.6.15-macos-linux) · [Build from source](scripts/macos/README.md).

**Linux (Ubuntu 24.04 x64).** Install the `.deb` with your package manager. [Download for Linux](https://github.com/goosevv/GooseDesk/releases/tag/v0.6.15-macos-linux) · [Build from source](scripts/linux/README.md).

Both apps support workspace transfer, Markdown and PNG export, and opening a draft in a supported installed Codex or Claude desktop app. In-app updates remain Windows-only.

**Updates.** Install Windows 0.6.16 once if you use 0.6.15 or earlier. Starting with 0.6.16, choose **Check for updates** in the app. GooseDesk verifies the new Windows channel and only downloads and installs an update after you confirm. The install location and projects stay in place.

**Backups.** On Windows, close GooseDesk and copy `%LOCALAPPDATA%\GooseDesk\workspace.sqlite` to back up your projects and restore points. Card positions and window settings are stored separately. There is no account-based sync; neither the local database nor exported files are encrypted by default.

## What you can do with it

- **Plan a release.** Split the work into branches for build, testing and launch. Track what’s active in **In progress** across projects, with the next step beside each task.
- **Make sense of a big idea.** Right-click empty space to start a branch at the top level, then add subtasks as the idea takes shape. Move cards, pan the map and zoom in without changing the hierarchy.
- **Share just what matters.** Send a PNG of one area, export the full map including collapsed branches, or copy Markdown from a single branch for a focused discussion.

Right-click a card to duplicate it without its children or change its status in the menu.

Right-click a card to add a subtask, make a copy, change its status or manage links. Link cards without changing their parents, or link a card to another project to build a project map. Connection colors follow the destination card’s status. Drag project rows by their handles to reorder the sidebar. Remove individual comments with confirmation; Undo restores them.

<details>
<summary>Map controls and everyday shortcuts</summary>

| On the map | What you can do |
| :--- | :--- |
| **Structure a project** | Start a tree for a goal. Give it branches for milestones, ideas or tasks, then use **Add subtask** to add the next level. Right-click empty map space to create a top-level node. Right-click projects in the sidebar to rename or delete them. Deleting a project does not delete files on disk. |
| **Arrange the work** | Drag a card to change its position. Drag its connection handle onto another card to change its parent. If a spot is occupied, the card lands nearby. Drag empty space to pan; scroll to zoom around the pointer. |
| **Keep the details close** | Add notes or a comment from a card’s menu. Change its status among **Planned**, **In progress**, **Done** and **Frozen**. Open the cross-project **In progress** view to find a task and jump back to its branch. |
| **Export the map** | Choose **Export tree** to download Markdown, the full PNG, or a PNG of a rectangular area. The full image includes collapsed branches and is independent of zoom. |
| **Move cards together** | Hold Ctrl (⌘ on macOS) and drag from empty canvas to draw a selection. Drag one selected card to move the group without changing its links. |
| **Next step** | Open the first actionable connected card from the inspector. Done and frozen cards are skipped. |
| **Save and customize exports** | Include or hide the tree title and statuses in Markdown or PNG. For PNG, pick the current, light or dark theme. On desktop, choose where to save exports and workspace backups. |
| **Find a branch** | Press **Ctrl+K** to search projects, trees and cards. Selecting a result reveals its branch, even when its parents are collapsed. |

</details>

## Move a workspace to another device

Open **Workspace transfer** in the sidebar and export a `.goosedesk` file. Copy it to the other device, choose **Import workspace** and review the project names and counts before confirming. Import replaces the active workspace and keeps a local recovery copy of the previous one. The file contains projects, cards, notes, comments and saved positions. It does not include local folder links, provider settings or restore-point history. The file is not encrypted.

## Work with AI

You don’t need an AI account to use GooseDesk. The map and workspace data are local; you decide what to copy to an AI service or hand off to an installed app.

### Review changes before they touch the map

1. In **For AI**, choose **Entire tree** or **Selected branch**. Copy Markdown to share context, or copy the editing prompt and add your request: *“Add a launch checklist with tasks for testing and release notes.”*
2. Paste the returned JSON. Choose **Preview** to see the proposed changes on the map. Stale revisions and edits outside the chosen branch are rejected.
3. Choose **Apply** only when the changes look right. GooseDesk makes a restore point. To export changes since a milestone, set a baseline under **Entire tree** and copy the report later. Comments are excluded from exports.

### Hand off a coding task from a card

To save project links, right-click a project in the sidebar and select **Project links**. The GitHub URL and the local folder are optional and independent. The link opens in your browser; it does not clone the repository. Windows can save a local folder. Both bindings stay on the device and are not included in exports.

Right-click a card and choose Codex or Claude Code. Supported official desktop apps open a draft for you to review and send. On Windows, choose a local Git project root; on macOS and Linux, choose the local project folder. If the installed app isn't supported, you can copy the complete draft instead.

| Destination | What opens |
| :--- | :--- |
| **Open in Codex Desktop** | A new draft in the installed desktop app with the folder and reviewed text. GooseDesk does not open an existing conversation. This route does not require Codex CLI. |
| **Open in Claude Code** | A new draft in the [Code tab of Claude Desktop](https://support.claude.com/en/articles/14729294-open-claude-desktop-with-a-link). Confirm folder access there. This route does not require Claude CLI. |

The card’s **Notes** are the task; its title is a *requested* chat name. Review the text before opening either app, then press **Send** there yourself. If the prompt is too long for a link, open the folder only and paste the full text.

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
