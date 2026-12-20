//! Signed update metadata for the public source repository releases.
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use thiserror::Error;
use url::Url;

pub const API: &str = "https://api.github.com/repos/goosevv/GooseDesk/releases?per_page=100";
const REPO: &str = "https://github.com/goosevv/GooseDesk/releases/download";
const PUBLIC_KEY: &str = "dbaa70f6a5e6fcdc72cd6365f33e93f0e0b88b45acee195830037678d3a936f5";
const CHANNEL_PREFIX: &str = "windows-v2-";
const MANIFEST: &str = "update.json";
const SIGNATURE: &str = "update.sig";
const MAX_MANIFEST: u64 = 4096;
const MAX_RELEASE: u64 = 2 * 1024 * 1024;
pub const MAX_INSTALLER: u64 = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("Не удалось связаться с сервером обновлений. Попробуйте позже.")]
    Network,
    #[error("GitHub не предоставил опубликованный релиз. Попробуйте позже.")]
    Release,
    #[error("Не удалось подтвердить подпись обновления.")]
    Signature,
    #[error("Сведения об обновлении не совпадают с релизом.")]
    Manifest,
    #[error("Размер или контрольная сумма установщика не совпадают. Он не запущен.")]
    Checksum,
    #[error("Не удалось сохранить или запустить установщик.")]
    Install,
}

#[derive(Debug, Clone)]
pub struct Offer {
    pub version: Version,
    pub url: Url,
    pub hash: [u8; 32],
    pub size: u64,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: String,
    file: String,
    sha256: String,
    size: Option<u64>,
}

fn stable_version(value: &str) -> Result<Version, UpdateError> {
    let version = Version::parse(value).map_err(|_| UpdateError::Manifest)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || version.to_string() != value
        || [version.major, version.minor, version.patch]
            .iter()
            .any(|&v| v > 65535)
    {
        return Err(UpdateError::Manifest);
    }
    Ok(version)
}

fn installer_name(version: &Version) -> String {
    format!("GooseDesk-Setup-{version}-windows-x64.exe")
}

fn expected_asset(name: &str, tag: &str) -> String {
    format!("{REPO}/{tag}/{name}")
}

impl Release {
    fn published_version(&self) -> Result<Version, UpdateError> {
        if self.draft || self.prerelease {
            return Err(UpdateError::Manifest);
        }
        stable_version(
            self.tag_name
                .strip_prefix(CHANNEL_PREFIX)
                .ok_or(UpdateError::Manifest)?,
        )
    }

    fn asset(&self, name: &str, cap: u64) -> Result<&Asset, UpdateError> {
        let mut matches = self.assets.iter().filter(|asset| asset.name == name);
        let asset = matches.next().ok_or(UpdateError::Manifest)?;
        if matches.next().is_some()
            || asset.browser_download_url != expected_asset(name, &self.tag_name)
            || asset.size == 0
            || asset.size > cap
        {
            return Err(UpdateError::Manifest);
        }
        Ok(asset)
    }
}

