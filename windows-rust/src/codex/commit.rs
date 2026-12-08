use super::{
    Desktop, Rpc,
    rpc::{Config, MODEL_OVERRIDE_KEYS},
};
use crate::{Result, fail, language::tr};
use serde_json::Value;

pub(super) fn commit(
    desktop: &Desktop,
    before: &Config,
    values: &Value,
    with_endpoint: bool,
) -> Result<()> {
    let (snapshot, written) = desktop.connect(&[], |rpc| {
        let snapshot = rpc.config()?;
        ensure_unchanged(&snapshot, before, with_endpoint)?;
        let written = rpc.write(&snapshot, values, with_endpoint)?;
        Ok((snapshot, written))
    })?;
    let actual = desktop.connect(&[], Rpc::config)?;
    let target = values["model_provider"].as_str().unwrap_or_default();
    let accepted = written["overriddenMetadata"].is_null()
        && actual.provider() == target
        && actual.matches_user_values(values, with_endpoint)
        && (values["model"].is_null() || actual.effective["model"] == values["model"])
        && actual.effective["model_catalog_json"] == values["model_catalog_json"]
        && (target != "litellm"
            || MODEL_OVERRIDE_KEYS
                .into_iter()
                .all(|key| actual.effective[key].is_null()))
        && (!with_endpoint
            || ["base_url", "env_key"].into_iter().all(|key| {
                actual.effective["model_providers"]["litellm"][key]
                    == values["model_providers"]["litellm"][key]
            }));
    if accepted {
        return Ok(());
    }
    if actual.matches_user_values(values, with_endpoint) {
        desktop.connect(&[], |rpc| rpc.write(&actual, &snapshot.user, with_endpoint))?;
        if !desktop
            .connect(&[], Rpc::config)?
            .matches_user_values(&snapshot.user, with_endpoint)
        {
            return fail(tr!("could.not.verify.the.restored.configuration"));
        }
    }
    fail(tr!("codex.did.not.confirm.the.new.configuration"))
}

pub(super) fn ensure_unchanged(
    snapshot: &Config,
    before: &Config,
    with_endpoint: bool,
) -> Result<()> {
    if snapshot.provider() != before.provider()
        || !snapshot.matches_user_values(&before.user, with_endpoint)
        || (with_endpoint
            && snapshot.effective["model_providers"]["litellm"]["auth"]
                != before.effective["model_providers"]["litellm"]["auth"])
    {
        return fail(tr!("provider.settings.changed.while.waiting.try.switching"));
    }
    Ok(())
}

pub(super) fn reopen_after_switch(
    desktop: &Desktop,
    terminated_since: Option<u64>,
    committed_at: Option<u64>,
    progress: &impl Fn(String),
    result: Result<String>,
) -> Result<String> {
    let Some(since) = committed_at.or(terminated_since) else {
        return result;
    };
    progress(tr!("opening.codex").into());
    if let Err(error) = desktop.reopen(since) {
        return match result {
            Ok(_) => Err(error),
            Err(previous) => fail(format!("{previous} {error}")),
        };
    }
    result
}

impl Config {
    pub(super) fn prior_model_overrides(&self, saved: &Value) -> Value {
        Value::Object(
            MODEL_OVERRIDE_KEYS
                .into_iter()
                .map(|key| {
                    let value = saved["switcher_previous_context"]
                        .get(key)
                        .unwrap_or(&self.user[key]);
                    (key.into(), value.clone())
                })
                .collect(),
        )
    }
}
