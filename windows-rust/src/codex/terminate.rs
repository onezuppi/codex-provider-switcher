use super::desktop::Running;
use crate::{Result, fail, language::tr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
    System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    },
    UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
};

pub(super) fn started_at(process: HANDLE) -> Result<u64> {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    if unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return fail(tr!("could.not.read.the.codex.process.start"));
    }
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    Ok((ticks / 10_000).saturating_sub(11_644_473_600_000))
}

pub(super) fn terminate(app: &Running) -> Result<bool> {
    let handle = unsafe {
        OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            app.pid,
        )
    };
    if handle.is_null() {
        return fail(tr!("could.not.open.the.codex.process.for"));
    }
    let result = (|| {
        if started_at(handle)? != app.started {
            return fail(tr!("could.not.terminate.the.confirmed.codex.process"));
        }
        if !app.window.is_null() {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(app.window, &mut pid);
                if pid == app.pid
                    && PostMessageW(app.window, WM_CLOSE, 0, 0) != 0
                    && WaitForSingleObject(handle, 3000) == WAIT_OBJECT_0
                {
                    return Ok(true);
                }
            }
        }
        unsafe {
            if TerminateProcess(handle, 0) == 0 {
                let error = std::io::Error::last_os_error();
                if WaitForSingleObject(handle, 0) == WAIT_OBJECT_0 {
                    return Ok(true);
                }
                return fail(format!(
                    "{} ({error})",
                    tr!("could.not.terminate.the.confirmed.codex.process")
                ));
            }
            match WaitForSingleObject(handle, 15_000) {
                WAIT_OBJECT_0 => Ok(true),
                WAIT_FAILED => Err(std::io::Error::last_os_error().into()),
                _ => Ok(false),
            }
        }
    })();
    unsafe { CloseHandle(handle) };
    result
}

#[cfg(test)]
mod tests {
    use super::{started_at, terminate};
    use crate::codex::desktop::Running;
    use std::{
        os::windows::io::AsRawHandle,
        process::{Command, Stdio},
    };

    #[test]
    fn only_the_confirmed_process_identity_can_be_terminated() {
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = started_at(child.as_raw_handle()).unwrap();
        let wrong = Running {
            pid: child.id(),
            started: started + 1,
            window: std::ptr::null_mut(),
        };
        let correct = Running {
            pid: child.id(),
            started,
            window: std::ptr::null_mut(),
        };
        let rejected = terminate(&wrong).is_err() && child.try_wait().unwrap().is_none();
        let closed = matches!(terminate(&correct), Ok(true));
        if !closed {
            let _ = child.kill();
        }
        child.wait().unwrap();
        assert!(rejected && closed);
    }
}
