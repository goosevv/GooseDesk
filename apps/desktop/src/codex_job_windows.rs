//! Windows subprocess transport. No shell: CreateProcessW receives a separately
//! verified executable and fixed argv, and assigns it to the job before execution.
use crate::codex_job::{ChildControl, ChildIo, Prepared, arguments};
use std::{
    ffi::{OsStr, OsString, c_void},
    fs::{File, OpenOptions},
    io::{self, Error, ErrorKind},
    mem::{size_of, zeroed},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_FAILED, WAIT_OBJECT_0},
    Security::SECURITY_ATTRIBUTES,
    System::{
        JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject,
        },
        Pipes::CreatePipe,
        SystemInformation::GetSystemDirectoryW,
        Threading::{
            CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
            DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
            InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            PROC_THREAD_ATTRIBUTE_JOB_LIST, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
            STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};

pub(crate) struct WindowsJob {
    _job: OwnedHandle, // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE on every exit path.
    process: OwnedHandle,
}
impl ChildControl for WindowsJob {
    fn poll_success(&mut self) -> io::Result<Option<bool>> {
        match unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => {
                let mut code = 0;
                checked(unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) })?;
                Ok(Some(code == 0))
            }
            WAIT_FAILED => Err(Error::last_os_error()),
            _ => Ok(None),
        }
    }
    fn terminate_tree(&mut self) {
        let _ = unsafe { TerminateJobObject(self._job.as_raw_handle(), 1) };
    }
}

fn checked(value: i32) -> io::Result<()> {
    if value != 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}
fn handle(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() {
        return Err(Error::last_os_error());
    }
    // Callers pass only a fresh handle returned by successful Win32 APIs.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let (mut read, mut write) = (null_mut(), null_mut());
    checked(unsafe { CreatePipe(&mut read, &mut write, &attrs, 0) })?;
    Ok((handle(read)?, handle(write)?))
}
fn inheritable(handle: &OwnedHandle, on: bool) -> io::Result<()> {
    checked(unsafe {
        SetHandleInformation(
            handle.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            if on { HANDLE_FLAG_INHERIT } else { 0 },
        )
    })
}
struct Attributes(Vec<usize>);
impl Attributes {
    fn new() -> io::Result<Self> {
        let mut bytes = 0;
        // First call obtains storage size. Use pointer-aligned scratch storage.
        let _ = unsafe { InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut bytes) };
        if bytes == 0 || bytes > 65536 {
            return Err(Error::last_os_error());
        }
        let mut alloc = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        checked(unsafe {
            InitializeProcThreadAttributeList(alloc.as_mut_ptr().cast(), 2, 0, &mut bytes)
        })?;
        Ok(Self(alloc))
    }
    fn ptr(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }
    fn set(&mut self, kind: u32, list: &mut [HANDLE]) -> io::Result<()> {
        checked(unsafe {
            UpdateProcThreadAttribute(
                self.ptr(),
                0,
                kind as usize,
                list.as_mut_ptr().cast(),
                std::mem::size_of_val(list),
                null_mut(),
                null_mut(),
            )
        })
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe {
            DeleteProcThreadAttributeList(self.ptr());
        }
    }
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}
fn arg(value: &OsStr, line: &mut Vec<u16>) -> io::Result<()> {
    // CreateProcessW requires a UTF-16 argv buffer, NOT a cmd.exe command.
    // Encode MS CRT escapes so trailing slashes and any embedded quote remain literal.
    const Q: u16 = b'"' as u16;
    const B: u16 = b'\\' as u16;
    line.push(Q);
    let mut count = 0;
    for unit in value.encode_wide() {
        if unit == 0 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "NUL in path or argument",
            ));
        }
        if unit == B {
            count += 1;
            continue;
        }
        line.extend(std::iter::repeat_n(
            B,
            if unit == Q { count * 2 + 1 } else { count },
        ));
        count = 0;
        line.push(unit);
    }
    line.extend(std::iter::repeat_n(B, count * 2));
    line.push(Q);
    Ok(())
}

fn system_directory() -> io::Result<PathBuf> {
    let mut wide = vec![0u16; 32768];
    let count = unsafe { GetSystemDirectoryW(wide.as_mut_ptr(), wide.len() as u32) } as usize;
    if count == 0 || count >= wide.len() {
        return Err(Error::last_os_error());
    }
    Ok(PathBuf::from(OsString::from_wide(&wide[..count])))
}

