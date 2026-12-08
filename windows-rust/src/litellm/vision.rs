use crate::{Result, language::tr};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn image_models(groups: &Value) -> Result<BTreeSet<&str>> {
    Ok(groups["data"]
        .as_array()
        .ok_or(tr!("litellm.did.not.return.model.capabilities"))?
        .iter()
        .filter(|group| group["supports_vision"].as_bool() == Some(true))
        .filter_map(|group| group["model_group"].as_str())
        .collect())
}

pub(super) fn context_window(groups: &Value, models: &Value, id: &str) -> Option<i64> {
    [(groups, "model_group"), (models, "id")]
        .into_iter()
        .filter_map(|(reply, key)| {
            reply["data"]
                .as_array()?
                .iter()
                .find(|row| row[key].as_str() == Some(id))?["max_input_tokens"]
                .as_f64()
                .filter(|&tokens| tokens >= 1.0 && tokens < i64::MAX as f64)
                .map(|tokens| tokens.floor() as i64)
        })
        .min()
}

pub(super) fn reasoning_levels(id: &str, aliases: &str) -> Option<Value> {
    let levels: &[&str] = if id.eq_ignore_ascii_case("Gemma-4") {
        &["none", "minimal", "low", "medium", "high", "xhigh", "max"]
    } else if aliases.split(',').any(|alias| alias.trim() == id) {
        &["low", "medium", "high", "xhigh", "max"]
    } else {
        return None;
    };
    Some(serde_json::json!(
        levels
            .iter()
            .map(|effort| serde_json::json!({"effort": effort, "description": effort}))
            .collect::<Vec<_>>()
    ))
}

pub(super) fn model_version(id: &str) -> Vec<u64> {
    id.trim_start_matches(|c: char| !c.is_ascii_digit())
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()
        .unwrap_or_default()
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{context_window, image_models, model_version, reasoning_levels};
    use serde_json::json;

    #[test]
    fn catalog_uses_the_lower_context_and_numeric_versions() {
        let groups = json!({"data": [{"model_group": "Gemma-4", "max_input_tokens": 131072.0}]});
        let models = json!({"data": [{"id": "Gemma-4", "max_input_tokens": 922000}]});
        assert_eq!(context_window(&groups, &models, "Gemma-4"), Some(131072));
        assert_eq!(context_window(&groups, &models, "Unknown"), None);
        let mut ids = ["gpt-6.2", "Gemma-4", "gpt-6.1", "gpt-6.10"];
        ids.sort_by_cached_key(|id| std::cmp::Reverse(model_version(id)));
        assert_eq!(ids, ["gpt-6.10", "gpt-6.2", "gpt-6.1", "Gemma-4"]);
    }

    #[test]
    fn reasoning_aliases_are_configured_without_gateway_defaults() {
        assert!(reasoning_levels("custom-model", "first, custom-model").is_some());
        assert!(reasoning_levels("custom-model", "custom-model-preview").is_none());
        assert!(reasoning_levels("Gemma-4", "").is_some());
    }

    #[test]
    fn only_explicit_vision_groups_accept_images() {
        let groups = json!({"data": [
            {"model_group": "vision-alias", "supports_vision": true},
            {"model_group": "text-alias", "supports_vision": false},
            {"model_group": "unknown-alias"}
        ]});
        assert_eq!(
            image_models(&groups)
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["vision-alias"]
        );
        assert!(image_models(&json!({})).is_err());
    }
}