/// Restrict redirects as well as initial requests. No arbitrary URL API is exposed.
fn github_destination(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && matches!(
            url.host_str(),
            Some(
                "api.github.com"
                    | "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}

type Body = ureq::Body;

fn get(agent: &ureq::Agent, mut url: Url) -> Result<Body, UpdateError> {
    for _ in 0..=4 {
        if !github_destination(&url) {
            return Err(UpdateError::Manifest);
        }
        let response = agent
            .get(url.as_str())
            .header(
                "User-Agent",
                concat!("GooseDesk/", env!("CARGO_PKG_VERSION")),
            )
            .call()
            .map_err(|_| UpdateError::Network)?;
        match response.status().as_u16() {
            200 => return Ok(response.into_body()),
            301 | 302 | 303 | 307 | 308 => {
                let next = response
                    .headers()
                    .get("Location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or(UpdateError::Network)?;
                url = url.join(next).map_err(|_| UpdateError::Manifest)?;
            }
            _ => return Err(UpdateError::Release),
        }
    }
    Err(UpdateError::Network)
}

fn agent(timeout: u64) -> ureq::Agent {
    use std::time::Duration;
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(timeout)))
        .timeout_connect(Some(Duration::from_secs(7)))
        .build()
        .into()
}

fn small_body(body: Body, max: u64) -> Result<Vec<u8>, UpdateError> {
    let mut bytes = Vec::new();
    body.into_reader()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UpdateError::Network)?;
    if bytes.len() as u64 > max {
        return Err(UpdateError::Manifest);
    }
    Ok(bytes)
}

/// The legacy clients still read /latest; this lane never changes that release.
fn newest_for_channel(
    releases: Vec<Release>,
    current: &Version,
) -> Result<Option<Release>, UpdateError> {
    let mut best: Option<(Version, Release)> = None;
    for release in releases {
        if release.draft || release.prerelease || !release.tag_name.starts_with(CHANNEL_PREFIX) {
            continue;
        }
        let Ok(version) = release.published_version() else {
            continue;
        };
        if &version <= current {
            continue;
        }
        let Some((old, _)) = best.as_ref() else {
            best = Some((version, release));
            continue;
        };
        match version.cmp(old) {
            std::cmp::Ordering::Greater => best = Some((version, release)),
            std::cmp::Ordering::Equal => return Err(UpdateError::Release),
            std::cmp::Ordering::Less => {}
        }
    }
    Ok(best.map(|(_, release)| release))
}

pub fn check(current_version: &str) -> Result<Option<Offer>, UpdateError> {
    let agent = agent(12);
    let releases: Vec<Release> = serde_json::from_slice(&small_body(
        get(&agent, Url::parse(API).map_err(|_| UpdateError::Manifest)?)?,
        MAX_RELEASE,
    )?)
    .map_err(|_| UpdateError::Manifest)?;
    let current = stable_version(current_version)?;
    let Some(release) = newest_for_channel(releases, &current)? else {
        return Ok(None);
    };
    let manifest = release.asset(MANIFEST, MAX_MANIFEST)?;
    let signature = release.asset(SIGNATURE, 64)?;
    if signature.size != 64 {
        return Err(UpdateError::Signature);
    }
    let read_asset = |asset: &Asset| -> Result<Vec<u8>, UpdateError> {
        let url = Url::parse(&asset.browser_download_url).map_err(|_| UpdateError::Manifest)?;
        let bytes = small_body(get(&agent, url)?, asset.size)?;
        if bytes.len() as u64 != asset.size {
            return Err(UpdateError::Manifest);
        }
        Ok(bytes)
    };
    let key: [u8; 32] = hex::decode(PUBLIC_KEY)
        .map_err(|_| UpdateError::Signature)?
        .try_into()
        .map_err(|_| UpdateError::Signature)?;
    let bytes = read_asset(manifest)?;
    let signature = read_asset(signature)?;
    verify_offer(&release, &current, &bytes, &signature, &key).map(Some)
}

fn verify_offer(
    release: &Release,
    current: &Version,
    bytes: &[u8],
    signature: &[u8],
    key: &[u8; 32],
) -> Result<Offer, UpdateError> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_MANIFEST {
        return Err(UpdateError::Manifest);
    }
    let key = VerifyingKey::from_bytes(key).map_err(|_| UpdateError::Signature)?;
    let signature = Signature::from_slice(signature).map_err(|_| UpdateError::Signature)?;
    key.verify_strict(bytes, &signature)
        .map_err(|_| UpdateError::Signature)?;
    let parsed: Manifest = serde_json::from_slice(bytes).map_err(|_| UpdateError::Manifest)?;
    let version = stable_version(&parsed.version)?;
    if version <= *current
        || release.published_version()? != version
        || parsed.file != installer_name(&version)
    {
        return Err(UpdateError::Manifest);
    }
    let asset = release.asset(&parsed.file, MAX_INSTALLER)?;
    if parsed.size.is_some_and(|size| size != asset.size)
        || parsed.sha256.len() != 64
        || !parsed
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(UpdateError::Manifest);
    }
    let hash = hex::decode(&parsed.sha256)
        .map_err(|_| UpdateError::Manifest)?
        .try_into()
        .map_err(|_| UpdateError::Manifest)?;
    let url = Url::parse(&asset.browser_download_url).map_err(|_| UpdateError::Manifest)?;
    Ok(Offer {
        version,
        url,
        hash,
        size: asset.size,
    })
}

pub fn verify_bytes<R: Read, W: Write>(
    mut input: R,
    mut output: W,
    offer: &Offer,
) -> Result<(), UpdateError> {
    if offer.size == 0 || offer.size > MAX_INSTALLER {
        return Err(UpdateError::Manifest);
    }
    let mut count = 0;
    let mut digest = Sha256::new();
    let mut chunk = [0u8; 32768];
    loop {
        let read = input.read(&mut chunk).map_err(|_| UpdateError::Install)?;
        if read == 0 {
            break;
        }
        count += read as u64;
        if count > offer.size {
            return Err(UpdateError::Checksum);
        }
        digest.update(&chunk[..read]);
        output
            .write_all(&chunk[..read])
            .map_err(|_| UpdateError::Install)?;
    }
    if count != offer.size || digest.finalize().as_slice() != offer.hash {
        return Err(UpdateError::Checksum);
    }
    Ok(())
}