pub(crate) fn trusted_environment(
    executable: &Path,
) -> io::Result<std::collections::BTreeMap<&'static str, OsString>> {
    use std::collections::BTreeMap;
    let system32 = system_directory()?;
    let system = system32
        .parent()
        .ok_or_else(|| Error::new(ErrorKind::NotFound, "Windows directory unavailable"))?
        .as_os_str()
        .to_os_string();
    let mut vars = BTreeMap::<&str, OsString>::new();
    // Inherit only known OS directories for the installed account's authentication.
    // No API keys, bearer tokens, arbitrary PATH or CODEX_HOME from GooseDesk.
    for key in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(key).filter(|v| Path::new(v).is_absolute()) {
            vars.insert(key, value);
        }
    }
    let parent = executable
        .parent()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "Codex requires an absolute path"))?;
    let paths = std::env::join_paths([system32.as_path(), parent]).map_err(Error::other)?;
    vars.insert("PATH", paths);
    vars.insert("SYSTEMROOT", system.clone());
    vars.insert("WINDIR", system);
    Ok(vars)
}

fn environment(executable: &Path) -> io::Result<Vec<u16>> {
    let mut block = Vec::new();
    for (key, value) in trusted_environment(executable)? {
        block.extend(key.encode_utf16());
        block.push(b'=' as u16);
        block.extend(wide(&value));
    }
    block.push(0);
    Ok(block)
}

pub(crate) fn spawn(executable: &Path, request: &Prepared) -> io::Result<ChildIo<WindowsJob>> {
    spawn_fixed(executable, &request.folder.path, arguments(request))
}

/// Launch only the official read-only metadata channel; no workspace cwd, no
/// socket listener, no task/approval arguments and no project-provided shell.
pub(crate) fn spawn_probe(executable: &Path) -> io::Result<ChildIo<WindowsJob>> {
    let args = [
        "--disable",
        "hooks",
        "--disable",
        "plugins",
        "app-server",
        "--listen",
        "stdio://",
    ];
    spawn_fixed(
        executable,
        &system_directory()?,
        args.into_iter().map(OsString::from),
    )
}

fn spawn_fixed(
    executable: &Path,
    folder: &Path,
    args: impl IntoIterator<Item = OsString>,
) -> io::Result<ChildIo<WindowsJob>> {
    if !executable.is_absolute()
        || !executable
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Codex executable not approved",
        ));
    }
    let mut argv = Vec::new();
    arg(executable.as_os_str(), &mut argv)?;
    for value in args {
        argv.push(b' ' as u16);
        arg(&value, &mut argv)?;
    }
    argv.push(0);
    if argv.len() > 32_767 {
        return Err(Error::new(ErrorKind::InvalidInput, "Arguments too long"));
    }
    let exe = wide(executable.as_os_str());
    let cwd = wide(folder.as_os_str());
    let env = environment(executable)?;

    let job = handle(unsafe { CreateJobObjectW(null(), null()) })?;
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    limits.BasicLimitInformation.ActiveProcessLimit = 24;
    checked(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    })?;

    let (in_reader, in_writer) = pipe()?;
    let (out_reader, out_writer) = pipe()?;
    inheritable(&in_writer, false)?;
    inheritable(&out_reader, false)?;
    let null: OwnedHandle = OpenOptions::new().write(true).open(r"\\.\NUL")?.into();
    inheritable(&null, true)?;

    // UpdateProcThreadAttribute borrows these arrays until DeleteProcThreadAttributeList.
    // Declaration order below keeps both referenced arrays alive for the entire call.
    let mut inherited = [
        in_reader.as_raw_handle(),
        out_writer.as_raw_handle(),
        null.as_raw_handle(),
    ];
    let mut jobs = [job.as_raw_handle()];
    let mut attrs = Attributes::new()?;
    attrs.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &mut inherited)?;
    attrs.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &mut jobs)?;
    let mut start: STARTUPINFOEXW = unsafe { zeroed() };
    start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    start.StartupInfo.hStdInput = inherited[0];
    start.StartupInfo.hStdOutput = inherited[1];
    start.StartupInfo.hStdError = inherited[2];
    start.lpAttributeList = attrs.ptr();
    let mut info: PROCESS_INFORMATION = unsafe { zeroed() };
    checked(unsafe {
        CreateProcessW(
            exe.as_ptr(),
            argv.as_mut_ptr(),
            null_mut(),
            null_mut(),
            1,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            env.as_ptr().cast(),
            cwd.as_ptr(),
            &start.StartupInfo,
            &mut info,
        )
    })?;
    let process = handle(info.hProcess)?;
    drop(handle(info.hThread)?);
    Ok(ChildIo {
        process: WindowsJob { _job: job, process },
        stdin: Box::new(File::from(in_writer)),
        stdout: Box::new(File::from(out_reader)),
    })
}
