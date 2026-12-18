# Local Codex task review

The app-owned map may invoke **only** the review opener, with the current project, tree and card IDs. No Codex commands are registered on the local HTTP server. The review uses its own bundled origin, a separate Tauri capability, an exact label/origin check and no generic shell or clipboard plug-in. Local SQLite is read-only for task context. The editable prompt contains only the chosen card title and next step; it omits comments, notes and other cards completely.

A native picker binds a local, fixed-drive Git root to the stable project ID. The binding and up to 32 task records are app-local only, not included in workspace/API/AI data; no prompt or raw output is stored there. The reviewed folder, card revision, exact prompt and explicit previous-job choice are attached to a one-use, 90-second confirmation. A different card or changed Git folder/revision invalidates it. New task is the default; Resume can only use the recorded ID from the same card and folder identity. Cancelling a draft never starts a process.

The Windows transport plans fixed **read-only** CLI arguments and passes prompt text on stdin, not as code or command-line options. Job Object membership and permitted pipe handles are supplied at CreateProcessW, with kill-on-close and bounded task time/output. No Git write or auto-commit command is issued by GooseDesk. A small JSONL parser records only the session ID and terminal result.

**Before enabling execution:** the candidate currently allows task/folder preparation only. The Rust gate is deliberately closed; no environment switch or project content can bypass it. Validate installed and version-pinned native CLI discovery/provenance, approvals and project hook/MCP policy (non-interactive does not imply trusted), read-only Windows sandbox, canonical folder replacement including junction races, and cancellation/descendant cleanup in a native Windows test with a synthetic executable. Exercise the embedded WebView2 IPC/CSP end-to-end on Windows. A separately authorized real local CLI smoke can follow; do not infer integration with the Codex Desktop chat from CLI support.


### Model for a new task

Use **Codex settings** in the bundled review to save a local default, and **Model for this task** to override it for the current review. Choosing **Codex CLI settings** passes no model argument. Resuming a job uses the model stored for that job (older records without a model use CLI session settings), never the current default or one-off selection. The final confirmation displays the model prepared by native code.

Explicit options require a verified native inventory. This gated build has no verified account inventory; it shows the CLI default, not guessed account models. The launch gate is unchanged. Model preferences and identifiers stay in the native local history file, not in workspace data, exports, or HTTP.
