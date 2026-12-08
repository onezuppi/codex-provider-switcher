use super::{discovery::verified_image, terminate::started_at};
use crate::language::tr;
use crate::{Result, fail};
use std::{path::Path, process::Command, ptr, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE,
        },
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
    },
};

pub(super) struct Desktop {
    pub(super) executable: String,
    pub(super) cli: String,
    pub(super) app_id: String,
}

impl Desktop {
    pub(super) fn activate(&self) -> Result<()> {
        Command::new("explorer.exe")
            .arg(format!(r"shell:AppsFolder\{}", self.app_id))
            .spawn()?;
        Ok(())
    }

    pub(super) fn running(&self) -> Result<Option<Running>> {
        self.running_since(0)
    }

    pub(super) fn running_since(&self, since: u64) -> Result<Option<Running>> {
        let executable = Path::new(&self.executable)
            .file_name()
            .unwrap()
            .to_string_lossy();
        let mut self_session = 0;
        let mut matches = Vec::new();
        unsafe {
            if ProcessIdToSessionId(GetCurrentProcessId(), &mut self_session) == 0 {
                return fail(tr!("could.not.identify.the.windows.session"));
            }
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error().into());
            }
            let _snapshot = Handle(snapshot);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            loop {
                let size = entry
                    .szExeFile
                    .iter()
                    .position(|v| *v == 0)
                    .unwrap_or(entry.szExeFile.len());
                let mut session = 0;
                if String::from_utf16_lossy(&entry.szExeFile[..size])
                    .eq_ignore_ascii_case(&executable)
                    && ProcessIdToSessionId(entry.th32ProcessID, &mut session) != 0
                    && session == self_session
                {
                    let process = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                        0,
                        entry.th32ProcessID,
                    );
                    if process.is_null() {
                        if GetLastError() == ERROR_INVALID_PARAMETER {
                            if Process32NextW(snapshot, &mut entry) == 0 {
                                break;
                            }
                            continue;
                        }
                        return fail(tr!("could.not.verify.the.codex.process.switch"));
                    }
                    let _process = Handle(process);
                    if verified_image(process, &self.app_id, &self.executable)? {
                        matches.push((
                            entry.th32ProcessID,
                            entry.th32ParentProcessID,
                            started_at(process)?,
                        ));
                    }
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        let mut roots = matches.iter().filter(|(_, parent, start)| {
            *start >= since
                && !matches
                    .iter()
                    .any(|(id, _, time)| id == parent && time <= start)
        });
        let Some(&(pid, _, started)) = roots.next() else {
            return Ok(None);
        };
        if roots.next().is_some() {
            return fail(tr!("multiple.codex.instances.are.running"));
        }
        let mut found = Windows {
            pid,
            hwnd: ptr::null_mut(),
        };
        unsafe {
            EnumWindows(Some(find_window), (&mut found as *mut Windows) as isize);
        }
        Ok(Some(Running {
            pid,
            started,
            window: found.hwnd,
        }))
    }

    pub(super) fn reopen(&self, since: u64) -> Result<()> {
        let mut last_error = None;
        for _ in 0..2 {
            self.activate()?;
            for _ in 0..20 {
                thread::sleep(Duration::from_millis(500));
                match self.running() {
                    Ok(Some(app)) if app.ready_since(since)? => return Ok(()),
                    Ok(_) => last_error = None,
                    Err(error) => last_error = Some(error),
                }
            }
        }
        Err(last_error.unwrap_or_else(|| tr!("could.not.reopen.the.codex.window").into()))
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
pub(super) struct Running {
    pub(super) pid: u32,
    pub(super) started: u64,
    pub(super) window: HWND,
}
struct Windows {
    pid: u32,
    hwnd: HWND,
}
unsafe extern "system" fn find_window(hwnd: HWND, param: isize) -> i32 {
    unsafe {
        let found = &mut *(param as *mut Windows);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != found.pid || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        if IsWindowVisible(hwnd) != 0 {
            found.hwnd = hwnd;
            return 0;
        }
    }
    1
}
