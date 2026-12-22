use std::process::Command as StdCommand;
use tokio::process::Command as TokioCommand;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Removes any colon-separated entry equal to or located inside `appdir`.
/// Returns `None` if no entries remain after filtering.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn strip_appdir_entries(path_list: &str, appdir: &str) -> Option<String> {
    let prefix = appdir.trim_end_matches('/');
    if prefix.is_empty() {
        let trimmed = path_list.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    let kept: Vec<&str> = path_list
        .split(':')
        .filter(|entry| {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                return false;
            }
            let normalized = trimmed.trim_end_matches('/');
            normalized != prefix && !normalized.starts_with(&format!("{prefix}/"))
        })
        .collect();

    if kept.is_empty() {
        None
    } else {
        Some(kept.join(":"))
    }
}

/// Computes environment variable overrides needed when spawning host tools from a Linux AppImage
/// so they never inherit bundled AppImage libraries (e.g., older `libcurl`/`nghttp2`) that crash
/// host binaries like `/usr/bin/ffmpeg`, `dbus-send`, or `xdg-open`.
#[cfg(target_os = "linux")]
fn appimage_env_sanitizations() -> Vec<(&'static str, Option<String>)> {
    let Ok(appdir) = std::env::var("APPDIR") else {
        return Vec::new();
    };
    let prefix = appdir.trim_end_matches('/').to_string();
    if prefix.is_empty() {
        return Vec::new();
    }

    let mut updates = Vec::new();
    for key in ["LD_LIBRARY_PATH", "LD_PRELOAD"] {
        if let Ok(val) = std::env::var(key) {
            updates.push((key, strip_appdir_entries(&val, &prefix)));
        }
    }
    for key in [
        "GIO_MODULE_DIR",
        "GTK_PATH",
        "GSETTINGS_SCHEMA_DIR",
        "PYTHONHOME",
        "PYTHONPATH",
        "QT_PLUGIN_PATH",
    ] {
        if let Ok(val) = std::env::var(key) {
            let normalized = val.trim_end_matches('/');
            if normalized == prefix || normalized.starts_with(&format!("{prefix}/")) {
                updates.push((key, None));
            }
        }
    }
    updates
}

/// Removes poisoned AppImage environment variables from a synchronous command.
pub fn sanitize_appimage_env_std(cmd: &mut StdCommand) {
    #[cfg(target_os = "linux")]
    {
        for (key, value) in appimage_env_sanitizations() {
            match value {
                Some(v) => {
                    cmd.env(key, v);
                }
                None => {
                    cmd.env_remove(key);
                }
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cmd;
    }
}

/// Removes poisoned AppImage environment variables from an async Tokio command.
#[cfg(target_os = "linux")]
fn sanitize_appimage_env_tokio(cmd: &mut TokioCommand) {
    for (key, value) in appimage_env_sanitizations() {
        match value {
            Some(v) => {
                cmd.env(key, v);
            }
            None => {
                cmd.env_remove(key);
            }
        }
    }
}

/// Configures a synchronous subprocess with UTF-8 Python I/O, AppImage env sanitization,
/// hidden console on Windows, and its own process group on Unix so descendant processes
/// can be terminated cleanly.
pub fn configure_std_command(cmd: &mut StdCommand) {
    cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    sanitize_appimage_env_std(cmd);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `setpgid(0, 0)` is async-signal-safe and places the spawned child into
        // its own process group so cancelling kills yt-dlp and any ffmpeg children together.
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }
}

/// Configures an async Tokio subprocess with UTF-8 Python I/O, AppImage env sanitization,
/// hidden console on Windows, and its own process group on Unix so descendant processes
/// can be terminated cleanly.
pub fn configure_tokio_command(cmd: &mut TokioCommand) {
    cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    #[cfg(target_os = "linux")]
    sanitize_appimage_env_tokio(cmd);

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(unix)]
    {
        // SAFETY: `setpgid(0, 0)` is async-signal-safe and places the spawned child into
        // its own process group so cancelling kills yt-dlp and any ffmpeg children together.
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
    }
}

/// Best-effort termination of a process and its entire child process tree.
pub fn kill_process_tree(pid: u32) {
    #[cfg(unix)]
    {
        if pid == 0 || pid > i32::MAX as u32 {
            return;
        }
        let pgid = -(pid as i32);
        // SAFETY: Sending SIGKILL to the negative PID targets the child's dedicated process
        // group created via `setpgid(0, 0)` above. Fall back to the direct PID if needed.
        unsafe {
            if libc::killpg(pid as i32, libc::SIGKILL) != 0 {
                let _ = libc::kill(pgid, libc::SIGKILL);
                let _ = libc::kill(pid as i32, libc::SIGKILL);
            }
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = StdCommand::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
    }
}

/// Windows Job Object guard configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
/// Dropping this guard automatically terminates the assigned process and all descendants.
#[cfg(windows)]
pub struct JobObjectGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
// SAFETY: A Windows Job Object handle is safe to move across threads; exclusive access is
// maintained through `&self` / `Drop` only calling `CloseHandle` once.
unsafe impl Send for JobObjectGuard {}

#[cfg(windows)]
impl JobObjectGuard {
    pub fn assign_pid(pid: u32) -> Option<Self> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        // SAFETY: Standard Win32 Job Object lifecycle with checked null/zero return values.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }

            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }

            let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if proc_handle.is_null() {
                CloseHandle(job);
                return None;
            }

            let assigned = AssignProcessToJobObject(job, proc_handle);
            CloseHandle(proc_handle);
            if assigned == 0 {
                CloseHandle(job);
                return None;
            }

            Some(Self { handle: job })
        }
    }
}

#[cfg(windows)]
impl Drop for JobObjectGuard {
    fn drop(&mut self) {
        // SAFETY: `self.handle` was returned by `CreateJobObjectW` and is valid until closed once.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(not(windows))]
pub struct JobObjectGuard;

#[cfg(not(windows))]
impl JobObjectGuard {
    pub fn assign_pid(_pid: u32) -> Option<Self> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::strip_appdir_entries;

    #[test]
    fn strip_appdir_removes_mount_paths_and_preserves_host_libs() {
        let appdir = "/tmp/.mount_snapstDJiHjD";
        let input = "/tmp/.mount_snapstDJiHjD/usr/lib/:/tmp/.mount_snapstDJiHjD/lib/x86_64-linux-gnu/:/home/user/.local/lib:/tmp/.mount_snapstDJiHjD";
        let result = strip_appdir_entries(input, appdir);
        assert_eq!(result.as_deref(), Some("/home/user/.local/lib"));
    }

    #[test]
    fn strip_appdir_returns_none_when_only_appdir_entries_present() {
        let appdir = "/tmp/.mount_snapstDJiHjD/";
        let input = "/tmp/.mount_snapstDJiHjD/usr/lib/:/tmp/.mount_snapstDJiHjD/lib/";
        assert_eq!(strip_appdir_entries(input, appdir), None);
    }

    #[test]
    fn strip_appdir_does_not_drop_sibling_prefix_dirs() {
        let appdir = "/tmp/.mount_snapst";
        let input = "/tmp/.mount_snapst/usr/lib:/tmp/.mount_snapst_other/lib";
        assert_eq!(
            strip_appdir_entries(input, appdir).as_deref(),
            Some("/tmp/.mount_snapst_other/lib")
        );
    }
}
