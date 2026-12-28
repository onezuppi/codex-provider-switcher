use crate::language::tr;
mod account;
mod activity;
pub use account::{AccountLimits, account_limits};
mod catalog;
mod close;
mod commit;
mod desktop;
mod discovery;
mod rpc;
mod switch;
mod terminate;

use crate::{Result, fail};
use std::{
    env, fs, os::windows::process::CommandExt, path::PathBuf, process::Command, time::SystemTime,
};

pub use catalog::check_catalog;
use desktop::Desktop;
use rpc::Rpc;
pub use switch::change;

const NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfigStamp {
    modified: Option<SystemTime>,
    len: u64,
}

pub fn config_stamp() -> Option<ConfigStamp> {
    let metadata = fs::metadata(home().join("config.toml")).ok()?;
    Some(ConfigStamp {
        modified: metadata.modified().ok(),
        len: metadata.len(),
    })
}

pub fn home() -> PathBuf {
    env::var_os("CODEX_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()).join(".codex")
        })
}

pub fn provider() -> Result<String> {
    let source = match fs::read_to_string(home().join("config.toml")) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok("openai".into()),
        Err(error) => return Err(error.into()),
    };
    let config: toml::Table = source
        .trim_start_matches('\u{feff}')
        .parse()
        .map_err(|_| tr!("could.not.read.config.toml"))?;
    match config.get("model_provider") {
        None => Ok("openai".into()),
        Some(value) if matches!(value.as_str(), Some("openai" | "litellm")) => {
            Ok(value.as_str().unwrap().into())
        }
        _ => fail(tr!("the.current.codex.provider.is.not.supported")),
    }
}

pub fn powershell(script: &str) -> Result<String> {
    let output = Command::new("powershell.exe")
        .creation_flags(NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()?;
    if !output.status.success() {
        return fail(tr!("could.not.read.windows.information"));
    }
    Ok(String::from_utf8(output.stdout)?)
}

pub fn inspect() -> Result<()> {
    let desktop = Desktop::find()?;
    let configured = desktop.connect(&[], Rpc::config)?;
    if configured.provider() != provider()? {
        return fail(tr!("the.config.file.and.app.server.report"));
    }
    if activity::active_chats(0).is_none() {
        return fail(tr!("the.active.chat.table.is.unavailable"));
    }
    Ok(())
}
