use super::canvas::{ACCENT, BORDER, Canvas, MUTED, TEXT};
use crate::language::tr;
use crate::litellm::Quota;
use windows_sys::Win32::Graphics::Gdi::{DT_LEFT, DT_RIGHT};

impl Canvas {
    pub(super) fn limits_loading(&self, elapsed: std::time::Duration) {
        for area in [
            [32, 143, 112, 155],
            [32, 168, 296, 174],
            [32, 188, 158, 198],
        ] {
            self.round(area, BORDER, 7);
            self.shimmer(area, elapsed);
        }
    }

    pub(super) fn quota(&self, quota: Option<&Quota>) {
        if let Some(quota) = quota {
            self.text(
                &tr!("updated", quota.checked.format("%H:%M")),
                [181, 110, 296, 135],
                12,
                400,
                MUTED,
                DT_RIGHT,
            );
            if let Some((left, limit, spend)) = quota.remaining() {
                let fraction = (left / limit).clamp(0.0, 1.0);
                self.text(
                    &format!("${left:.2}"),
                    [32, 133, 185, 165],
                    28,
                    600,
                    TEXT,
                    DT_LEFT,
                );
                self.text(
                    &format!("{:.1}%", fraction * 100.0),
                    [183, 138, 296, 165],
                    20,
                    600,
                    TEXT,
                    DT_RIGHT,
                );
                self.round([32, 170, 296, 174], BORDER, 4);
                if fraction > 0.0 {
                    self.round(
                        [32, 170, 32 + (264.0 * fraction).round() as i32, 174],
                        ACCENT,
                        4,
                    );
                }
                self.text(tr!("spent"), [32, 182, 130, 202], 12, 400, MUTED, DT_LEFT);
                self.text(
                    &tr!(
                        "quota.spent_of_limit",
                        format!("{spend:.2}"),
                        format!("{limit:.2}")
                    ),
                    [130, 182, 296, 202],
                    13,
                    400,
                    TEXT,
                    DT_RIGHT,
                );
            } else {
                self.text(
                    &quota.balance(),
                    [28, 144, 300, 173],
                    13,
                    400,
                    TEXT,
                    DT_LEFT,
                );
            }
            self.text(
                tr!("reset.label"),
                [32, 202, 75, 223],
                12,
                400,
                MUTED,
                DT_LEFT,
            );
            self.text(
                &quota.reset_value(),
                [75, 202, 296, 223],
                12,
                400,
                TEXT,
                DT_RIGHT,
            );
        } else {
            self.text(
                tr!("quota.unavailable"),
                [28, 144, 300, 173],
                19,
                600,
                TEXT,
                DT_LEFT,
            );
        }
    }
}

impl Canvas {
    pub(super) fn account_limits(&self, account: Option<&crate::codex::AccountLimits>) {
        use crate::codex::AccountLimits;
        let Some(AccountLimits::Available { checked, windows }) = account else {
            let message = if matches!(account, Some(AccountLimits::SignedOut)) {
                tr!("codex.account.signed_out")
            } else {
                tr!("limits.unavailable")
            };
            self.text(message, [32, 144, 296, 173], 16, 600, TEXT, DT_LEFT);
            return;
        };
        self.text(
            &checked.format("%H:%M").to_string(),
            [180, 110, 296, 135],
            12,
            400,
            MUTED,
            DT_RIGHT,
        );
        let now = chrono::Local::now();
        for (window, y) in windows.iter().zip([136, 178]) {
            self.text(&window.label, [32, y, 191, y + 18], 13, 600, TEXT, DT_LEFT);
            self.text(
                &tr!("limits.remaining_percent", window.remaining),
                [190, y, 296, y + 18],
                13,
                600,
                TEXT,
                DT_RIGHT,
            );
            self.round([32, y + 20, 296, y + 24], BORDER, 4);
            if window.remaining > 0 {
                self.round(
                    [
                        32,
                        y + 20,
                        32 + (264 * window.remaining / 100) as i32,
                        y + 24,
                    ],
                    ACCENT,
                    4,
                );
            }
            self.text(
                &window.reset_text(now),
                [32, y + 25, 296, y + 41],
                12,
                400,
                MUTED,
                DT_LEFT,
            );
        }
    }
}
