use super::{Desktop, powershell};
use crate::language::tr;
use crate::{Result, fail};
use serde_json::Value;
use std::path::Path;

impl Desktop {
    pub(super) fn find() -> Result<Self> {
        let output = powershell(
            r#"
            [Console]::OutputEncoding = [Text.Encoding]::UTF8
            $p = Get-AppxPackage -Name OpenAI.Codex
            if ($p) {
                $a = (Get-AppxPackageManifest -Package $p.PackageFullName).Package.Applications.Application | Where-Object Id -eq 'App'
                [pscustomobject]@{
                    executable = Join-Path $p.InstallLocation ($a.Executable -replace '/', '\')
                    cli = Join-Path $p.InstallLocation 'app\resources\codex.exe'
                    app_id = $p.PackageFamilyName + '!' + $a.Id
                } | ConvertTo-Json -Compress
            }
        "#,
        )?;
        if output.trim().is_empty() {
            return fail(tr!("chatgpt.codex.from.microsoft.store.was.not"));
        }
        let value: Value = serde_json::from_str(&output)?;
        let field = |key: &str| {
            value[key]
                .as_str()
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
                .ok_or(tr!("codex.package.information.is.incomplete"))
        };
        let app = Self {
            executable: field("executable")?,
            cli: field("cli")?,
            app_id: field("app_id")?,
        };
        if !Path::new(&app.executable).is_file() || !Path::new(&app.cli).is_file() {
            return fail(tr!("chatgpt.or.app.server.is.missing.from"));
        }
        Ok(app)
    }
}

pub(super) fn verified_image(
    process: windows_sys::Win32::Foundation::HANDLE,
    app_id: &str,
    executable: &str,
) -> Result<bool> {
    use windows_sys::Win32::{
        Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS, WAIT_OBJECT_0},
        Storage::Packaging::Appx::{GetPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH},
        System::Threading::{QueryFullProcessImageNameW, WaitForSingleObject},
    };
    let (family_name, _) = app_id
        .split_once('!')
        .ok_or(tr!("codex.package.information.is.incomplete"))?;
    let mut family = [0; PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1];
    let mut size = family.len() as u32;
    let status = unsafe { GetPackageFamilyName(process, &mut size, family.as_mut_ptr()) };
    match status {
        APPMODEL_ERROR_NO_PACKAGE => return Ok(false),
        ERROR_SUCCESS => {
            if !String::from_utf16_lossy(&family[..size as usize - 1])
                .eq_ignore_ascii_case(family_name)
            {
                return Ok(false);
            }
        }
        _ => {
            if unsafe { WaitForSingleObject(process, 150) } == WAIT_OBJECT_0 {
                return Ok(false);
            }
            return fail(tr!("could.not.verify.the.codex.process.switch"));
        }
    }
    let mut path = [0; 32768];
    let mut size = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size) } != 0 {
        return Ok(
            String::from_utf16_lossy(&path[..size as usize]).eq_ignore_ascii_case(executable)
        );
    }
    let error = std::io::Error::last_os_error();
    // A renderer may be shutting down but not yet have a signaled process handle.
    if unsafe { WaitForSingleObject(process, 150) } == WAIT_OBJECT_0 {
        return Ok(false);
    }
    fail(format!(
        "{} ({error})",
        tr!("could.not.verify.the.codex.executable.path")
    ))
}

#[cfg(test)]
#[test]
fn unpackaged_process_is_rejected_before_matching_its_executable() {
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let executable = std::env::current_exe().unwrap();
    assert!(
        !verified_image(
            unsafe { GetCurrentProcess() },
            "Example.App_publisher!App",
            executable.to_str().unwrap(),
        )
        .unwrap()
    );
}
