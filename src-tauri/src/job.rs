use crate::error::AppError;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(windows)]
use std::os::windows::io::FromRawHandle;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
#[cfg(windows)]
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
#[cfg(windows)]
use windows_sys::Win32::System::Pipes::CreatePipe;
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, ResumeThread, TerminateProcess, WaitForSingleObject,
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, INFINITE,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

/// Owns a Windows Job Object configured with KILL_ON_JOB_CLOSE.
pub struct JobHandle {
    raw: AtomicUsize,
}

impl JobHandle {
    #[cfg(windows)]
    pub fn new() -> Result<Self, AppError> {
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            let err = unsafe { GetLastError() };
            return Err(AppError::process(format!(
                "CreateJobObjectW failed (win32 error {err})"
            )));
        }

        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            unsafe { CloseHandle(handle) };
            return Err(AppError::process(format!(
                "SetInformationJobObject failed (win32 error {err})"
            )));
        }

        Ok(Self {
            raw: AtomicUsize::new(handle as usize),
        })
    }

    #[cfg(not(windows))]
    pub fn new() -> Result<Self, AppError> {
        Err(AppError::process("Windows Job Objects are only supported on Windows"))
    }

    #[cfg(windows)]
    fn as_handle(&self) -> Option<HANDLE> {
        let val = self.raw.load(Ordering::Acquire);
        if val == 0 {
            None
        } else {
            Some(val as HANDLE)
        }
    }

    #[cfg(windows)]
    pub fn terminate(&self) -> Result<(), AppError> {
        if let Some(handle) = self.as_handle() {
            let ok = unsafe { TerminateJobObject(handle, 1) };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                return Err(AppError::process(format!(
                    "TerminateJobObject failed (win32 error {err})"
                )));
            }
        }
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn terminate(&self) -> Result<(), AppError> {
        Ok(())
    }

    /// Process ids in the job, or an empty list when they cannot be read.
    pub fn active_pids(&self) -> Vec<u32> {
        self.try_active_pids().unwrap_or_default()
    }

    #[cfg(windows)]
    pub fn try_active_pids(&self) -> Result<Vec<u32>, AppError> {
        let Some(handle) = self.as_handle() else {
            return Ok(Vec::new());
        };
        let header_size = std::mem::size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
        let cap_pids = 128usize;
        let total_bytes = header_size + cap_pids * std::mem::size_of::<usize>();
        let word_count = (total_bytes + std::mem::size_of::<usize>() - 1) / std::mem::size_of::<usize>();
        let mut buffer = vec![0usize; word_count];

        let ok = unsafe {
            QueryInformationJobObject(
                handle,
                JobObjectBasicProcessIdList,
                buffer.as_mut_ptr() as *mut _,
                (buffer.len() * std::mem::size_of::<usize>()) as u32,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(AppError::process(format!(
                "QueryInformationJobObject failed (win32 error {err})"
            )));
        }
        let header = unsafe { &*(buffer.as_ptr() as *const JOBOBJECT_BASIC_PROCESS_ID_LIST) };
        let count = (header.NumberOfProcessIdsInList as usize).min(cap_pids);
        let list_ptr = header.ProcessIdList.as_ptr();
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let pid = unsafe { *list_ptr.add(i) };
            if pid > 0 {
                out.push(pid as u32);
            }
        }
        Ok(out)
    }

    #[cfg(not(windows))]
    pub fn try_active_pids(&self) -> Result<Vec<u32>, AppError> {
        Ok(Vec::new())
    }

    /// A second handle to the same job that may query it but not end it, so tests can exercise a
    /// real refusal from Windows.
    #[cfg(all(test, windows))]
    pub fn without_terminate_right(&self) -> Self {
        use windows_sys::Win32::Foundation::DuplicateHandle;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        const JOB_OBJECT_QUERY: u32 = 0x0004;
        let mut dup: HANDLE = std::ptr::null_mut();
        let ok = unsafe {
            let me = GetCurrentProcess();
            DuplicateHandle(me, self.as_handle().unwrap(), me, &mut dup, JOB_OBJECT_QUERY, 0, 0)
        };
        assert_ne!(ok, 0);
        Self { raw: AtomicUsize::new(dup as usize) }
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            let val = self.raw.swap(0, Ordering::AcqRel);
            if val != 0 {
                let handle = val as HANDLE;
                unsafe {
                    let _ = TerminateJobObject(handle, 1);
                    let _ = CloseHandle(handle);
                }
            }
        }
    }
}

pub struct SpawnedChild {
    pub pid: u32,
    #[cfg(windows)]
    process_handle: HANDLE,
    pub stdout: File,
    pub stderr: File,
}

