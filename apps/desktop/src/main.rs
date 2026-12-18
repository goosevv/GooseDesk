#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod caption;
#[cfg(any(target_os = "windows", test))]
mod codex_connect;
#[cfg(any(target_os = "windows", test))]
mod codex_job;
#[cfg(target_os = "windows")]
mod codex_job_windows;
#[cfg(target_os = "windows")]
mod codex_native;
#[cfg(windows)]
mod codex_terminal;
#[cfg(any(target_os = "windows", test))]
mod desktop_handoff;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "windows", target_os = "macos", test))]
mod nav;
#[cfg(target_os = "windows")]
mod update;
#[cfg(any(target_os = "windows", test))]
mod update_journal;
#[cfg(any(target_os = "windows", test))]
mod update_verify;
#[cfg(any(target_os = "windows", test))]
mod window_policy;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
fn main() {
    if let Err(error) = windows::run() {
        windows::error_dialog(&format!("Не удалось открыть GooseDesk.\n\n{error}"));
        std::process::exit(1);
    }
}

#[cfg(target_os = "macos")]
fn main() {
    if let Err(error) = macos::run() {
        eprintln!("GooseDesk: {error}");
        macos::error_dialog(&error.to_string());
        std::process::exit(1);
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn main() {
    eprintln!(
        "GooseDesk native desktop runs on Windows and macOS. For other systems, build and run the local browser server."
    );
}
