use super::Desktop;
use crate::language::tr;
use crate::{Result, fail, litellm};
use serde_json::{Value, json};
use std::{env, fs, os::windows::process::CommandExt, path::Path, process::Command};

pub fn check_catalog() -> Result<usize> {
    let desktop = Desktop::find()?;
    let (model, catalog) =
        desktop.litellm_catalog(&litellm::Gateway::from_env()?, None, Value::Null)?;
    let path = env::temp_dir().join(format!(
        "provider-switcher-{}-catalog.json",
        std::process::id()
    ));
    fs::write(&path, serde_json::to_vec(&catalog)?)?;
    let result = verify_catalog(&desktop, &path, &model);
    let _ = fs::remove_file(path);
    result
}

impl Desktop {
    fn client_version(&self) -> Option<String> {
        let output = Command::new(&self.cli)
            .arg("--version")
            .creation_flags(super::NO_WINDOW)
            .output()
            .ok()?;
        let version = std::str::from_utf8(&output.stdout)
            .ok()?
            .split_whitespace()
            .nth(1)?;
        output
            .status
            .success()
            .then(|| version.split('-').next().unwrap_or(version).to_owned())
    }

    pub(super) fn litellm_catalog(
        &self,
        gateway: &litellm::Gateway,
        current: Option<&str>,
        previous: Value,
    ) -> Result<(String, Value)> {
        litellm::catalog(gateway, current, previous, self.client_version().as_deref())
    }
}

pub(super) fn verify_catalog(desktop: &Desktop, path: &Path, model: &str) -> Result<usize> {
    let catalog: Value = serde_json::from_slice(&fs::read(path)?)?;
    desktop.connect(
        &[
            format!("model_catalog_json={}", json!(path)),
            "model_provider=\"litellm\"".into(),
            format!("model={}", json!(model)),
        ],
        |rpc| {
            let mut models = std::collections::HashMap::new();
            let mut cursor = Value::Null;
            loop {
                let reply = rpc.call(
                    "model/list",
                    json!({"limit":100,"modelProvider":"litellm","cursor":cursor}),
                )?;
                models.extend(
                    reply["data"]
                        .as_array()
                        .ok_or(tr!("codex.did.not.return.a.model.list"))?
                        .iter()
                        .filter_map(|item| {
                            Some((item["model"].as_str()?.to_owned(), item.clone()))
                        }),
                );
                if reply["nextCursor"].is_null() || cursor == reply["nextCursor"] {
                    break;
                }
                cursor = reply["nextCursor"].clone();
            }
            let expected = catalog["models"]
                .as_array()
                .ok_or(tr!("the.litellm.catalog.is.invalid"))?;
            if !expected.iter().all(|entry| {
                entry["slug"]
                    .as_str()
                    .is_some_and(|slug| models.contains_key(slug))
            }) {
                return fail(tr!(
                    "codex.did.not.accept.the.full.litellm",
                    expected.len(),
                    models.len()
                ));
            }
            for entry in expected {
                let slug = entry["slug"].as_str().unwrap_or_default();
                let has_image = |modalities: &Value| {
                    modalities
                        .as_array()
                        .is_some_and(|values| values.iter().any(|v| v == "image"))
                };
                if has_image(&models[slug]["inputModalities"])
                    != has_image(&entry["input_modalities"])
                {
                    return fail(tr!("codex.did.not.confirm.image.capabilities.for", slug));
                }
                let actual = &models[slug];
                let has_tier = |tiers: &Value| {
                    tiers
                        .as_array()
                        .is_some_and(|tiers| tiers.iter().any(|tier| tier["id"] == "priority"))
                };
                let legacy_fast = actual["additionalSpeedTiers"]
                    .as_array()
                    .is_some_and(|tiers| tiers.iter().any(|tier| tier == "fast"));
                if has_tier(&entry["service_tiers"])
                    != (has_tier(&actual["serviceTiers"]) || legacy_fast)
                {
                    return fail(tr!("codex.did.not.confirm.fast", slug));
                }
                let efforts = |items: &Value, field: &str| {
                    items
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|item| item[field].as_str().map(str::to_owned))
                        .collect::<std::collections::BTreeSet<_>>()
                };
                if actual["defaultReasoningEffort"] != entry["default_reasoning_level"]
                    || efforts(&actual["supportedReasoningEfforts"], "reasoningEffort")
                        != efforts(&entry["supported_reasoning_levels"], "effort")
                {
                    return fail(tr!("codex.did.not.confirm.reasoning", slug));
                }
            }
            Ok(expected.len())
        },
    )
}
