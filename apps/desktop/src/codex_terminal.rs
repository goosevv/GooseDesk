//! Exact first-party Windows x64 Codex CLI package resolution. Neither npm nor
//! the PATH shim is executed. Known-folder discovery is read-only; no real
//! task starts until the separate foreground command is explicitly confirmed.
use crate::codex_native::{Result, pin_local_directories, reparse};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{
        Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ},
        System::{
            Com::CoTaskMemFree, SystemInformation::GetSystemDirectoryW,
            Threading::CREATE_NEW_CONSOLE,
        },
        UI::Shell::{FOLDERID_LocalAppData, FOLDERID_RoamingAppData, SHGetKnownFolderPath},
    },
    core::GUID,
};

pub(crate) const VERSION: &str = "0.179.0";
const TARGET: &str = "x86_64-pc-windows-msvc";
const EXE: &str = "bin/codex.exe";
const ALIAS: &str = "@openai/codex-win32-x64";

// From the npm registry's actual @openai/codex@0.179.0-win32-x64 tarball,
// verified against its published SHA-512 integrity before any entry was read.
// https://registry.npmjs.org/@openai/codex/-/codex-0.179.0-win32-x64.tgz
// Do not require unpackaged executables (sandbox-service / exec-server), and
// do not allow extra DLLs or helpers in the verified vendor tree.
#[rustfmt::skip]
const FILES: &[(&str, u64, &str)] = &[
    ("bin/codex-code-mode-host.exe", 67982128, "99dda69333934211bbe36af14bd281dfd9627f82926bb383dd48d40758217cfa"),
    ("bin/codex.exe", 406134576, "a6820f2e507da17ca63f7d27b0ab1dae8481895f99f8f3192924c6c0fddd2213"),
    ("codex-package.json", 206, "65b72e43c4f12372f9b600283f644522fbaa180abbc394e84f5b54ee5a777ff2"),
    ("codex-path/rg.exe", 4074496, "a140ac0ec5346e6aa59e13bdb09f001237632bafcede54c13b885e08efcecf64"),
    ("codex-resources/codex-command-runner.exe", 2282288, "3ad337c73777210c366cb95898b62e95bcc131fb37025088b1780d9ec71f6eb4"),
    ("codex-resources/codex-windows-sandbox-setup.exe", 8767280, "234e98f05228836f1702e1fa0046f1a30d5222ad20ebda6f76b3ed76d18b5040"),
    ("codex-resources/voice/NOTICE.md", 2439, "473fcf8ccb68ce726111d016d133f0555adba730d057591512f3f71fb46aeb6e"),
    ("codex-resources/voice/bin/codex-voice-host.exe", 9265968, "dd6908de13ac0e9c92e1fede845b3dca8b26a4d2b9748b9fd944e16886e09191"),
    ("codex-resources/voice/bin/gio-2.0-0.dll", 1695536, "1600bd9354bd6c51dd079646bf2a1acdd4cf825d2514b34eaddaeeb24ad1b2c4"),
    ("codex-resources/voice/bin/glib-2.0-0.dll", 1390896, "bef697d07224d26510a305370c1152e39bcfc0aa3f45c36bbce7dc22f315cd56"),
    ("codex-resources/voice/bin/gmodule-2.0-0.dll", 34600, "a6847e13d15de8465b446822aa3e987ecbfac45575051f18088dd2de79d15ca5"),
    ("codex-resources/voice/bin/gobject-2.0-0.dll", 348464, "d20a24f0b3c1740b8f6407c527c7c43da5e157f03d69d9714c939d0709de963b"),
    ("codex-resources/voice/bin/gstapp-1.0-0.dll", 100144, "5fc1106f572ce253b6812166b0d966e80cd38ff9da0c651ec34b48ab133ce082"),
    ("codex-resources/voice/bin/gstapp.dll", 25392, "2163c2f877c88e6e5badf2540495a51ae59abc33ab7503ce67b7c0b70b033021"),
    ("codex-resources/voice/bin/gstaudio-1.0-0.dll", 512304, "8f5aa8cb76903e7d620160cf63f3c55b91ca5bbbb12ee13f5bbe3397362aac58"),
    ("codex-resources/voice/bin/gstaudioconvert.dll", 48432, "7d798abbaf36cb863b44f74b284db152d25437bf5f54022fec70058582c57baf"),
    ("codex-resources/voice/bin/gstaudioresample.dll", 45360, "1a965d2bc3ec3b9ae7dc21c6ab57d858e6dcf0e86a7704b8edcf2239c8255929"),
    ("codex-resources/voice/bin/gstbase-1.0-0.dll", 484144, "32d56ec468c5efd2091166247ff41e186c3bd679b9dd26785b1941663f29b54f"),
    ("codex-resources/voice/bin/gstcoreelements.dll", 409904, "9b2b09fa6316d2758132d70a16bcbeb5c0beb2d7e051eefd89353d3d2292403f"),
    ("codex-resources/voice/bin/gstnet-1.0-0.dll", 116528, "58957fb622a8726ddc7e8a221b77a5dd694bac509d15b12f452fa8eacf9d88a9"),
    ("codex-resources/voice/bin/gstopus.dll", 69424, "9fb1809b5ac9ceedafa09fec0fc97e76eb5155a9e74ee110947b465b4dfd5ce7"),
    ("codex-resources/voice/bin/gstpbutils-1.0-0.dll", 262448, "eae2732593d812e90ff5a9a3eb44a28043d000b454263b5d71c6215c0ffbba49"),
    ("codex-resources/voice/bin/gstreamer-1.0-0.dll", 1257264, "ecf31c324f08edd24dfccdcff1335f68fda402b2a3a0e448ecef4cd4b65d076d"),
    ("codex-resources/voice/bin/gstrtp-1.0-0.dll", 167216, "d7271770d2dbff3238a32a1508c2d652554dced233a59776cec2b751e7052cde"),
    ("codex-resources/voice/bin/gstrtp.dll", 607536, "2f01a24f33be3669c0ad64cf51adda39314db94bdda98ffd3b6681664164645e"),
    ("codex-resources/voice/bin/gstrtpmanager.dll", 501040, "cd44ece54a29ec23a253e66b8f455f602eee174064e75ab196119e95e808f9dd"),
    ("codex-resources/voice/bin/gsttag-1.0-0.dll", 254256, "a659d3ea226554e646d4608f8698762c27e70f436ddd7ac58f0f006b49ab3d67"),
    ("codex-resources/voice/bin/gstvideo-1.0-0.dll", 769840, "1bf95846839cee9d33db0df3451abe47ee26cdb20c9a7012af365ab75502d620"),
    ("codex-resources/voice/bin/intl-8.dll", 25392, "e71dabd53e4cc59db8842d5b85b99ff7d4fffdc900ed5b3324c9fc4c024caed1"),
    ("codex-resources/voice/bin/libffi-8.dll", 43312, "f47d4ee6472fcb2c974dbdab9beb658c25ddc41b18b0e33dc4404b7f9fa56913"),
    ("codex-resources/voice/bin/opus.dll", 440112, "f854c0d6e2310cdd591bb4ff2430068199ff5c93a1bd040aceb085f3144a613d"),
    ("codex-resources/voice/bin/pcre2-8.dll", 397616, "65201712bfff7813e949dc2b5e648c91b9a05b5b2155f99ae8fd8476f651c758"),
    ("codex-resources/voice/bin/vcruntime140.dll", 123472, "184146852727a9db4eea06178716bec3cdbb1015c911f6b0f915b184ad7775b2"),
    ("codex-resources/voice/bin/z.dll", 105264, "228d96b8b2379358edbbb41869c65a0786dfb5b9506eda92b1e2afed6ce82e05"),
    ("codex-resources/voice/licenses/LGPL-2.1.txt", 26934, "c7ce1276717604c29c5469179a2f368eac42846557be671bb52f4e16e884b2ad"),
    ("codex-resources/voice/licenses/Opus.txt", 1989, "cbd8bd07329a234413710c02b19d22c0cf78fc451882593e817130779b5455e3"),
    ("codex-resources/voice/licenses/PCRE2.md", 4115, "4195c519dcfe4a4ffedc4b8ccc5d49e4dd02efd5ece6b69a4fba5d20080902a9"),
    ("codex-resources/voice/licenses/libffi.txt", 1153, "e2a9b884b1c5d718efd6121457a1fbe7ece431352ca75c901260cef2e7d040e5"),
    ("codex-resources/voice/licenses/proxy-libintl.txt", 25774, "aa092600e3f475f0a55821fb9c529583d8e23e41bf0461254f02fcf94d3a32c2"),
    ("codex-resources/voice/licenses/sljit.txt", 1469, "37c7a090fc61388430d63fc97bf8a22ffce92d3ca2249aac572cfaf411d3070f"),
    ("codex-resources/voice/licenses/zlib.txt", 1024, "439c75ab12b340c5362b9d4b08ff05ec3a4d0eb7667a6fff49a9b16d8795c78e"),
    ("codex-resources/voice/manifest.json", 4773, "74661559a0e8e1ecd5f4f42c0e21f56a56fb226a0cb6ba8869cf8d1b05b1b23a"),
    ("codex-resources/voice/runtime.json", 16894, "9be456c3821d7349a7427b1f66d3eeabe94628c00473e2188a823c33cae09a83"),
    ("codex-resources/voice/sources.json", 4911, "5613f37012effc3e28cdad52a7c88b9098aaaf7aae43f3cb7199f55ffbb15908"),
    ("codex-resources/voice/windows-crt.json", 1385, "d16939bc85da395ded5411724fed84ffd36810b78d47c756cf094b0956bc3892"),
];

