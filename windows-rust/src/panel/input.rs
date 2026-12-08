use super::{Action, px};
use crate::language::tr;
use crate::{App, nwg, title};
use std::sync::atomic::Ordering::SeqCst;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            IsWindowVisible, PostMessageW, RegisterWindowMessageW, SW_HIDE, ShowWindow,
            WM_ACTIVATE, WM_APP, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_PAINT,
            WM_RBUTTONUP, WM_TIMER, WM_USER,
        },
    },
};

const DISMISS: u32 = WM_APP + 1;
const NWG_TRAY: u32 = WM_USER + 102;
const NWG_TIMER_TICK: u32 = WM_USER + 103;

fn taskbar_created() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE.get_or_init(|| {
        let name: Vec<_> = "TaskbarCreated".encode_utf16().chain(Some(0)).collect();
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

impl App {
    pub fn panel_event(&self, hwnd: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
        match msg {
            msg if msg >= 0xc000 && msg == taskbar_created() => {
                self.tray_registered.set(false);
                Some(0)
            }
            NWG_TRAY => {
                match l as u16 as u32 {
                    WM_LBUTTONUP => {
                        if unsafe { IsWindowVisible(hwnd) == 0 }
                            && let Ok(provider) = crate::codex::provider()
                        {
                            self.viewing_openai.set(provider == "openai");
                        }
                        self.show_panel();
                    }
                    WM_RBUTTONUP => self.popup(),
                    _ => {}
                }
                Some(0)
            }
            WM_TIMER if w == super::activation::TIMER => {
                self.redraw_panel();
                Some(0)
            }
            NWG_TIMER_TICK => {
                self.tick();
                Some(0)
            }
            WM_ACTIVATE if w & 0xffff == 0 => {
                unsafe {
                    PostMessageW(hwnd, DISMISS, 0, 0);
                }
                None
            }
            WM_ERASEBKGND => Some(1),
            WM_PAINT => {
                self.paint(hwnd);
                Some(0)
            }
            WM_KEYDOWN if w == 0x1b => {
                unsafe {
                    PostMessageW(hwnd, DISMISS, 0, 0);
                }
                Some(0)
            }
            DISMISS | WM_CLOSE => {
                self.last_chip_click.set(None);
                unsafe {
                    if IsWindowVisible(hwnd) != 0 {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                }
                Some(0)
            }
            WM_KEYDOWN if [0x09, 0x25, 0x26, 0x27, 0x28].contains(&w) => {
                let actions = self.actions();
                let focused = self
                    .focused
                    .get()
                    .and_then(|value| actions.iter().position(|a| *a == value));
                if !actions.is_empty() {
                    let next = match (focused, w) {
                        (Some(index), 0x25 | 0x26) => (index + actions.len() - 1) % actions.len(),
                        (Some(index), _) => (index + 1) % actions.len(),
                        _ => 0,
                    };
                    self.focused.set(Some(actions[next]));
                    self.redraw_panel();
                }
                Some(0)
            }
            WM_KEYDOWN if w == 0x0d || w == 0x20 => {
                if let Some(action) = self.focused.get() {
                    if w == 0x0d && self.key_switch(action) {
                        return Some(0);
                    }
                    self.run_action(action);
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = ((l as u16) as i16 as i32, ((l >> 16) as u16) as i16 as i32);
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                if let Some(action) = self.actions().into_iter().find(|action| {
                    let [left, top, right, bottom] = action.rect().map(|value| px(value, dpi));
                    x >= left && x < right && y >= top && y < bottom
                }) {
                    self.click_action(action, x, y);
                } else {
                    self.last_chip_click.set(None);
                }
                Some(0)
            }
            _ => None,
        }
    }

    pub(super) fn actions(&self) -> Vec<Action> {
        let mut actions = vec![Action::OpenAi, Action::LiteLlm];
        let phase = self.phase.load(SeqCst);
        if self.selected_loading().is_none() {
            actions.push(Action::Refresh);
        }
        if phase == 1 {
            actions.push(Action::Cancel);
        } else if self.error.borrow().is_some() || self.limits_error().is_some() {
            actions.push(Action::Error);
        }
        actions.push(Action::Menu);
        actions
    }

    pub(super) fn run_action(&self, action: Action) {
        if !self.actions().contains(&action) {
            return;
        }
        match action {
            Action::OpenAi => self.select_limits(true),
            Action::LiteLlm => self.select_limits(false),
            Action::Refresh => self.refresh(),
            Action::Menu => self.popup(),
            Action::Cancel => {
                if self.phase.compare_exchange(1, 2, SeqCst, SeqCst).is_ok() {
                    *self.status_text.borrow_mut() = tr!("cancelling.switch").into();
                }
            }
            Action::Error => {
                let details = self.error.borrow().clone().or_else(|| self.limits_error());
                if let Some(details) = details {
                    nwg::error_message(title(), &details);
                }
            }
        }
        self.redraw_panel();
    }
}
