fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // The macOS preview has no privileged webview commands. Do not generate
        // or validate the Windows provider permissions for this target.
        tauri_build::try_build(
            tauri_build::Attributes::new()
                .capabilities_path_pattern("capabilities/mac-local-view.json"),
        )
        .expect("generate macOS app context");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux")
        && std::env::var_os("CARGO_FEATURE_LINUX_NATIVE").is_some()
    {
        tauri_build::try_build(
            tauri_build::Attributes::new()
                .capabilities_path_pattern("capabilities/linux-local-view.json"),
        )
        .expect("generate Linux app context");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "codex_popup_caption",
                "codex_open_review",
                "claude_open_review",
                "codex_open_settings",
                "project_folder_open_settings",
                "project_folder_settings",
                "project_folder_pick",
                "project_folder_clear",
                "codex_settings",
                "codex_set_default_model_settings",
                "codex_connect",
                "codex_pick_cli_settings",
                "codex_review",
                "codex_pick_folder",
                "codex_prepare",
                "codex_start",
                "codex_prepare_desktop",
                "codex_start_desktop",
                "codex_cancel",
            ]),
        ))
        .expect("generate native application capabilities");
    }
}
