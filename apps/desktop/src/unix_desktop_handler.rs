//! Resolve only genuine, locally installed Desktop handlers. Never fall back
//! to a terminal, a browser, an arbitrary URL, or an arbitrary executable.
use crate::desktop_handoff::{DesktopLink, Opened, Provider};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, &'static str>;

pub(crate) struct Handler(PathBuf);

#[cfg(target_os = "macos")]
impl Handler {
    pub(crate) fn find(provider: Provider) -> Result<Self> {
        let (scheme, requirement) = match provider {
            Provider::Codex => (
                "codex://threads/new",
                r#"anchor apple generic and certificate leaf[subject.OU] = "2DC432GLL2""#,
            ),
            Provider::Claude => (
                "claude://code/new",
                r#"anchor apple generic and identifier "com.anthropic.claudefordesktop" and certificate leaf[subject.OU] = "Q6L2SF6YDW""#,
            ),
        };
        // Launch Services lookup only: this does not open the client or send
        // it data. The fixed scheme cannot come from a card.
        let result = Command::new("/usr/bin/osascript")
            .args([
                "-l",
                "JavaScript",
                "-e",
                r#"
                ObjC.import('AppKit');
                function run(argv) {
                    const link = $.NSURL.URLWithString($(argv[0]));
                    const app = $.NSWorkspace.sharedWorkspace.URLForApplicationToOpenURL(link);
                    return ObjC.unwrap(app.path);
                }
                "#,
                "--",
                scheme,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "desktop_unavailable")?;
        let path = result
            .status
            .success()
            .then(|| String::from_utf8(result.stdout).ok())
            .flatten()
            .ok_or("desktop_unavailable")?;
        let app = PathBuf::from(path.trim_end_matches(['\r', '\n']));
        if !app.is_absolute() || app.extension().is_none_or(|ext| ext != "app") || !app.is_dir() {
            return Err("desktop_unavailable");
        }
        let verified = Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "-R", requirement])
            .arg(&app)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "desktop_unavailable")?;
        if !verified.success() {
            return Err("desktop_unavailable");
        }
        Ok(Self(app))
    }

    pub(crate) fn open(self, link: DesktopLink) -> Result<Opened> {
        link.dispatch(|url| {
            let mut cmd = Command::new("/usr/bin/open");
            // Explicitly target the verified bundle rather than the browser or
            // a subsequently changed default URI handler.
            cmd.arg("-a").arg(&self.0).arg(url);
            status(cmd)
        })
    }
}

#[cfg(target_os = "linux")]
fn declares_scheme(text: &str, scheme: &str) -> bool {
    let mut in_entry = false;
    let mut mime = None;
    let mut exec = None;
    let mut kind = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
        } else if in_entry && let Some((key, value)) = line.split_once('=') {
            let slot = match key {
                "Type" => &mut kind,
                "MimeType" => &mut mime,
                "Exec" => &mut exec,
                "Hidden" if value == "true" => return false,
                _ => continue,
            };
            if slot.replace(value).is_some() {
                return false;
            }
        }
    }
    kind == Some("Application")
        && mime.is_some_and(|m| m.split(';').any(|entry| entry == scheme))
        && exec.is_some_and(|cmd| {
            cmd.split_ascii_whitespace()
                .any(|part| matches!(part, "%u" | "%U"))
        })
}

#[cfg(target_os = "linux")]
impl Handler {
    pub(crate) fn find(provider: Provider) -> Result<Self> {
        use std::{
            fs,
            os::unix::fs::{MetadataExt, PermissionsExt},
            path::Path,
        };
        let (package, scheme) = match provider {
            Provider::Codex => ("chatgpt", "x-scheme-handler/codex"),
            Provider::Claude => ("claude-desktop", "x-scheme-handler/claude"),
        };
        // The published Ubuntu/Debian package names are stable; the .desktop
        // basename is not part of either provider contract. Ask dpkg for the
        // installed official package's registered files rather than guessing it.
        let query = |args: &[&str]| -> Result<String> {
            let output = Command::new("/usr/bin/dpkg-query")
                .env("LC_ALL", "C")
                .args(args)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .map_err(|_| "desktop_unavailable")?;
            if !output.status.success() || output.stdout.len() > 256 * 1024 {
                return Err("desktop_unavailable");
            }
            String::from_utf8(output.stdout).map_err(|_| "desktop_unavailable")
        };
        let installed = query(&["--show", "--showformat=${Status}", package])?;
        if installed.trim() != "install ok installed" {
            return Err("desktop_unavailable");
        }
        let system = Path::new("/usr/share/applications");
        for line in query(&["--listfiles", package])?.lines() {
            let path = PathBuf::from(line);
            if path.parent() != Some(system) || path.extension().is_none_or(|ext| ext != "desktop")
            {
                continue;
            }
            // Allow only package-managed system entries, not per-user overrides
            // of a scheme handler or an Exec found in the project/PATH.
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let trusted = path.ancestors().all(|p| {
                fs::symlink_metadata(p).is_ok_and(|m| {
                    !m.file_type().is_symlink()
                        && m.uid() == 0
                        && m.permissions().mode() & 0o022 == 0
                })
            });
            if trusted
                && meta.is_file()
                && meta.len() < 32_768
                && fs::read_to_string(&path).is_ok_and(|text| declares_scheme(&text, scheme))
            {
                if Path::new("/usr/bin/gio").is_file() {
                    return Ok(Self(path));
                }
            }
        }
        Err("desktop_unavailable")
    }

    pub(crate) fn open(self, link: DesktopLink) -> Result<Opened> {
        link.dispatch(|url| {
            let mut cmd = Command::new("/usr/bin/gio");
            // GIO parses the trusted desktop entry and passes a single URI;
            // it does not ask xdg-open for an arbitrary default association.
            cmd.env("PATH", "/usr/bin:/bin")
                .arg("launch")
                .arg(&self.0)
                .arg(url);
            status(cmd)
        })
    }
}

fn status(mut cmd: Command) -> Result<()> {
    if cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "desktop_launch_failed")?
        .success()
    {
        Ok(())
    } else {
        Err("desktop_launch_failed")
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::declares_scheme;

    #[test]
    fn desktop_mapping_requires_exact_protocol_and_uri_argument() {
        let installed = "[Desktop Entry]\nType=Application\nExec=/usr/bin/chatgpt %U\nMimeType=text/plain;x-scheme-handler/codex;\n";
        assert!(declares_scheme(installed, "x-scheme-handler/codex"));
        assert!(!declares_scheme(installed, "x-scheme-handler/claude"));
        assert!(!declares_scheme(
            &installed.replace("%U", "%F"),
            "x-scheme-handler/codex"
        ));
        assert!(!declares_scheme(
            &installed.replace("[Desktop Entry]", "[Desktop Action example]"),
            "x-scheme-handler/codex"
        ));
        assert!(!declares_scheme(
            &format!("{installed}Hidden=true\n"),
            "x-scheme-handler/codex"
        ));
        assert!(!declares_scheme(
            &format!("{installed}Exec=another %U\n"),
            "x-scheme-handler/codex"
        ));
    }
}
