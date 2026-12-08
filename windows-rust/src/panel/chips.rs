use super::Action;
use crate::App;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXDOUBLECLK, SM_CYDOUBLECLK,
};

impl App {
    pub(super) fn click_action(&self, action: Action, x: i32, y: i32) {
        if !matches!(action, Action::OpenAi | Action::LiteLlm) {
            self.last_chip_click.set(None);
            self.run_action(action);
            return;
        }
        let (time, dx, dy) = unsafe {
            (
                GetDoubleClickTime(),
                GetSystemMetrics(SM_CXDOUBLECLK),
                GetSystemMetrics(SM_CYDOUBLECLK),
            )
        };
        let double = self
            .last_chip_click
            .get()
            .is_some_and(|(previous, at, px, py)| {
                previous == action
                    && at.elapsed() <= Duration::from_millis(u64::from(time))
                    && (px - x).abs() <= dx / 2
                    && (py - y).abs() <= dy / 2
            });
        self.last_chip_click
            .set((!double).then(|| (action, Instant::now(), x, y)));
        self.run_action(action);
        if double {
            self.key_switch(action);
        }
    }

    pub(super) fn key_switch(&self, action: Action) -> bool {
        let target = match action {
            Action::OpenAi => "openai",
            Action::LiteLlm => "litellm",
            _ => return false,
        };
        self.select_limits(action == Action::OpenAi);
        if self.provider.borrow().as_deref() != Some(target) {
            self.switch(target);
        }
        true
    }
}
