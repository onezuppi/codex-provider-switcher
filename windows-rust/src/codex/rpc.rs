use super::{Desktop, NO_WINDOW, home};
use crate::language::tr;
use crate::{Result, fail};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(super) const MODEL_OVERRIDE_KEYS: [&str; 3] = [
    "model_context_window",
    "model_auto_compact_token_limit",
    "model_reasoning_effort",
];
const SWITCH_KEYS: [&str; 6] = [
    "model_provider",
    "model",
    "model_catalog_json",
    MODEL_OVERRIDE_KEYS[0],
    MODEL_OVERRIDE_KEYS[1],
    MODEL_OVERRIDE_KEYS[2],
];

impl Desktop {
    pub(super) fn connect<T>(
        &self,
        overrides: &[String],
        action: impl FnOnce(&mut Rpc) -> Result<T>,
    ) -> Result<T> {
        let mut command = Command::new(&self.cli);
        for option in overrides {
            command.args(["-c", option]);
        }
        let mut server = command
            .arg("app-server")
            .env("CODEX_HOME", home())
            .creation_flags(NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (tx, rx) = mpsc::channel();
        let mut rpc = Rpc {
            input: server.stdin.take().unwrap(),
            rx,
            id: 0,
        };
        let output = server.stdout.take().unwrap();
        thread::spawn(move || {
            for line in BufReader::new(output)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Ok(value) = serde_json::from_str(&line)
                    && tx.send(value).is_err()
                {
                    break;
                }
            }
        });
        let result = (|| {
            rpc.call("initialize", json!({
                "clientInfo": {"name": "local_provider_switch", "version": "1.0", "title": "Codex Provider Switch"},
                "capabilities": {"experimentalApi": true}
            }))?;
            rpc.send(json!({"method":"initialized"}))?;
            action(&mut rpc)
        })();
        drop(rpc);
        let deadline = Instant::now() + Duration::from_secs(3);
        while matches!(server.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                let _ = server.kill();
                let _ = server.wait();
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        result
    }
}

pub(super) struct Rpc {
    input: std::process::ChildStdin,
    rx: mpsc::Receiver<Value>,
    id: u32,
}
impl Rpc {
    fn send(&mut self, value: Value) -> Result<()> {
        writeln!(self.input, "{value}")?;
        self.input.flush()?;
        Ok(())
    }
    pub(super) fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        self.send(json!({"id":self.id, "method":method, "params":params}))?;
        let timeout = match method {
            "account/read" | "account/rateLimits/read" => 30,
            _ => 12,
        };
        let deadline = Instant::now() + Duration::from_secs(timeout);
        loop {
            let response = self
                .rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| tr!("no.codex.response.to.method", method))?;
            if response["id"] != self.id {
                continue;
            }
            if let Some(error) = response.get("error") {
                return fail(tr!("codex.rejected.method.code", error["code"], method));
            }
            return response
                .get("result")
                .cloned()
                .ok_or_else(|| tr!("no.result.for.method", method).into());
        }
    }
    pub(super) fn config(&mut self) -> Result<Config> {
        let current = self.call("config/read", json!({"includeLayers":true}))?;
        let user = current["layers"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["name"]["type"] == "user"))
            .ok_or(tr!("codex.did.not.return.the.user.configuration"))?;
        Ok(Config {
            effective: current["config"].clone(),
            user: user["config"].clone(),
            path: user["name"]["file"]
                .as_str()
                .ok_or(tr!("codex.config.path_missing"))?
                .to_owned(),
            version: user["version"]
                .as_str()
                .ok_or(tr!("codex.config.version_missing"))?
                .to_owned(),
        })
    }
    pub(super) fn write(
        &mut self,
        config: &Config,
        values: &Value,
        set_endpoint: bool,
    ) -> Result<Value> {
        let mut edits: Vec<_> = SWITCH_KEYS
            .into_iter()
            .map(|key| json!({"keyPath": key, "value":values[key], "mergeStrategy":"replace"}))
            .collect();
        if set_endpoint {
            for key in ["base_url", "env_key"].into_iter().filter(|key| {
                config.user["model_providers"]["litellm"][*key]
                    != values["model_providers"]["litellm"][*key]
            }) {
                edits.push(json!({"keyPath":format!("model_providers.litellm.{key}"),
                    "value":values["model_providers"]["litellm"][key], "mergeStrategy":"replace"}));
            }
        }
        self.call(
            "config/batchWrite",
            json!({"filePath":config.path, "expectedVersion":config.version,
            "reloadUserConfig":false, "edits":edits}),
        )
    }
}
pub(super) struct Config {
    pub(super) effective: Value,
    pub(super) user: Value,
    path: String,
    version: String,
}
impl Config {
    pub(super) fn provider(&self) -> &str {
        self.effective["model_provider"]
            .as_str()
            .unwrap_or("openai")
    }

    pub(super) fn matches_user_values(&self, values: &Value, with_endpoint: bool) -> bool {
        SWITCH_KEYS
            .into_iter()
            .all(|key| self.user[key] == values[key])
            && (!with_endpoint
                || ["base_url", "env_key"].into_iter().all(|key| {
                    self.user["model_providers"]["litellm"][key]
                        == values["model_providers"]["litellm"][key]
                }))
    }
}
