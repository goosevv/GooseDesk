//! Only the documented local new-chat composer URI; never a URL supplied by IPC.
//! The native caller must have a fresh, one-use review ticket before dispatch.
use crate::codex_job::{Confirmation, Scope, WorkingFolder, safe_prompt};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Instant};

const NEW_CHAT: &str = "codex://threads/new?path=";
// Official local composer: https://support.claude.com/en/articles/14729294-open-claude-desktop-with-a-link
const CLAUDE_CODE: &str = "claude://code/new?folder=";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Provider {
    #[default]
    Codex,
    Claude,
}
// Conservative app limit for the fully escaped URI passed to the Windows handler.
// It is not a claim about every installed Desktop build's maximum accepted length.
const MAX_URL_BYTES: usize = 2_048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DesktopMode {
    Draft,
    FolderOnly,
    ClaudeDraft,
    ClaudeFolderOnly,
}
impl DesktopMode {
    pub(crate) fn for_provider(provider: Provider, folder_only: bool) -> Self {
        match (provider, folder_only) {
            (Provider::Codex, false) => Self::Draft,
            (Provider::Codex, true) => Self::FolderOnly,
            (Provider::Claude, false) => Self::ClaudeDraft,
            (Provider::Claude, true) => Self::ClaudeFolderOnly,
        }
    }
    pub(crate) fn provider(self) -> Provider {
        match self {
            Self::Draft | Self::FolderOnly => Provider::Codex,
            Self::ClaudeDraft | Self::ClaudeFolderOnly => Provider::Claude,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    DraftOpened,
    FolderOpened,
}

// These statuses mean Windows accepted the URI. No app-side delivery or send is asserted.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Opened {
    status: Status,
}

// Do not derive Debug or serialize the URL, since it can contain user text.
pub(crate) struct DesktopLink {
    url: String,
    mode: DesktopMode,
}

fn win32_absolute(path: &Path) -> Result<&str, &'static str> {
    let text = path.to_str().ok_or("desktop_path_invalid")?;
    // Windows canonicalization adds the Win32 verbatim prefix. Desktop's
    // documented query expects a normal absolute local directory path.
    let normal = text.strip_prefix("\\\\?\\").unwrap_or(text);
    let bytes = normal.as_bytes();
    if !matches!(bytes, [drive, b':', b'\\', rest @ ..] if drive.is_ascii_alphabetic() && !rest.is_empty())
        || normal.chars().any(|c| c.is_control() || c == '/')
        || normal[3..].split('\\').any(|part| {
            part.is_empty()
                || matches!(part, "." | "..")
                || part.contains(':')
                || part.ends_with(['.', ' '])
        })
    {
        return Err("desktop_path_invalid");
    }
    Ok(normal)
}

fn append_component(url: &mut String, value: &str) -> Result<(), &'static str> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for octet in value.bytes() {
        let plain = octet.is_ascii_alphanumeric() || matches!(octet, b'-' | b'_' | b'.' | b'~');
        if url.len() + if plain { 1 } else { 3 } > MAX_URL_BYTES {
            return Err("desktop_link_too_long");
        }
        if plain {
            url.push(char::from(octet));
        } else {
            url.push('%');
            url.push(char::from(HEX[(octet >> 4) as usize]));
            url.push(char::from(HEX[(octet & 15) as usize]));
        }
    }
    Ok(())
}

