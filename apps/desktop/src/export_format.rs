//! Narrow native export format boundary. This is not a file-system interface.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ExportFormat {
    Markdown,
    Png,
    Workspace,
}
impl ExportFormat {
    pub(crate) fn from_suggestion(name: &str) -> Option<Self> {
        // The page may suggest only a GooseDesk basename, never a path.
        if !name.starts_with("GooseDesk")
            || name.chars().count() > 132
            || name
                .chars()
                .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
        {
            return None;
        }
        match name.rsplit_once('.')?.1 {
            "md" => Some(Self::Markdown),
            "png" => Some(Self::Png),
            "goosedesk" if name == "GooseDesk.goosedesk" => Some(Self::Workspace),
            _ => None,
        }
    }
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Png => "png",
            Self::Workspace => "goosedesk",
        }
    }
    fn max_bytes(self) -> usize {
        match self {
            Self::Markdown => 16 * 1024 * 1024,
            // 16 million RGBA pixels plus PNG framing; authored canvas exports stay below this.
            Self::Png => 66 * 1024 * 1024,
            Self::Workspace => goosedesk_core::transfer::MAX_BUNDLE_BYTES,
        }
    }
    pub(crate) fn valid(self, bytes: &[u8]) -> bool {
        if bytes.is_empty() || bytes.len() > self.max_bytes() {
            return false;
        }
        match self {
            Self::Markdown => std::str::from_utf8(bytes).is_ok(),
            Self::Workspace => serde_json::from_slice::<goosedesk_core::transfer::Bundle>(bytes)
                .is_ok_and(|bundle| bundle.into_parts().is_ok()),
            Self::Png => {
                if bytes.len() < 33 || bytes.get(..16) != Some(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR") {
                    return false;
                }
                let dim = |i| {
                    u32::from_be_bytes(bytes[i..i + 4].try_into().expect("validated header length"))
                };
                let (w, h) = (dim(16), dim(20));
                w > 0
                    && w <= 8192
                    && h > 0
                    && h <= 8192
                    && u64::from(w) * u64::from(h) <= 16_000_000
            }
        }
    }
}

// Tauri receives an InvokeBody::Json both through the custom IPC protocol
// and its postMessage fallback. A string avoids V8/Rust per-byte JSON Values.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<'a> {
    version: u8,
    name: &'a str,
    lang: Language,
    base64: &'a str,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Language {
    Ru,
    Uk,
    En,
}

#[derive(Debug)]
pub(crate) struct Request<'a> {
    pub(crate) name: &'a str,
    pub(crate) lang: Language,
    pub(crate) format: ExportFormat,
    pub(crate) data: Vec<u8>,
}

impl<'a> Request<'a> {
    pub(crate) fn decode(json: &'a serde_json::Value) -> Option<Self> {
        let request = Envelope::deserialize(json).ok()?;
        if request.version != 1 {
            return None;
        }
        let format = ExportFormat::from_suggestion(request.name)?;
        let data = decode_bounded(request.base64, format.max_bytes())?;
        format.valid(&data).then_some(Self {
            name: request.name,
            lang: request.lang,
            format,
            data,
        })
    }
}

fn decode_bounded(encoded: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let len = encoded.len();
    if len == 0 || len > max_bytes.div_ceil(3) * 4 || len % 4 != 0 {
        return None;
    }
    let data = STANDARD.decode(encoded).ok()?;
    // Up to two extra decoded bytes can share the same encoded length.
    (data.len() <= max_bytes).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_json_envelope_exactly_as_serialized_by_either_ipc_transport() {
        use serde_json::json;
        let expected = "# Тест\n".as_bytes();
        let payload = json!({
            "version": 1, "name": "GooseDesk - Дерево.md", "lang": "uk",
            "base64": STANDARD.encode(expected),
        });
        let direct: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&payload).unwrap()).unwrap();
        let fallback: serde_json::Value = serde_json::from_str(
            &serde_json::to_string(&json!({"cmd":"save_export_file", "payload":payload})).unwrap(),
        )
        .unwrap();
        for json in [&direct, &fallback["payload"]] {
            let parsed = Request::decode(json).unwrap();
            assert_eq!(parsed.name, "GooseDesk - Дерево.md");
            assert_eq!(parsed.lang, Language::Uk);
            assert_eq!(parsed.format, ExportFormat::Markdown);
            assert_eq!(parsed.data, expected);
        }
    }

    #[test]
    fn bounded_base64_and_exact_metadata_are_required() {
        use serde_json::json;
        let payload = json!({
            "version": 1, "name": "GooseDesk.md", "lang":"en", "base64":"YQ==",
        });
        for (key, value) in [
            ("version", json!(2)),
            ("name", json!("GooseDesk/other.md")),
            ("name", json!("GooseDesk.png")),
            ("lang", json!("ex")),
            ("base64", json!([97])),
            ("base64", json!("YQ==\n")),
            ("base64", json!("YQ")),
            ("path", json!("other.md")),
        ] {
            let mut invalid = payload.clone();
            invalid[key] = value;
            assert!(Request::decode(&invalid).is_none(), "{key}");
        }
        assert!(Request::decode(&json!([97])).is_none());
        assert_eq!(decode_bounded("YQ==", 1).as_deref(), Some(&b"a"[..]));
        assert!(decode_bounded("YWI=", 1).is_none()); // same encoded length, too many decoded bytes
        assert!(decode_bounded("YWFhYQ==", 3).is_none()); // encoded length already too large
        assert!(decode_bounded("", 3).is_none());
        assert!(decode_bounded("-w==", 3).is_none()); // not base64url
    }

    #[test]
    fn only_supported_basenames_and_bounded_documents() {
        assert_eq!(
            ExportFormat::from_suggestion("GooseDesk - Дерево (crop).png"),
            Some(ExportFormat::Png)
        );
        assert_eq!(
            ExportFormat::from_suggestion("GooseDesk.goosedesk"),
            Some(ExportFormat::Workspace)
        );
        for name in [
            "GooseDesk.exe",
            "GooseDesk/../note.md",
            "GooseDesk\\file.md",
            "GooseDesk:thing.md",
            "C:\\GooseDesk.md",
            "GooseDesk\n.md",
        ] {
            assert!(ExportFormat::from_suggestion(name).is_none(), "{name}");
        }
        assert!(ExportFormat::Markdown.valid(b"# Synthetic note\n"));
        assert!(!ExportFormat::Markdown.valid(b"\xff"));
        assert!(!ExportFormat::Png.valid(b"not png"));
        assert!(
            !ExportFormat::Workspace
                .valid(br#"{"format":"another-format","version":2,"projects":[]}"#)
        );
        assert!(ExportFormat::Workspace.valid(
            br#"{"format":"goosedesk-workspace","version":2,"projects":[],"positions":[]}"#
        ));
        let mut png =
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x20\0\0\0\x20\x08\x06\0\0\0\0\0\0\0".to_vec();
        assert!(ExportFormat::Png.valid(&png));
        png[16] = 0x20;
        assert!(!ExportFormat::Png.valid(&png));
    }
}
