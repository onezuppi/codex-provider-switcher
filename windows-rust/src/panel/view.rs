use super::{
    Action,
    canvas::{BG, BORDER, Canvas, MUTED, SURFACE, TEXT, WARN},
    rgb,
};
use crate::language::tr;
use crate::{App, OPENAI, title};
use std::sync::atomic::Ordering::SeqCst;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DT_LEFT, DT_RIGHT, DeleteObject, EndPaint, FillRect,
        PAINTSTRUCT, SetBkMode, TRANSPARENT,
    },
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetClientRect},
};

impl App {
    pub(super) fn paint(&self, hwnd: HWND) {
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let window_dc = BeginPaint(hwnd, &mut paint);
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area);
            let (width, height) = (area.right, area.bottom);
            let buffer = super::back_buffer::BackBuffer::new(window_dc, width, height);
            let dc = buffer.as_ref().map_or(window_dc, |buffer| buffer.dc());
            let dpi = GetDpiForWindow(hwnd).max(96);
            SetBkMode(dc, TRANSPARENT as i32);
            let brush = CreateSolidBrush(BORDER);
            FillRect(dc, &area, brush);
            DeleteObject(brush);
            let canvas = Canvas { dc, dpi };
            let background = CreateSolidBrush(BG);
            FillRect(
                dc,
                &RECT {
                    left: 1,
                    top: 1,
                    right: width - 1,
                    bottom: height - 1,
                },
                background,
            );
            DeleteObject(background);
            canvas.icon('\u{e8ab}', [16, 7, 35, 37], TEXT);
            canvas.text(title(), [40, 8, 270, 38], 14, 600, TEXT, DT_LEFT);
            canvas.button(
                Action::Menu,
                "",
                (false, None),
                true,
                self.focused.get() == Some(Action::Menu),
            );

            let provider = self.provider.borrow();
            let active_open = provider.as_deref() == Some("openai");
            let active_lite = provider.as_deref() == Some("litellm");
            let actions = self.actions();

            for (action, label, active, id) in [
                (Action::OpenAi, OPENAI, active_open, "openai"),
                (Action::LiteLlm, "LiteLLM", active_lite, "litellm"),
            ] {
                canvas.button(
                    action,
                    label,
                    (
                        active,
                        self.activation
                            .get()
                            .filter(|(target, _, _)| *target == id)
                            .map(|(_, start, motion)| {
                                if motion {
                                    start.elapsed()
                                } else {
                                    std::time::Duration::ZERO
                                }
                            }),
                    ),
                    actions.contains(&action),
                    self.focused.get() == Some(action),
                );
            }
            canvas.round([16, 104, 312, 230], SURFACE, 12);
            let open = self.viewing_openai.get();
            let quota = self.quota.value.borrow();
            let account = self.account.value.borrow();
            let loading = self
                .selected_loading()
                .map(|start| start.elapsed() * u32::from(self.limit_motion.get()));
            let no_limits = if open {
                account.is_none()
            } else {
                quota.is_none()
            };
            let quota_error = self.limits_error();
            canvas.text(
                if open {
                    tr!("chatgpt.limits")
                } else {
                    quota
                        .as_ref()
                        .map_or(tr!("litellm.limits"), |value| value.label)
                },
                [32, 110, 180, 135],
                12,
                600,
                MUTED,
                DT_LEFT,
            );
            let switch_error = self.error.borrow();
            let error = switch_error.is_some();
            let phase = self.phase.load(SeqCst);
            let note = self.status_text.borrow();
            let status = if error {
                tr!("error")
            } else if phase != 0 || !note.is_empty() {
                &note
            } else if quota_error.is_some() {
                tr!("error")
            } else if provider.is_none() {
                tr!("codex.provider.unknown")
            } else {
                ""
            };
            let missing_heading = crate::litellm::missing_settings_heading();
            let missing = [&quota_error, if open { &None } else { &*switch_error }]
                .into_iter()
                .filter_map(|error| error.as_deref())
                .find(|error| error.starts_with(missing_heading));
            if let Some(message) = missing {
                for (line, y) in message.lines().zip([141, 164, 187]) {
                    canvas.text(line, [32, y, 296, y + 22], 14, 500, WARN, DT_LEFT);
                }
            } else if let Some(elapsed) = loading.filter(|_| no_limits) {
                canvas.limits_loading(elapsed);
            } else if open {
                canvas.account_limits(account.as_ref());
            } else {
                canvas.quota(quota.as_ref());
            }
            let refresh = Action::Refresh;
            canvas.fill([1, 238, 327, 301], rgb(38, 38, 38));
            canvas.fill([1, 238, 327, 239], BORDER);
            if status.is_empty() {
                canvas.text(
                    tr!("auto.10.min"),
                    [180, 266, 312, 296],
                    12,
                    400,
                    MUTED,
                    DT_RIGHT,
                );
            } else {
                canvas.text(
                    status,
                    [16, 242, 312, 263],
                    12,
                    400,
                    if error || quota_error.is_some() {
                        WARN
                    } else {
                        MUTED
                    },
                    DT_LEFT,
                );
            }
            canvas.button(
                refresh,
                tr!("refresh"),
                (false, loading),
                actions.contains(&refresh),
                self.focused.get() == Some(refresh),
            );
            for (action, text) in [
                (Action::Cancel, tr!("cancel")),
                (Action::Error, tr!("details")),
            ] {
                if actions.contains(&action) {
                    canvas.button(
                        action,
                        text,
                        (false, None),
                        true,
                        self.focused.get() == Some(action),
                    );
                }
            }
            if let Some(buffer) = buffer {
                buffer.present(window_dc, paint.rcPaint);
            }
            EndPaint(hwnd, &paint);
        }
    }
}