impl DesktopLink {
    pub(crate) fn new(path: &Path, prompt: &str, mode: DesktopMode) -> Result<Self, &'static str> {
        Self::with_path(win32_absolute(path)?, prompt, mode)
    }

    #[cfg(unix)]
    pub(crate) fn new_unix(
        path: &Path,
        prompt: &str,
        mode: DesktopMode,
    ) -> Result<Self, &'static str> {
        use std::path::Component;
        let text = path.to_str().ok_or("desktop_path_invalid")?;
        if !path.is_absolute()
            || path.components().nth(1).is_none()
            || text.chars().any(char::is_control)
            || text.starts_with("//")
            || text
                .split('/')
                .skip(1)
                .any(|p| matches!(p, "" | "." | ".."))
            || path
                .components()
                .skip(1)
                .any(|p| !matches!(p, Component::Normal(_)))
        {
            return Err("desktop_path_invalid");
        }
        Self::with_path(text, prompt, mode)
    }

    fn with_path(path: &str, prompt: &str, mode: DesktopMode) -> Result<Self, &'static str> {
        if !safe_prompt(prompt) {
            return Err("invalid_input");
        }
        let mut url = String::from(match mode.provider() {
            Provider::Codex => NEW_CHAT,
            Provider::Claude => CLAUDE_CODE,
        });
        append_component(&mut url, path)?;
        if matches!(mode, DesktopMode::Draft | DesktopMode::ClaudeDraft) {
            url.push_str(if mode == DesktopMode::ClaudeDraft {
                "&q="
            } else {
                "&prompt="
            });
            append_component(&mut url, prompt)?;
        }
        Ok(Self { url, mode })
    }

    /// Build only from the exact ticket consumed against the currently pinned
    /// folder and workspace revision. This is the same path used by native IPC.
    pub(crate) fn take_approved(
        confirmation: &mut Confirmation,
        ticket: &str,
        scope: &Scope,
        revision: u64,
        folder: &WorkingFolder,
        now: Instant,
        expected: Provider,
    ) -> Result<Self, &'static str> {
        let (approved, mode) = confirmation.take_desktop(ticket, scope, revision, folder, now)?;
        if mode.provider() != expected {
            return Err("review_changed");
        }
        Self::new(&approved.folder.path, &approved.prompt, mode)
    }

    pub(crate) fn dispatch(
        self,
        open_uri: impl FnOnce(&str) -> Result<(), &'static str>,
    ) -> Result<Opened, &'static str> {
        open_uri(&self.url)?;
        let status = match self.mode {
            DesktopMode::Draft | DesktopMode::ClaudeDraft => Status::DraftOpened,
            DesktopMode::FolderOnly | DesktopMode::ClaudeFolderOnly => Status::FolderOpened,
        };
        Ok(Opened { status })
    }

    #[cfg(windows)]
    pub(crate) fn open(
        self,
        owner: windows_sys::Win32::Foundation::HWND,
    ) -> Result<Opened, &'static str> {
        use std::ptr::null;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

        self.dispatch(|uri| {
            let open: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
            let file: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();
            // Windows protocol dispatch, not cmd/PowerShell; no command line,
            // parameters, explicit executable, or cwd supplied to the handler.
            let result = unsafe {
                ShellExecuteW(
                    owner,
                    open.as_ptr(),
                    file.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            } as isize;
            match result {
                n if n > 32 => Ok(()),
                2 | 3 | 31 => Err("desktop_unavailable"),
                _ => Err("desktop_launch_failed"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use url::Url;

    #[test]
    fn draft_opens_only_the_documented_url_with_exact_utf8_text() {
        let path = r"\\?\D:\Пет-проект & 2\Ветка #1";
        let prompt = "Зроби короткий опис + 5%\n&originUrl=https://not-a-parameter.invalid/a?send=1#fragment \"literal\"";
        let probe = Cell::new(0);
        let result = DesktopLink::new(Path::new(path), prompt, DesktopMode::Draft)
            .unwrap()
            .dispatch(|uri| {
                probe.set(probe.get() + 1);
                assert!(uri.starts_with(NEW_CHAT));
                assert!(
                    uri.is_ascii()
                        && uri.contains("%20")
                        && uri.contains("%2B")
                        && !uri.contains('+')
                );
                let url = Url::parse(uri).unwrap();
                assert_eq!(url.scheme(), "codex");
                assert_eq!(url.host_str(), Some("threads"));
                assert_eq!(url.path(), "/new");
                assert_eq!(url.fragment(), None);
                let pairs = url.query_pairs().into_owned().collect::<Vec<_>>();
                assert_eq!(
                    pairs,
                    [
                        ("path".to_owned(), path[4..].to_owned()),
                        ("prompt".to_owned(), prompt.to_owned())
                    ]
                );
                Ok(())
            })
            .unwrap();
        assert_eq!(probe.get(), 1);
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({"status":"draft_opened"})
        );
    }

    #[test]
    fn excessive_encoded_length_fails_without_truncation_and_folder_only_has_no_text() {
        let path = Path::new(r"C:\Fixture Repo");
        let head = DesktopLink::new(path, "x", DesktopMode::Draft)
            .unwrap()
            .url
            .len()
            - 1;
        let text = "x".repeat(MAX_URL_BYTES - head);
        assert_eq!(
            DesktopLink::new(path, &text, DesktopMode::Draft)
                .unwrap()
                .url
                .len(),
            MAX_URL_BYTES
        );
        let too_long = format!("{text}🏠");
        assert!(matches!(
            DesktopLink::new(path, &too_long, DesktopMode::Draft),
            Err("desktop_link_too_long")
        ));
        let result = DesktopLink::new(path, &too_long, DesktopMode::FolderOnly)
            .unwrap()
            .dispatch(|uri| {
                let pairs = Url::parse(uri)
                    .unwrap()
                    .query_pairs()
                    .into_owned()
                    .collect::<Vec<_>>();
                assert_eq!(pairs, [("path".to_owned(), r"C:\Fixture Repo".to_owned())]);
                assert!(!uri.contains("prompt") && !uri.contains("%F0"));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({"status":"folder_opened"})
        );
    }

    #[test]
    fn approved_native_path_dispatches_only_the_bound_prompt_once() {
        use crate::codex_job::Prepared;
        let scope = Scope {
            project: "p".into(),
            tree: "t".into(),
            node: "n".into(),
            lang: "ru".into(),
            dark: false,
        };
        let folder = WorkingFolder {
            path: r"C:\Work Repo".into(),
            volume: 3,
            identity: [4; 16],
            git_identity: [5; 16],
        };
        let now = Instant::now();
        let request = Prepared {
            scope: scope.clone(),
            revision: 54,
            folder: folder.clone(),
            prompt: "Approved text ~ 50%".into(),
            model: None,
            resume: None,
        };
        let mut gate = Confirmation::default();
        let opened = Cell::new(0);
        let mut attempt = |ticket: &str, revision: u64| {
            DesktopLink::take_approved(
                &mut gate,
                ticket,
                &scope,
                revision,
                &folder,
                now,
                Provider::Codex,
            )?
            .dispatch(|uri| {
                opened.set(opened.get() + 1);
                assert_eq!(
                    uri,
                    "codex://threads/new?path=C%3A%5CWork%20Repo&prompt=Approved%20text%20~%2050%25"
                );
                Ok(())
            })
        };
        assert_eq!(attempt("nothing", 54), Err("confirmation_required"));
        assert_eq!(opened.get(), 0);
        gate.issue_desktop("stale".into(), request.clone(), now, DesktopMode::Draft)
            .unwrap();
        assert!(matches!(
            DesktopLink::take_approved(
                &mut gate,
                "stale",
                &scope,
                55,
                &folder,
                now,
                Provider::Codex
            ),
            Err("review_changed")
        ));
        assert_eq!(opened.get(), 0);
        gate.issue_desktop("fresh".into(), request, now, DesktopMode::Draft)
            .unwrap();
        let result = DesktopLink::take_approved(
            &mut gate,
            "fresh",
            &scope,
            54,
            &folder,
            now,
            Provider::Codex,
        )
        .unwrap()
        .dispatch(|uri| {
            opened.set(opened.get() + 1);
            assert!(uri.ends_with("&prompt=Approved%20text%20~%2050%25"));
            Ok(())
        });
        assert_eq!(
            result,
            Ok(Opened {
                status: Status::DraftOpened
            })
        );
        assert!(matches!(
            DesktopLink::take_approved(
                &mut gate,
                "fresh",
                &scope,
                54,
                &folder,
                now,
                Provider::Codex
            ),
            Err("confirmation_required")
        ));
        assert_eq!(opened.get(), 1);
    }

    #[test]
    fn claude_code_only_opens_official_composer_and_does_not_drop_or_attach_anything() {
        let path = Path::new(r"\\?\C:\Тест & проект");
        let task = "Картка\n?send=1&file=/private#frag <task> 100%";
        let mode = DesktopMode::for_provider(Provider::Claude, false);
        let url = DesktopLink::new(path, task, mode).unwrap().url;
        let parsed = Url::parse(&url).unwrap();
        assert_eq!(
            (parsed.scheme(), parsed.host_str(), parsed.path()),
            ("claude", Some("code"), "/new")
        );
        assert!(parsed.fragment().is_none());
        assert_eq!(
            parsed.query_pairs().into_owned().collect::<Vec<_>>(),
            [
                ("folder".into(), r"C:\Тест & проект".into()),
                ("q".into(), task.into())
            ]
        );
        let long = "🍃".repeat(600);
        assert!(matches!(
            DesktopLink::new(path, &long, mode),
            Err("desktop_link_too_long")
        ));
        let url = DesktopLink::new(
            path,
            &long,
            DesktopMode::for_provider(Provider::Claude, true),
        )
        .unwrap()
        .url;
        assert_eq!(Url::parse(&url).unwrap().query_pairs().count(), 1);
        assert!(!url.contains("&q="));
    }

    #[test]
    fn provider_is_bound_to_the_ticket_not_selected_by_start_input() {
        use crate::codex_job::Prepared;
        let folder = WorkingFolder {
            path: r"D:\Repo".into(),
            volume: 2,
            identity: [1; 16],
            git_identity: [2; 16],
        };
        let scope = Scope {
            project: "p".into(),
            tree: "t".into(),
            node: "n".into(),
            lang: "uk".into(),
            dark: true,
        };
        let now = Instant::now();
        let req = Prepared {
            scope: scope.clone(),
            revision: 5,
            folder: folder.clone(),
            prompt: "task".into(),
            resume: None,
            model: None,
        };
        let mut c = Confirmation::default();
        for (a, b) in [
            (Provider::Claude, Provider::Codex),
            (Provider::Codex, Provider::Claude),
        ] {
            c.issue_desktop(
                "wrong".into(),
                req.clone(),
                now,
                DesktopMode::for_provider(a, false),
            )
            .unwrap();
            assert!(matches!(
                DesktopLink::take_approved(&mut c, "wrong", &scope, 5, &folder, now, b),
                Err("review_changed")
            ));
            assert!(matches!(
                DesktopLink::take_approved(&mut c, "wrong", &scope, 5, &folder, now, a),
                Err("confirmation_required")
            ));
            c.issue_desktop(
                "good".into(),
                req.clone(),
                now,
                DesktopMode::for_provider(a, false),
            )
            .unwrap();
            let opened = DesktopLink::take_approved(&mut c, "good", &scope, 5, &folder, now, a)
                .unwrap()
                .dispatch(|_| Ok(()))
                .unwrap();
            assert_eq!(opened.status, Status::DraftOpened);
        }
    }

    #[test]
    fn rejects_nonlocal_paths_and_reports_native_dispatch_failures_without_fallback() {
        for path in [
            r"repo",
            r"D:rel",
            r"\\server\share\repo",
            r"\\?\UNC\server\share\repo",
            r"\\.\C:\repo",
            r"D:\",
            r"C:\repo\..",
            r"C:\repo:stream",
            r"C:\repo\trailing ",
            r"C:\repo\\double",
        ] {
            assert!(matches!(
                DesktopLink::new(Path::new(path), "test", DesktopMode::Draft),
                Err("desktop_path_invalid")
            ));
        }
        for (prompt, code) in [("", "invalid_input"), ("x\u{0000}", "invalid_input")] {
            assert!(
                matches!(DesktopLink::new(Path::new(r"C:\repo"), prompt, DesktopMode::Draft), Err(got) if got == code)
            );
        }
        for code in ["desktop_unavailable", "desktop_launch_failed"] {
            let tried = Cell::new(0);
            let result = DesktopLink::new(Path::new(r"C:\repo"), "test", DesktopMode::Draft)
                .unwrap()
                .dispatch(|uri| {
                    tried.set(tried.get() + 1);
                    assert!(uri.contains("&prompt=test"));
                    Err(code)
                });
            assert_eq!(result, Err(code));
            assert_eq!(tried.get(), 1);
        }
    }
}

#[cfg(all(test, unix))]
mod unix_link_tests {
    use super::*;

    #[test]
    fn fixed_posix_composers_encode_literal_folder_and_text_without_sending() {
        for (mode, expected, field) in [
            (DesktopMode::Draft, "codex://threads/new?path=", "prompt"),
            (DesktopMode::ClaudeDraft, "claude://code/new?folder=", "q"),
        ] {
            let link = DesktopLink::new_unix(
                Path::new("/home/user/Мапа & play"),
                "text?
файл &send=1 # %",
                mode,
            )
            .unwrap();
            link.dispatch(|uri| {
                assert!(uri.starts_with(expected));
                let parsed = url::Url::parse(uri).unwrap();
                let pairs: Vec<_> = parsed.query_pairs().into_owned().collect();
                assert_eq!(pairs[0].1, "/home/user/Мапа & play");
                assert_eq!(
                    pairs[1],
                    (
                        field.into(),
                        "text?
файл &send=1 # %"
                            .into()
                    )
                );
                assert_eq!(pairs.len(), 2);
                assert!(parsed.fragment().is_none());
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn posix_rejects_nonlocal_paths_and_only_omits_overlong_prompts_on_explicit_fallback() {
        for invalid in [
            "/",
            "//server/dir",
            "foo",
            "/tmp/../foo",
            "/tmp/bad
path",
            "/foo//bar",
        ] {
            assert!(DesktopLink::new_unix(Path::new(invalid), "task", DesktopMode::Draft).is_err());
        }
        let wide = "😀".repeat(1000);
        assert!(matches!(
            DesktopLink::new_unix(Path::new("/home/user"), &wide, DesktopMode::Draft),
            Err("desktop_link_too_long")
        ));
        let link =
            DesktopLink::new_unix(Path::new("/home/user"), &wide, DesktopMode::FolderOnly).unwrap();
        link.dispatch(|uri| {
            assert_eq!(uri, "codex://threads/new?path=%2Fhome%2Fuser");
            Ok(())
        })
        .unwrap();
    }
}