#[cfg(windows)]
unsafe impl Send for SpawnedChild {}

impl SpawnedChild {
    #[cfg(windows)]
    pub fn wait(&self) -> Result<u32, AppError> {
        let wait_res = unsafe { WaitForSingleObject(self.process_handle, INFINITE) };
        if wait_res != WAIT_OBJECT_0 {
            let err = unsafe { GetLastError() };
            return Err(AppError::process(format!(
                "WaitForSingleObject failed (win32 error {err})"
            )));
        }
        let mut code: u32 = 1;
        let ok = unsafe { GetExitCodeProcess(self.process_handle, &mut code) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(AppError::process(format!(
                "GetExitCodeProcess failed (win32 error {err})"
            )));
        }
        Ok(code)
    }

    #[cfg(not(windows))]
    pub fn wait(&self) -> Result<u32, AppError> {
        Err(AppError::process("not supported on this platform"))
    }

    #[cfg(windows)]
    pub fn wait_timeout(&self, timeout: std::time::Duration) -> Result<Option<u32>, AppError> {
        let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        let wait_res = unsafe { WaitForSingleObject(self.process_handle, ms) };
        if wait_res == WAIT_TIMEOUT {
            return Ok(None);
        }
        if wait_res != WAIT_OBJECT_0 {
            let err = unsafe { GetLastError() };
            return Err(AppError::process(format!(
                "WaitForSingleObject failed (win32 error {err})"
            )));
        }
        let mut code: u32 = 1;
        let ok = unsafe { GetExitCodeProcess(self.process_handle, &mut code) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(AppError::process(format!(
                "GetExitCodeProcess failed (win32 error {err})"
            )));
        }
        Ok(Some(code))
    }

    #[cfg(not(windows))]
    pub fn wait_timeout(&self, _timeout: std::time::Duration) -> Result<Option<u32>, AppError> {
        Err(AppError::process("not supported on this platform"))
    }
}

impl Drop for SpawnedChild {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            if !self.process_handle.is_null() {
                unsafe {
                    let _ = CloseHandle(self.process_handle);
                }
                self.process_handle = std::ptr::null_mut();
            }
        }
    }
}

/// Escape one argument according to Windows CommandLineToArgvW rules.
pub fn escape_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

pub fn build_command_line(exe: &Path, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(escape_windows_arg(&exe.to_string_lossy()));
    for arg in args {
        parts.push(escape_windows_arg(arg));
    }
    parts.join(" ")
}