pub fn download<W: Write>(offer: &Offer, output: W) -> Result<(), UpdateError> {
    let body = get(&agent(90), offer.url.clone())?;
    verify_bytes(body.into_reader(), output, offer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    fn fixture() -> (Release, SigningKey, Vec<u8>) {
        let file = installer_name(&Version::new(1, 2, 3));
        let release = Release {
            tag_name: "windows-v2-1.2.3".into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: file.clone(),
                browser_download_url: expected_asset(&file, "windows-v2-1.2.3"),
                size: 3,
            }],
        };
        let key = SigningKey::from_bytes(&[7; 32]); // Test key only; never accepted by the app.
        let metadata = serde_json::to_vec(&json!({
            "version":"1.2.3","file":file,"sha256":hex::encode(Sha256::digest(b"abc")),"size":3
        }))
        .unwrap();
        (release, key, metadata)
    }

    #[test]
    fn verifies_raw_signature_and_artifact_digest() {
        let (release, key, mut bytes) = fixture();
        let sig = key.sign(&bytes).to_bytes();
        let current = Version::new(1, 2, 2);
        let offer = verify_offer(
            &release,
            &current,
            &bytes,
            &sig,
            key.verifying_key().as_bytes(),
        )
        .unwrap();
        assert!(verify_bytes(&b"abc"[..], std::io::sink(), &offer).is_ok());
        for payload in [&b"ab"[..], &b"bad"[..], &b"abcd"[..]] {
            assert!(matches!(
                verify_bytes(payload, std::io::sink(), &offer),
                Err(UpdateError::Checksum)
            ));
        }
        bytes.push(b' ');
        assert!(matches!(
            verify_offer(
                &release,
                &current,
                &bytes,
                &sig,
                key.verifying_key().as_bytes()
            ),
            Err(UpdateError::Signature)
        ));
    }

    #[test]
    fn rejects_older_tags_foreign_urls_and_wrong_signature_keys() {
        let (mut release, key, bytes) = fixture();
        let sig = key.sign(&bytes).to_bytes();
        let pubkey = key.verifying_key();
        assert!(
            verify_offer(
                &release,
                &Version::new(1, 2, 3),
                &bytes,
                &sig,
                pubkey.as_bytes()
            )
            .is_err()
        );
        assert!(verify_offer(&release, &Version::new(1, 2, 2), &bytes, &sig, &[0; 32]).is_err());
        // Existing 0.3–0.5.0 installations trust the old repository. This bridge
        // must only offer updates resolving to the new channel in its own runtime.
        release.assets[0].browser_download_url = format!(
            "https://github.com/goosevv/GooseDesk-downloads/releases/download/{}/{}",
            release.tag_name, release.assets[0].name
        );
        assert!(
            verify_offer(
                &release,
                &Version::new(1, 2, 2),
                &bytes,
                &sig,
                pubkey.as_bytes()
            )
            .is_err()
        );
        release.assets[0].browser_download_url = "https://github.com/another/release.exe".into();
        assert!(
            verify_offer(
                &release,
                &Version::new(1, 2, 2),
                &bytes,
                &sig,
                pubkey.as_bytes()
            )
            .is_err()
        );
    }

    #[test]
    fn isolated_channel_skips_intermediate_versions_but_never_accepts_other_lanes() {
        fn release(tag: &str, draft: bool, prerelease: bool) -> Release {
            Release {
                tag_name: tag.into(),
                draft,
                prerelease,
                assets: vec![],
            }
        }
        let current = Version::new(0, 6, 16);
        let candidates = vec![
            release("v0.6.99", false, false),
            release("v0.6.99-macos-linux", false, false),
            release("windows-v2-0.6.17", false, false),
            release("windows-v2-0.6.20", false, false),
            release("windows-v2-0.6.21", true, false),
            release("windows-v2-0.6.22", false, true),
            release("windows-v2-0.6.99-preview", false, false),
        ];
        let chosen = newest_for_channel(candidates, &current).unwrap().unwrap();
        assert_eq!(chosen.tag_name, "windows-v2-0.6.20");
        let none = vec![
            release("windows-v2-0.6.15", false, false),
            release("windows-v2-0.6.16", false, false),
            release("v1.0.0", false, false),
        ];
        assert!(newest_for_channel(none, &current).unwrap().is_none());
    }

    #[test]
    fn rejects_non_github_http_credentials_and_nonstandard_ports() {
        for url in [
            "http://github.com/",
            "https://github.com:9000/",
            "https://github.com.example.org/",
            "https://user@github.com/",
            "https://example.org/",
            "https://github.com/#fragment",
        ] {
            assert!(!github_destination(&Url::parse(url).unwrap()), "{url}");
        }
        assert!(github_destination(&Url::parse(API).unwrap()));
        assert!(github_destination(
            &Url::parse("https://release-assets.githubusercontent.com/example").unwrap()
        ));
    }
}
