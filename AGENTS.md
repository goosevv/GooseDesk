# GooseDesk: agent guide

GooseDesk is a personal project workspace. The left rail switches projects; the main surface opens editable maps of each project's plans, ideas, and tasks. People can copy selected context or changes into an AI chat and review proposed edits before committing them.

## Product decisions

The owner selected Atlas with the Editor export panel, light and dark themes, and no login. The Windows app opens its own Tauri/WebView2 window and runs the guarded local Rust service in-process. The browser build remains available for development and HTTP tests. Portable workspace transfer uses a versioned local file and revision-fenced replacement with a durable recovery slot. Multi-user sync is outside this release. See [design decision](docs/design/decision.md) and [launch and build instructions](README.md).

## Navigation

| Area | Path | Owns |
| --- | --- | --- |
| Domain | `crates/core/` | Stable project, tree, node IDs; parent/child order, typed nodes, and validation. |
| Storage | `crates/storage/` | SQLite migrations, transactional moves, revision/snapshot bookkeeping. |
| AI exchange | `crates/exchange/` | Versioned Markdown, change reports, structured patch parsing and preview. |
| UI | `crates/ui/` | Rust/Leptos screens, SVG map, node inspector, focus/keyboard behaviour. |
| Native window | `apps/desktop/` | Tauri/WebView2 shell, GUI executable, allowed navigation and app lifetime. |
| Local service | `apps/server/` | Loopback Axum API, SQLite startup, static UI assets and OS paths. |
| Locales | `crates/ui/src/locale.rs` | Russian default plus Ukrainian (`uk`) and English (`en`). |
| Icons | `crates/ui/src/icons.rs` | Locally bundled Iconify Lucide SVGs and license. |
| Release scripts | `scripts/` | Windows launcher, installer recipe and isolated smoke test. |
| Design | `docs/design/` | Source mockups for Atlas and the AI panel plus the approved direction. |

## Data and exchange invariants

- Each project can have multiple trees. Node identifiers do not change on rename or move. Preserve descendant identity and sibling order on subtree moves.
- Parent edges cannot point outside the current tree or to a descendant. Optional cross-links do not redefine the parent hierarchy. Supplemental card links are directed within one tree; project shortcuts store only an ID. Neither traverses the other project or changes the branch export boundary.
- Stable, language-neutral type and status keys in data; translated labels in UI only.
- Copy map: human-readable Markdown with stable IDs and the active revision. Keep comment text out of AI exports. Scoped export omits out-of-branch content, including history of cards no longer in scope. Copy changes: explicit selected baseline, not the last copy operation. Prompt: selected tree or subtree plus supported patch format.
- Import is a data operation, not execution: allowlisted edits only, schema and revision validation, no file or network commands. Preview changes without writing, apply only after the user confirms, and commit atomically with a revision-fenced undo path. Before AI changes, save a limited number of branch or tree checkpoints.
- Never commit personal SQLite databases, exports, secrets, credentials, or private logs, including in a private repository. Local SQLite is not encrypted by default. No background calls to external AI or GitHub. Treat project repository links and native folder mappings as device-local settings; do not add them to exports or AI prompts. Only on explicit actions, the native updater consults the main public GooseDesk release channel (0.5.1 or newer), verifies signed metadata, then downloads and launches the verified package after user confirmation. Never publish the signing private key or project data. While supporting updates from 0.3.0–0.5.0, keep the legacy repository Latest on the same stable release as the primary channel with identical signed assets, without mirroring application source. Verify both with scripts/verify-release-channels.py. Installed data must survive upgrades and uninstall.

- Windows task handoff defaults to a new unsent Codex Desktop draft via the documented local URI; CLI is separate. Keep draft confirmation inside the trusted bundled review window. Do not read existing chat files, submit from GooseDesk or auto-fallback to a different app. macOS and Linux use an equivalent scoped native review and supported desktop handler; never treat a missing desktop app as permission to launch a terminal.

## Before calling a change done

- Run the applicable Rust format, lint and test commands on actual code. Record what you ran, not only commands you intend to run.
- Test through the visible UI: create a project, create/reparent a subtree, inspect a task, restart, export, preview an AI edit, cancel, then apply and undo.
- Test invalid cycles, stale revisions, unknown IDs, locale fallback and Unicode; verify map navigation with keyboard and pointer.
- Preserve the chosen layout, consistent spacing and one icon set. Keep colour and motion purposeful; re-render actual screens after changes. For polish reference, use [Unslop by Damir Sokolovsky](https://github.com/heydamir/unslop).