/// Build sorted UTF-16 double-null-terminated environment block merging current env + overrides.
pub fn build_windows_env_block(overrides: &[(&str, &str)]) -> Vec<u16> {
    let mut map: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (k, v) in std::env::vars() {
        if !k.is_empty() && !k.contains('\0') && !v.contains('\0') {
            map.insert(k.to_uppercase(), (k, v));
        }
    }
    for (k, v) in overrides {
        if !k.is_empty() && !k.contains('\0') && !v.contains('\0') {
            map.insert(k.to_uppercase(), ((*k).to_string(), (*v).to_string()));
        }
    }
    let mut block: Vec<u16> = Vec::new();
    for (_, (k, v)) in map {
        let entry = format!("{k}={v}");
        block.extend(entry.encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

/// `CreateProcessW` copies every inheritable handle in this process into the child, so two spawns at
/// the same moment would leak each other's pipe write ends. A leaked end keeps the pipe open after
/// its real owner exits, and cancelling one download then waits for an unrelated one to finish.
#[cfg(windows)]
static SPAWN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Run `cmd` with piped stdout/stderr and null stdin while holding `SPAWN_LOCK` only across
/// `spawn()`, preventing Windows handle-inheritance races with concurrent `spawn_in_job` calls.
pub(crate) fn output_with_spawn_lock(
    cmd: &mut std::process::Command,
) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = {
        #[cfg(windows)]
        let _spawn_guard = SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        cmd.spawn()?
    };
    child.wait_with_output()
}

/// Spawn a child process suspended with CREATE_NO_WINDOW, assign to Job Object, then resume.
#[cfg(windows)]
pub fn spawn_in_job(
    job: &JobHandle,
    exe: &Path,
    args: &[String],
    env_overrides: &[(&str, &str)],
    cwd: Option<&Path>,
) -> Result<SpawnedChild, AppError> {
    let Some(job_handle) = job.as_handle() else {
        return Err(AppError::process("job handle is closed"));
    };

    // Held until the parent has closed its inheritable copies below.
    let spawn_guard = SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let mut sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };

    let mut out_read: HANDLE = std::ptr::null_mut();
    let mut out_write: HANDLE = std::ptr::null_mut();
    if unsafe { CreatePipe(&mut out_read, &mut out_write, &mut sa, 0) } == 0 {
        return Err(AppError::process("CreatePipe(stdout) failed"));
    }
    let mut err_read: HANDLE = std::ptr::null_mut();
    let mut err_write: HANDLE = std::ptr::null_mut();
    if unsafe { CreatePipe(&mut err_read, &mut err_write, &mut sa, 0) } == 0 {
        unsafe {
            CloseHandle(out_read);
            CloseHandle(out_write);
        }
        return Err(AppError::process("CreatePipe(stderr) failed"));
    }

    unsafe {
        let _ = SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);
        let _ = SetHandleInformation(err_read, HANDLE_FLAG_INHERIT, 0);
    }

    let nul_w: Vec<u16> = "NUL".encode_utf16().chain(std::iter::once(0)).collect();
    let stdin_handle = unsafe {
        CreateFileW(
            nul_w.as_ptr(),
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &sa,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    let stdin_valid = if stdin_handle == INVALID_HANDLE_VALUE {
        std::ptr::null_mut()
    } else {
        stdin_handle
    };

    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = stdin_valid;
    si.hStdOutput = out_write;
    si.hStdError = err_write;

    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let exe_w: Vec<u16> = exe
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let cmd_str = build_command_line(exe, args);
    let mut cmd_w: Vec<u16> = cmd_str.encode_utf16().chain(std::iter::once(0)).collect();
    let env_block = build_windows_env_block(env_overrides);
    let cwd_w_opt: Option<Vec<u16>> = cwd.map(|p| {
        p.to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    });
    let cwd_ptr = cwd_w_opt
        .as_ref()
        .map(|v| v.as_ptr())
        .unwrap_or(std::ptr::null());

    let flags = CREATE_NO_WINDOW | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT;
    let ok = unsafe {
        CreateProcessW(
            exe_w.as_ptr(),
            cmd_w.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            flags,
            env_block.as_ptr() as *const _,
            cwd_ptr,
            &si,
            &mut pi,
        )
    };
    let err = if ok == 0 { unsafe { GetLastError() } } else { 0 };

    // Parent no longer needs child write ends or NUL stdin handle
    unsafe {
        CloseHandle(out_write);
        CloseHandle(err_write);
        if !stdin_valid.is_null() {
            CloseHandle(stdin_valid);
        }
    }
    drop(spawn_guard);

    if ok == 0 {
        unsafe {
            CloseHandle(out_read);
            CloseHandle(err_read);
        }
        return Err(AppError::process(format!(
            "CreateProcessW failed (win32 error {err})"
        )));
    }

    // Attach to Job Object while suspended so zero grandchildren can escape.
    let assign_ok = unsafe { AssignProcessToJobObject(job_handle, pi.hProcess) };
    if assign_ok == 0 {
        let err = unsafe { GetLastError() };
        unsafe {
            let _ = TerminateProcess(pi.hProcess, 1);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            CloseHandle(out_read);
            CloseHandle(err_read);
        }
        return Err(AppError::process(format!(
            "AssignProcessToJobObject failed (win32 error {err})"
        )));
    }

    let resume_res = unsafe { ResumeThread(pi.hThread) };
    unsafe {
        CloseHandle(pi.hThread);
    }
    if resume_res == u32::MAX {
        let err = unsafe { GetLastError() };
        unsafe {
            let _ = TerminateProcess(pi.hProcess, 1);
            CloseHandle(pi.hProcess);
            CloseHandle(out_read);
            CloseHandle(err_read);
        }
        return Err(AppError::process(format!(
            "ResumeThread failed (win32 error {err})"
        )));
    }

    let stdout = unsafe { File::from_raw_handle(out_read as _) };
    let stderr = unsafe { File::from_raw_handle(err_read as _) };

    Ok(SpawnedChild {
        pid: pi.dwProcessId,
        process_handle: pi.hProcess,
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_windows_args_and_unicode() {
        assert_eq!(escape_windows_arg("simple"), "simple");
        assert_eq!(escape_windows_arg("hello world"), "\"hello world\"");
        assert_eq!(escape_windows_arg("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(escape_windows_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(escape_windows_arg("تجربة"), "تجربة");
    }

    #[test]
    fn env_block_overrides_case_insensitively() {
        let block = build_windows_env_block(&[("PYTHONUTF8", "1"), ("RF_TEST_KEY", "ok")]);
        assert!(block.ends_with(&[0, 0]));
        let text = String::from_utf16_lossy(&block);
        assert!(text.contains("PYTHONUTF8=1"));
        assert!(text.contains("RF_TEST_KEY=ok"));
    }
}
