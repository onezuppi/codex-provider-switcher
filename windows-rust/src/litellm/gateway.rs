use crate::{Result, fail, language::tr};
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde_json::Value;
use std::{env, time::Duration};

pub const KEY_ENV: &str = "LITELLM_API_KEY";
pub const URL_ENV: &str = "LITELLM_BASE_URL";

pub fn missing_settings_heading() -> &'static str {
    tr!("missing.environment.variables")
}

fn nonempty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}

fn setting(name: &str, windows_only: bool) -> Option<String> {
    crate::codex::powershell(&format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
             $v=[Environment]::GetEnvironmentVariable('{name}','User'); \
             if([string]::IsNullOrWhiteSpace($v)){{ $v=[Environment]::GetEnvironmentVariable('{name}','Machine') }}; $v"
    )).ok().and_then(nonempty).or_else(|| {
        if windows_only { None } else { env::var(name).ok().and_then(nonempty) }
    })
}

pub(super) fn reasoning_models() -> String {
    setting("LITELLM_REASONING_MODELS", false).unwrap_or_default()
}

pub struct Gateway {
    root: Url,
    key: String,
    client: Client,
}

impl Gateway {
    pub fn from_env() -> Result<Self> {
        Self::from_settings(setting(URL_ENV, false), setting(KEY_ENV, false))
    }

    pub fn for_codex() -> Result<Self> {
        Self::from_settings(setting(URL_ENV, false), setting(KEY_ENV, true))
    }

    fn from_settings(url: Option<String>, key: Option<String>) -> Result<Self> {
        let missing = [(URL_ENV, url.is_none()), (KEY_ENV, key.is_none())];
        let (Some(url), Some(key)) = (url, key) else {
            let mut message = missing_settings_heading().to_owned();
            for (name, missing) in missing {
                if missing {
                    message.push('\n');
                    message.push_str(name);
                }
            }
            return fail(message);
        };
        let root = gateway_root(&url)?;
        let client = Client::builder()
            .timeout(Duration::from_secs(12))
            .redirect(Policy::none())
            .build()?;
        Ok(Self { root, key, client })
    }

    pub fn inference_url(&self) -> Result<Url> {
        Ok(self.root.join("v1")?)
    }

    pub fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let response = self
            .client
            .get(self.root.join(path)?)
            .query(query)
            .bearer_auth(&self.key)
            .send()
            .map_err(|_| tr!("could.not.reach.litellm.or.the.request"))?;
        if !response.status().is_success() {
            return fail(tr!("litellm.returned.http", response.status().as_u16()));
        }
        let data: Value = response
            .json()
            .map_err(|_| tr!("litellm.returned.invalid.json"))?;
        Ok(data.get("info").cloned().unwrap_or(data))
    }
}

fn gateway_root(value: &str) -> Result<Url> {
    let mut url = Url::parse(value).map_err(|_| tr!("invalid.litellm.base.url"))?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return fail(tr!("litellm.base.url.must.be.an.https"));
    }
    let path = url.path().trim_end_matches('/');
    url.set_path(&format!("{}/", path.strip_suffix("/v1").unwrap_or(path)));
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_every_missing_setting_before_validating_the_url() {
        for (url, key, expected) in [
            (None, None, vec![URL_ENV, KEY_ENV]),
            (None, Some("test-key"), vec![URL_ENV]),
            (Some("invalid-url"), None, vec![KEY_ENV]),
        ] {
            let error = Gateway::from_settings(url.map(str::to_owned), key.map(str::to_owned))
                .err()
                .unwrap()
                .to_string();
            assert_eq!(error.lines().skip(1).collect::<Vec<_>>(), expected);
        }
    }
}
