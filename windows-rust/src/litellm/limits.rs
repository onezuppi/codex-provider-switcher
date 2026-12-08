use super::Quota;
use crate::language::tr;
use chrono::{DateTime, Local};
use serde_json::Value;
use std::fmt::Write;

pub(super) fn summarize(budgets: &[(&'static str, &Value, &Value)]) -> Quota {
    let mut primary = None;
    let mut details = String::new();
    for &(label, config, usage) in budgets {
        let mut section = String::new();
        if config["max_budget"].is_number() {
            let total = Quota::from_budget(config, usage, label);
            if let Some(period) = config["budget_duration"].as_str() {
                let _ = writeln!(section, "{period}");
            }
            let _ = writeln!(section, "{}\n{}", total.balance(), total.reset_text());
            if primary.is_none() {
                primary = Some(total);
            }
        }
        if let Some(windows) = config["budget_limits"].as_array() {
            for window in windows {
                let (Some(period), Some(limit)) = (
                    window["budget_duration"].as_str(),
                    window["max_budget"].as_f64(),
                ) else {
                    continue;
                };
                let _ = write!(section, "{period}: ${limit:.2}");
                if let Some(reset) = window["reset_at"]
                    .as_str()
                    .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                {
                    let reset = reset.with_timezone(&Local).format("%d.%m.%Y %H:%M");
                    let _ = write!(section, " | {} {reset}", tr!("reset.label"));
                }
                let _ = writeln!(section);
            }
        }
        if let Some(models) = config["model_max_budget"].as_object() {
            for (model, entry) in models {
                let limit = entry.as_f64().or_else(|| entry["max_budget"].as_f64());
                if let Some(limit) = limit {
                    let _ = write!(section, "{model}: ${limit:.2}");
                    if let Some(period) = entry["budget_duration"].as_str() {
                        let _ = write!(section, " ({period})");
                    }
                    let _ = writeln!(section);
                }
            }
        }
        if let Some(limit) = config["soft_budget"].as_f64() {
            let _ = writeln!(section, "{}: ${limit:.2}", tr!("alert.threshold"));
        }
        for (field, name) in [
            ("rpm_limit", "RPM"),
            ("tpm_limit", "TPM"),
            ("max_parallel_requests", tr!("concurrent.requests")),
        ] {
            if let Some(limit) = config[field].as_u64() {
                let _ = writeln!(section, "{name}: {limit}");
            }
        }
        if !section.is_empty() {
            let _ = writeln!(details, "{label}\n{section}");
        }
    }
    let mut quota = primary
        .unwrap_or_else(|| Quota::from_budget(&Value::Null, &Value::Null, tr!("litellm.balance")));
    quota.details = details.trim_end().to_owned();
    quota
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reports_separate_windows_without_reusing_cumulative_spend() {
        let key = json!({"spend": 90, "budget_limits": [
            {"budget_duration": "2h", "max_budget": 25},
            {"budget_duration": "7d", "max_budget": 150}
        ], "rpm_limit": 100});
        let member = json!({"budget_duration": "24h", "max_budget": 60});
        let quota = summarize(&[
            ("Member", &member, &json!({"spend": 10})),
            ("Key", &key, &key),
        ]);
        assert_eq!(quota.remaining(), Some((50.0, 60.0, 10.0)));
        for line in ["2h: $25.00", "7d: $150.00", "RPM: 100"] {
            assert!(quota.details.contains(line));
        }
        assert!(!quota.details.contains("$90.00"));
    }
}