pub(crate) struct VerifiedPackage {
    pub(crate) executable: PathBuf,
    root: PathBuf,
    // Protect the verified files from modification or rename for the lifetime of
    // the native lease. The caller retains it from checks through process exit.
    _pins: Vec<File>,
}

fn supported_environment() -> Result<()> {
    // This is not an MSIX package and cannot attest the registered core. Fail
    // closed for this mode instead of switching the user's Codex mode for them.
    if std::env::var_os("CODEX_WINDOWS_REGISTERED_CORE").is_some() {
        return Err("cli_unsupported_install");
    }
    Ok(())
}

fn verified_file(path: &Path, len: u64, digest: &str) -> Result<File> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| "cli_missing_files")?;
    let metadata = file.metadata().map_err(|_| "cli_invalid")?;
    if !metadata.is_file() || reparse(&metadata) || metadata.len() != len {
        return Err("cli_invalid");
    }
    if path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("exe"))
    {
        let mut head = [0u8; 64];
        file.read_exact(&mut head).map_err(|_| "cli_invalid")?;
        let offset = u32::from_le_bytes(head[60..64].try_into().unwrap()) as u64;
        if &head[..2] != b"MZ" || !(64..=65_536).contains(&offset) {
            return Err("cli_invalid");
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|_| "cli_invalid")?;
        let mut machine = [0u8; 6];
        file.read_exact(&mut machine).map_err(|_| "cli_invalid")?;
        if machine != *b"PE\0\0\x64\x86" {
            return Err("cli_invalid");
        }
        file.seek(SeekFrom::Start(0)).map_err(|_| "cli_invalid")?;
    }
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|_| "cli_invalid")?;
    if hex::encode(hasher.finalize()) != digest {
        return Err("cli_invalid");
    }
    Ok(file)
}

