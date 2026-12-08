use super::Gateway;
use serde_json::{Value, json};

pub(super) fn read(gateway: &Gateway, version: Option<&str>) -> Value {
    // Older gateways can return the standard list or reject the Codex query.
    version
        .and_then(|version| {
            gateway
                .get("v1/models", &[("client_version", version)])
                .ok()
        })
        .unwrap_or_default()
}

pub(super) fn apply(catalog: &Value, id: &str, entry: &mut Value) {
    let Some(model) = catalog["models"]
        .as_array()
        .and_then(|models| models.iter().find(|model| model["slug"] == id))
    else {
        return;
    };
    let levels: Vec<_> = model["supported_reasoning_levels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|level| {
            let effort = level["effort"].as_str()?;
            matches!(effort, "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra")
                .then(|| json!({"effort": effort, "description": level["description"].as_str().unwrap_or(effort)}))
        })
        .collect();
    if !levels.is_empty() {
        let supports = |effort: &Value| levels.iter().any(|level| level["effort"] == *effort);
        entry["default_reasoning_level"] = if levels.iter().any(|level| level["effort"] == "medium")
        {
            json!("medium")
        } else if supports(&model["default_reasoning_level"]) {
            model["default_reasoning_level"].clone()
        } else {
            levels[0]["effort"].clone()
        };
        entry["supported_reasoning_levels"] = json!(levels);
    }
    let priority = model["service_tiers"]
        .as_array()
        .is_some_and(|tiers| tiers.iter().any(|tier| tier["id"] == "priority"));
    let legacy = model["service_tiers"].is_null()
        && model["additional_speed_tiers"]
            .as_array()
            .is_some_and(|tiers| tiers.iter().any(|tier| tier == "fast"));
    if priority || legacy {
        entry["service_tiers"] = json!([{
            "id": "priority", "name": "Fast", "description": "Priority processing"
        }]);
        entry["additional_speed_tiers"] = json!(["fast"]);
    }
}
