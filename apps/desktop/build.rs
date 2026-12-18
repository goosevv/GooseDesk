fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "codex_popup_caption",
                "codex_open_review",
                "codex_open_settings",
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