fn expected_layout() -> BTreeMap<PathBuf, BTreeSet<OsString>> {
    let mut dirs = BTreeMap::<PathBuf, BTreeSet<OsString>>::new();
    for (name, _, _) in FILES {
        let file = Path::new(name);
        for item in file
            .ancestors()
            .take_while(|item| !item.as_os_str().is_empty())
        {
            if let (Some(parent), Some(child)) = (item.parent(), item.file_name()) {
                dirs.entry(parent.to_owned())
                    .or_default()
                    .insert(child.to_owned());
            }
        }
    }
    dirs
}

fn check_layout(root: &Path, expected: &BTreeMap<PathBuf, BTreeSet<OsString>>) -> Result<()> {
    for (directory, allowed) in expected {
        let entries = fs::read_dir(root.join(directory)).map_err(|_| "cli_missing_files")?;
        let mut count = 0;
        for entry in entries {
            let entry = entry.map_err(|_| "cli_invalid")?;
            if !allowed.contains(&entry.file_name()) {
                return Err("cli_extra_files");
            }
            count += 1;
        }
        if count != allowed.len() {
            return Err("cli_missing_files");
        }
    }
    Ok(())
}

/// A picker may select the vendor root itself, its bin or vendor directory, or
/// its exact npm package root. Only check fixed layouts, never scan descendants
/// of arbitrary selected folders and never execute any wrappers or scripts.
fn vendor_root(selected: &Path) -> Result<PathBuf> {
    let leaf = selected.file_name().ok_or("cli_invalid")?;
    if leaf.eq_ignore_ascii_case(TARGET) {
        return Ok(selected.to_owned());
    }
    if leaf.eq_ignore_ascii_case("bin") {
        let parent = selected.parent().ok_or("cli_invalid")?;
        if parent
            .file_name()
            .is_some_and(|part| part.eq_ignore_ascii_case(TARGET))
        {
            return Ok(parent.to_owned());
        }
    }
    if leaf.eq_ignore_ascii_case("vendor") {
        return Ok(selected.join(TARGET));
    }
    if leaf.eq_ignore_ascii_case("codex-win32-x64") || leaf.eq_ignore_ascii_case("codex") {
        return Ok(selected.join("vendor").join(TARGET));
    }
    // An official unpacked bundle may have an arbitrary root name; only an
    // exact byte-for-byte match to the complete bundled tree can succeed.
    Ok(selected.to_owned())
}

