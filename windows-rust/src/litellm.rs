use crate::{Result, language::tr};
mod capabilities;
mod gateway;
mod limits;
mod vision;
use chrono::{DateTime, FixedOffset, Local, Utc};
pub use gateway::{Gateway, KEY_ENV, missing_settings_heading};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub struct Quota {
    limit: Option<f64>,
    spend: Option<f64>,
    reset: Option<DateTime<FixedOffset>>,
    pub checked: DateTime<Local>,
    pub label: &'static str,
    pub details: String,
}

impl Quota {
    pub fn remaining(&self) -> Option<(f64, f64, f64)> {
        let (limit, spend) = (self.limit?, self.spend?);
        (limit > 0.0).then(|| ((limit - spend).max(0.0), limit, spend))
    }

    pub fn read() -> Result<Self> {
        let gateway = Gateway::from_env()?;
        let key = gateway.get("key/info", &[])?;
        let Some(team_id) = key["team_id"].as_str().filter(|id| !id.is_empty()) else {
            return Ok(limits::summarize(&[(tr!("key.budget"), &key, &key)]));
        };
        let team = gateway.get("team/info", &[("team_id", team_id)])?;
        let member = key["user_id"]
            .as_str()
            .and_then(|user_id| {
                team["team_memberships"]
                    .as_array()?
                    .iter()
                    .find(|row| row["user_id"] == user_id)
            })
            .unwrap_or(&Value::Null);
        Ok(limits::summarize(&[
            (
                tr!("personal.budget"),
                &member["litellm_budget_table"],
                member,
            ),
            (tr!("key.budget"), &key, &key),
            (tr!("team.budget"), &team["team_info"], &team["team_info"]),
        ]))
    }

    fn from_budget(budget: &Value, usage: &Value, label: &'static str) -> Self {
        Self {
            limit: budget["max_budget"].as_f64(),
            spend: usage["spend"].as_f64(),
            reset: budget
                .get("budget_reset_at")
                .and_then(Value::as_str)
                .and_then(|value| DateTime::parse_from_rfc3339(value).ok()),
            checked: Local::now(),
            label,
            details: String::new(),
        }
    }

    pub fn balance(&self) -> String {
        let money =
            |value: Option<f64>| value.map_or(tr!("unknown").into(), |v| format!("${v:.2}"));
        match (self.limit, self.spend) {
            (Some(limit), Some(spend)) if limit > 0.0 => {
                let left = (limit - spend).max(0.0);
                tr!(
                    "quota.balance",
                    format!("{left:.2}"),
                    format!("{limit:.2}"),
                    format!("{:.1}", left / limit * 100.0),
                    format!("{spend:.2}")
                )
            }
            _ => {
                tr!(
                    "balance.unknown.limit.spent",
                    money(self.limit),
                    money(self.spend)
                )
            }
        }
    }

    pub fn reset_text(&self) -> String {
        self.format_reset(false)
    }

    pub fn reset_value(&self) -> String {
        self.format_reset(true)
    }

    fn format_reset(&self, value_only: bool) -> String {
        let Some(reset) = self.reset else {
            return tr!("quota.reset_unknown").into();
        };
        let left = (reset.with_timezone(&Utc) - Utc::now()).num_seconds();
        let delta = match left {
            ..=0 => tr!("reset.is.due").into(),
            1..=59 => tr!("less.than.a.minute").into(),
            _ => {
                tr!("in.h.min", left / 3600, left / 60 % 60)
            }
        };
        let date = reset.with_timezone(&Local).format("%d.%m.%Y %H:%M");
        if value_only {
            tr!("quota.reset_value", date, delta)
        } else {
            tr!("reset.delta", date, delta)
        }
    }
}

pub fn catalog(
    gateway: &Gateway,
    current: Option<&str>,
    previous_catalog: Value,
    client_version: Option<&str>,
) -> Result<(String, Value)> {
    let data = gateway.get("v1/models", &[])?;
    let show_fast = crate::fast_models::enabled()?;
    let mut seen = BTreeSet::new();
    let mut ids: Vec<_> = data["data"]
        .as_array()
        .ok_or(tr!("litellm.did.not.return.the.model.catalog"))?
        .iter()
        .filter(|row| {
            !matches!(
                row["mode"].as_str(),
                Some(
                    "embedding"
                        | "image_generation"
                        | "audio_speech"
                        | "audio_transcription"
                        | "moderation"
                        | "rerank"
                )
            )
        })
        .filter_map(|row| row["id"].as_str())
        .filter(|id| !id.trim().is_empty() && !id.chars().any(char::is_control))
        .filter(|id| show_fast || !crate::fast_models::is_alias(id))
        .filter(|id| seen.insert(*id))
        .collect();
    ids.sort_by_cached_key(|id| std::cmp::Reverse(vision::model_version(id)));
    if show_fast {
        crate::fast_models::pair_aliases(&mut ids);
    }
    let model = current
        .filter(|m| seen.contains(m))
        .or_else(|| ids.first().copied())
        .ok_or(tr!("litellm.returned.an.empty.model.catalog"))?;
    let groups = gateway.get("model_group/info", &[])?;
    let image_models = vision::image_models(&groups)?;
    let reasoning_models = gateway::reasoning_models();
    let codex_catalog = capabilities::read(gateway, client_version);
    let models: Vec<_> = ids.into_iter()
        .enumerate().map(|(index, id)| { let context = vision::context_window(&groups, &data, id);
            let gemma = id.eq_ignore_ascii_case("Gemma-4");
            let model_reasoning = vision::reasoning_levels(id, &reasoning_models);
            let default_reasoning = if model_reasoning.is_some() { "medium" } else { "none" };
            let reasoning = model_reasoning.unwrap_or_else(||
                json!([{"effort": "none", "description": tr!("no.explicit.reasoning.level.requested")}])
            );
            let mut entry = json!({
            "slug": id, "display_name": id, "description": "LiteLLM",
            "priority": index, "visibility": "list", "supported_in_api": true,
            "context_window": context, "max_context_window": context,
            "effective_context_window_percent": 95,
            "shell_type": "shell_command", "support_verbosity": false,
            "supported_reasoning_levels": reasoning,
            "default_reasoning_level": default_reasoning, "supports_reasoning_summary_parameter": false,
            "default_reasoning_summary": "none", "supports_reasoning_summaries": false,
            "base_instructions": "You are Codex, a coding assistant. Follow the user's instructions and use available tools to work in the shared workspace.",
            "truncation_policy": {"mode": "tokens", "limit": 10000},
            "experimental_supported_tools": [], "input_modalities": if gemma || image_models.contains(id) { json!(["text", "image"]) } else { json!(["text"]) },
        });
            if gemma { entry["tool_mode"] = json!("code_mode_only"); }
            capabilities::apply(&codex_catalog, id, &mut entry);
            entry
        }).collect();
    Ok((
        model.to_owned(),
        json!({ "models": models, "switcher_previous_catalog": previous_catalog }),
    ))
}
