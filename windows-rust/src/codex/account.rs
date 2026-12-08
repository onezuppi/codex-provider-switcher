use super::Desktop;
use crate::{Result, language::tr};
use chrono::{DateTime, Local};
use serde_json::{Value, json};

pub enum AccountLimits {
    SignedOut,
    Available {
        checked: DateTime<Local>,
        windows: Vec<LimitWindow>,
    },
}

pub struct LimitWindow {
    pub label: String,
    pub remaining: i64,
    reset: Option<DateTime<Local>>,
}

impl LimitWindow {
    pub fn reset_text(&self, now: DateTime<Local>) -> String {
        let Some(reset) = self.reset else {
            return tr!("reset.time.unavailable").into();
        };
        let seconds = (reset - now).num_seconds();
        if seconds <= 0 {
            return tr!("reset.time.reached").into();
        }
        let minutes = (seconds + 59) / 60;
        let remaining = if minutes >= 1440 {
            tr!("duration.days_hours", minutes / 1440, minutes / 60 % 24)
        } else if minutes >= 60 {
            tr!("duration.hours_minutes", minutes / 60, minutes % 60)
        } else {
            tr!("duration.minutes", minutes)
        };
        tr!("resets.in", remaining, reset.format("%d.%m %H:%M"))
    }
}

pub fn account_limits() -> Result<AccountLimits> {
    let reply = Desktop::find()?.connect(&["model_provider=\"openai\"".into()], |rpc| {
        let status = rpc.call("account/read", json!({"refreshToken": false}))?;
        match status.get("account") {
            Some(Value::Null) => Ok(None),
            Some(Value::Object(_)) => rpc.call("account/rateLimits/read", json!({})).map(Some),
            _ => crate::fail(tr!("codex.account.status_unavailable")),
        }
    })?;
    let Some(reply) = reply else {
        return Ok(AccountLimits::SignedOut);
    };
    let buckets = reply["rateLimitsByLimitId"].as_object();
    let mut result_windows = windows(&reply["rateLimits"]);
    if result_windows.is_empty() {
        result_windows = windows(&reply["rateLimitsByLimitId"]["codex"]);
    }
    if let Some(buckets) = buckets {
        for (id, bucket) in buckets.iter().filter(|(id, _)| *id != "codex") {
            let label = bucket["limitName"].as_str().unwrap_or(id);
            result_windows.extend(crate::codex::account::windows(bucket).into_iter().map(
                |mut window| {
                    window.label = format!("{label} · {}", window.label);
                    window
                },
            ));
        }
    }
    if result_windows.is_empty() {
        return crate::fail(tr!("codex.did.not.return.chatgpt.limits"));
    }
    Ok(AccountLimits::Available {
        checked: Local::now(),
        windows: result_windows,
    })
}

fn windows(bucket: &Value) -> Vec<LimitWindow> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let window = &bucket[key];
            let remaining = 100 - window["usedPercent"].as_i64()?.clamp(0, 100);
            let label = match window["windowDurationMins"].as_i64() {
                Some(mins) if mins > 0 && mins % 1440 == 0 => tr!("duration.days", mins / 1440),
                Some(mins) if mins > 0 && mins % 60 == 0 => tr!("duration.hours", mins / 60),
                Some(mins) if mins > 0 => tr!("duration.minutes", mins),
                _ if key == "primary" => tr!("primary").into(),
                _ => tr!("secondary").into(),
            };
            let reset = window["resetsAt"]
                .as_i64()
                .and_then(|timestamp| DateTime::from_timestamp(timestamp, 0))
                .map(|date| date.with_timezone(&Local));
            Some(LimitWindow {
                label,
                remaining,
                reset,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::windows;
    use crate::language::tr;
    use chrono::{DateTime, Local};
    use serde_json::json;

    #[test]
    fn renders_independent_five_hour_and_weekly_resets() {
        let now = DateTime::from_timestamp(1_800_000_000, 0)
            .unwrap()
            .with_timezone(&Local);
        let windows = windows(&json!({
            "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": now.timestamp() + 3600},
            "secondary": {"usedPercent": 60, "windowDurationMins": 10080, "resetsAt": now.timestamp() + 172800}
        }));
        assert_eq!(windows.len(), 2);
        assert_eq!(
            (&windows[0].label, windows[0].remaining),
            (&tr!("duration.hours", 5), 75)
        );
        assert_eq!(
            (&windows[1].label, windows[1].remaining),
            (&tr!("duration.days", 7), 40)
        );
        assert!(
            windows[0]
                .reset_text(now)
                .contains(&tr!("duration.hours_minutes", 1, 0))
        );
        assert!(
            windows[1]
                .reset_text(now)
                .contains(&tr!("duration.days_hours", 2, 0))
        );
    }
}