pub(crate) fn check(directory: &Path) -> Result<VerifiedPackage> {
    supported_environment()?;
    let candidate = vendor_root(directory)?;
    let (root, mut pins) = pin_local_directories(&candidate).map_err(|_| "cli_invalid")?;
    let root = fs::canonicalize(root).map_err(|_| "cli_invalid")?;
    let expected = expected_layout();
    // Reject reparse points and hold each expected subdirectory open before
    // querying it or touching any file. No scan enters an unknown directory.
    for directory in expected.keys().filter(|path| !path.as_os_str().is_empty()) {
        let (_, mut lease) =
            pin_local_directories(&root.join(directory)).map_err(|_| "cli_missing_files")?;
        pins.append(&mut lease);
    }
    check_layout(&root, &expected)?;
    for (name, size, digest) in FILES {
        pins.push(verified_file(&root.join(name), *size, digest)?);
    }
    Ok(VerifiedPackage {
        executable: root.join(EXE),
        root,
        _pins: pins,
    })
}

fn known_folder(folder: &GUID) -> Option<PathBuf> {
    let mut name = null_mut();
    let status = unsafe { SHGetKnownFolderPath(folder, 0, null_mut(), &mut name) };
    let limit = 32768usize;
    let path = if status >= 0 && !name.is_null() {
        (0..limit).find(|i| unsafe { *name.add(*i) == 0 }).map(|n| {
            PathBuf::from(OsString::from_wide(unsafe {
                std::slice::from_raw_parts(name, n)
            }))
        })
    } else {
        None
    };
    if !name.is_null() {
        unsafe {
            CoTaskMemFree(name.cast());
        }
    }
    path
}

fn candidates(appdata: &Path) -> [PathBuf; 3] {
    let modules = appdata.join("npm").join("node_modules");
    let launcher = modules.join("@openai").join("codex");
    let nested = launcher.join("node_modules").join(ALIAS);
    let hoisted = modules.join(ALIAS);
    [nested, hoisted, launcher].map(|path| path.join("vendor").join(TARGET))
}

/// No environment-controlled roots, PATH, project cwd, recursion or wrappers.
pub(crate) fn discover() -> Result<VerifiedPackage> {
    supported_environment()?;
    let mut last = "cli_missing_files";
    let mut attempted = BTreeSet::new();
    for known in [&FOLDERID_RoamingAppData, &FOLDERID_LocalAppData] {
        let Some(path) = known_folder(known) else {
            continue;
        };
        for candidate in candidates(&path) {
            // The checker opens components by handle before following anything.
            if !attempted.insert(candidate.clone()) {
                continue;
            }
            match check(&candidate) {
                Ok(package) => return Ok(package),
                Err("cli_missing_files" | "cli_invalid") => {}
                Err(other) => last = other,
            }
        }
    }
    Err(last)
}

pub(crate) fn recheck(package: &VerifiedPackage) -> Result<()> {
    supported_environment()?;
    check_layout(&package.root, &expected_layout())
}

pub(crate) fn foreground(
    package: &VerifiedPackage,
    project: &Path,
    model: Option<&str>,
) -> Result<Child> {
    recheck(package)?;
    // No process starts from or searches the workspace for its executable.
    let mut buf = [0u16; 32768];
    let count = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if count == 0 || count >= buf.len() {
        return Err("cli_launch_failed");
    }
    let system = PathBuf::from(OsString::from_wide(&buf[..count]));
    let mut command = Command::new(&package.executable);
    command
        .creation_flags(CREATE_NEW_CONSOLE)
        .current_dir(system)
        .env_clear()
        .envs(
            crate::codex_job_windows::trusted_environment(&package.executable)
                .map_err(|_| "cli_launch_failed")?,
        )
        .args([
            "--disable",
            "hooks",
            "--disable",
            "plugins",
            "--sandbox",
            "read-only",
            "--ask-for-approval",
            "never",
            "--cd",
        ])
        .arg(project);
    if let Some(model) = model {
        // The caller has already resolved this literal from the verified
        // catalog and bound it to the user's exact one-use confirmation.
        command.arg("-m").arg(model);
    }
    command.spawn().map_err(|_| "cli_launch_failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_paths_held_by_package_and_by_npm() {
        let paths = candidates(Path::new(r"C:\Users\Fixture\AppData\Roaming"));
        for path in &paths {
            let file = path.join(EXE);
            assert!(
                file.ends_with(
                    Path::new("vendor")
                        .join(TARGET)
                        .join("bin")
                        .join("codex.exe")
                )
            );
        }
        assert!(paths[0].to_string_lossy().contains(r"codex\node_modules"));
        assert_eq!(FILES.len(), 45);
        assert!(
            FILES
                .iter()
                .any(|(name, _, _)| *name == "codex-path/rg.exe")
        );
        assert!(
            !FILES
                .iter()
                .any(|(name, _, _)| name.contains("sandbox-service"))
        );
    }
}
