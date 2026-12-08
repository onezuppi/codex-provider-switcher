use super::{
    Desktop, Rpc,
    catalog::verify_catalog,
    close::{CloseOutcome, close_when_idle},
    commit::{commit, ensure_unchanged, reopen_after_switch},
    home, provider,
    rpc::CONTEXT_KEYS,
};
use crate::language::tr;
use crate::{Result, fail, litellm};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::SeqCst},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub fn change(
    target: &str,
    phase: Arc<AtomicU8>,
    progress: impl Fn(String),
    confirm: impl Fn() -> bool,
) -> Result<String> {
    let gateway = (target == "litellm")
        .then(litellm::Gateway::for_codex)
        .transpose()?;
    let desktop = Desktop::find()?;
    let previous = provider()?;
    let before = desktop.connect(&[], |rpc| {
        let providers = rpc.call("modelProvider/list", json!({}))?;
        if providers["canChangeDefault"] != true {
            return fail(tr!("codex.settings.do.not.allow.changing.providers"));
        }
        if !providers["data"]
            .as_array()
            .is_some_and(|list| list.iter().any(|row| row["id"] == target))
        {
            return fail(tr!("the.selected.provider.is.not.configured.in"));
        }
        rpc.config()
    })?;
    if before.provider() != previous {
        return fail(tr!("the.configured.provider.differs.from.the.active"));
    }
    let catalog_root = home().join("provider-switcher-catalog");
    let existing_catalog = before.user["model_catalog_json"].clone();
    let managed = existing_catalog
        .as_str()
        .filter(|path| Path::new(path).parent() == Some(catalog_root.as_path()));
    let saved_choices = match managed.map(fs::read_to_string).transpose() {
        Ok(Some(text)) => serde_json::from_str::<Value>(&text)?,
        Ok(None) => json!({
            "switcher_previous_catalog": existing_catalog,
            "switcher_previous_model": if previous == "openai" { before.user["model"].clone() } else { Value::Null },
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(error) => return Err(error.into()),
    };
    let prior_context = saved_choices
        .get("switcher_previous_context")
        .cloned()
        .unwrap_or_else(|| {
            Value::Object(
                CONTEXT_KEYS
                    .into_iter()
                    .map(|key| (key.into(), before.user[key].clone()))
                    .collect(),
            )
        });
    let prior_catalog = saved_choices["switcher_previous_catalog"].clone();
    let prior_catalog = if prior_catalog
        .as_str()
        .is_some_and(|path| Path::new(path) == home().join("litellm-models.json"))
    {
        Value::Null
    } else {
        prior_catalog
    };
    if target == "openai" && previous == target && managed.is_none() {
        return Ok(tr!("openai.is.already.selected").into());
    }
    let mut new_catalog = None;
    let (model, catalog_path, endpoint) = if let Some(gateway) = gateway {
        progress(tr!("loading.litellm.models").into());
        let (model, mut catalog) =
            litellm::catalog(&gateway, before.user["model"].as_str(), prior_catalog)?;
        if !catalog["models"].as_array().is_some_and(|entries| {
            entries
                .iter()
                .any(|entry| entry["slug"] == model && entry["context_window"].is_number())
        }) {
            return fail(crate::language::interpolate(
                tr!("litellm.model_context_unknown"),
                std::slice::from_ref(&model),
            ));
        }
        catalog["switcher_previous_model"] = saved_choices["switcher_previous_model"].clone();
        catalog["switcher_previous_context"] = prior_context.clone();
        if phase.load(SeqCst) == 2 {
            return Ok(tr!("switch.cancelled").into());
        }
        fs::create_dir_all(&catalog_root)?;
        let path = catalog_root.join(format!(
            "{}.json",
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::write(&path, serde_json::to_vec(&catalog)?)?;
        new_catalog = Some(path.clone());
        (
            model,
            json!(path),
            Some(gateway.inference_url()?.to_string()),
        )
    } else {
        (String::new(), prior_catalog, None)
    };
    let mut terminated_since = None;
    let mut committed_at = None;
    let result = (|| {
        if let Some(path) = &new_catalog {
            verify_catalog(&desktop, path, &model)?;
        }
        let recheck = || {
            ensure_unchanged(
                &desktop.connect(&[], Rpc::config)?,
                &before,
                endpoint.is_some(),
            )
        };
        match close_when_idle(
            &desktop,
            &phase,
            &progress,
            &confirm,
            &recheck,
            &mut terminated_since,
        )? {
            CloseOutcome::Cancelled => {
                return Ok(tr!("switch.cancelled").into());
            }
            CloseOutcome::Closed => {}
            CloseOutcome::NotRunning if phase.compare_exchange(1, 3, SeqCst, SeqCst).is_err() => {
                return Ok(tr!("switch.cancelled").into());
            }
            CloseOutcome::NotRunning => {}
        }
        progress(tr!("switching.provider").into());
        let model_override = if target == "litellm" {
            json!(model)
        } else {
            saved_choices["switcher_previous_model"].clone()
        };
        let mut values = json!({"model_provider":target, "model":model_override, "model_catalog_json":catalog_path});
        for key in CONTEXT_KEYS {
            values[key] = if target == "litellm" {
                Value::Null
            } else {
                prior_context[key].clone()
            };
        }
        if let Some(endpoint) = &endpoint {
            let provider = &before.effective["model_providers"]["litellm"];
            let key = if provider["auth"].is_null() {
                json!(litellm::KEY_ENV)
            } else {
                before.user["model_providers"]["litellm"]["env_key"].clone()
            };
            values["model_providers"] = json!({"litellm":{"base_url":endpoint,"env_key":key}});
        }
        commit(&desktop, &before, &values, endpoint.is_some())?;
        committed_at = Some(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64);
        Ok(if target == "litellm" && previous == target {
            tr!("models.updated").into()
        } else {
            String::new()
        })
    })();
    if committed_at.is_none()
        && let Some(path) = new_catalog
    {
        // Keep the file if a committed write lost its response.
        if let Ok(config) = desktop.connect(&[], Rpc::config)
            && config.user["model_catalog_json"].as_str() != path.to_str()
        {
            let _ = fs::remove_file(path);
        }
    }
    let status = reopen_after_switch(&desktop, terminated_since, committed_at, &progress, result)?;
    if committed_at.is_some()
        && let Some(path) = managed
    {
        let _ = fs::remove_file(path);
    }
    Ok(status)
}
