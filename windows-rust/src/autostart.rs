use crate::language::tr;
use std::{env, io, os::windows::ffi::OsStrExt, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE},
    System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = "CodexProviderSwitcher";

pub fn registered() -> io::Result<bool> {
    let mut data = [0u16; 261];
    let mut bytes = size_of_val(&data) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide(ENTRY).as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_SUCCESS => {
            Ok(data[..bytes as usize / size_of::<u16>()] == command(&env::current_exe()?)?)
        }
        ERROR_FILE_NOT_FOUND | ERROR_MORE_DATA | ERROR_UNSUPPORTED_TYPE => Ok(false),
        status => Err(io::Error::from_raw_os_error(status as i32)),
    }
}

pub fn set_registered(enabled: bool) -> io::Result<()> {
    let key = wide(RUN);
    let entry = wide(ENTRY);
    let status = if enabled {
        let data = command(&env::current_exe()?)?;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                entry.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                size_of_val(data.as_slice()) as u32,
            )
        }
    } else {
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), entry.as_ptr()) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        status
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

fn command(exe: &Path) -> io::Result<Vec<u16>> {
    let quote = u16::from(b'"');
    let data: Vec<_> = [quote]
        .into_iter()
        .chain(exe.as_os_str().encode_wide())
        .chain([quote, 0])
        .collect();
    if data.len() > 261 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            tr!("the.path.is.too.long.for.startup"),
        ));
    }
    Ok(data)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::{command, wide};
    use std::path::Path;

    #[test]
    fn startup_command_preserves_spaces_and_unicode() {
        let path = r"C:\Example Folder\Codex Switcher.exe";
        assert_eq!(
            command(Path::new(path)).unwrap(),
            wide(&format!("\"{path}\""))
        );
        assert!(command(Path::new(&"a".repeat(259))).is_err());
    }
}
