use crate::language::tr;
use crate::{App, OPENAI, autostart, fast_models, litellm_label, nwg, title};
use std::{ptr, sync::atomic::Ordering::SeqCst};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    PostMessageW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_NULL,
};

impl App {
    pub fn popup(&self) {
        self.tick();
        let phase = self.phase.load(SeqCst);
        let provider = self.provider.borrow();
        let open = provider.as_deref() == Some("openai");
        let lite = provider.as_deref() == Some("litellm");
        let ready = phase == 0 && provider.is_some();
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let item = |id, label: &str, enabled, checked| {
            let label: Vec<_> = label
                .replace('&', "&&")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let flags = MF_STRING
                | if enabled { 0 } else { MF_GRAYED }
                | if checked { MF_CHECKED } else { 0 };
            unsafe {
                AppendMenuW(menu, flags, id, label.as_ptr());
            }
        };
        let line = |label: &str| item(0, label, false, false);
        let separator = || unsafe {
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        };

        item(1, OPENAI, ready && !open, open);
        item(2, litellm_label(), ready && !lite, lite);
        if lite {
            item(3, tr!("refresh.models"), ready, false);
        }
        let fast = fast_models::enabled();
        item(
            11,
            tr!("show.fast.models"),
            ready && fast.is_ok(),
            matches!(&fast, Ok(true)),
        );
        let status = self.status_text.borrow();
        if self.error.borrow().is_some() {
            item(4, tr!("switch.error.details"), true, false);
        } else if !status.is_empty() {
            line(&status);
        } else if provider.is_none() {
            line(tr!("codex.provider.unknown"));
        }
        if phase == 1 {
            item(5, tr!("cancel.switch"), true, false);
        }

        separator();
        item(7, tr!("chatgpt.account.limits"), true, false);
        item(9, tr!("litellm.limits"), true, false);
        separator();
        let startup = autostart::registered();
        item(
            10,
            tr!("start.when.i.sign.in.to.windows"),
            startup.is_ok(),
            matches!(&startup, Ok(true)),
        );
        item(8, tr!("quit"), phase == 0, false);
        drop(status);
        drop(provider);

        let hwnd = self.window.handle.hwnd().unwrap().cast();
        let (x, y) = nwg::GlobalCursor::position();
        let selected = unsafe {
            SetForegroundWindow(hwnd);
            let selected = TrackPopupMenu(
                menu,
                TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
                x,
                y,
                0,
                hwnd,
                ptr::null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            selected
        };
        if self.tray_registered.get() {
            self.tray.borrow().set_focus();
        }
        match selected {
            1 => self.switch("openai"),
            2 | 3 => self.switch("litellm"),
            4 => {
                let details = self.error.borrow().clone();
                if let Some(details) = details {
                    nwg::error_message(title(), &details);
                }
            }
            5 => {
                if self.phase.compare_exchange(1, 2, SeqCst, SeqCst).is_ok() {
                    *self.status_text.borrow_mut() = tr!("cancelling.switch").into();
                }
            }
            7 => self.open_limits(true),
            9 => self.open_limits(false),
            10 => {
                if let Err(error) =
                    startup.and_then(|registered| autostart::set_registered(!registered))
                {
                    let message = tr!("could.not.change.startup", error);
                    nwg::error_message(title(), &message);
                }
            }
            11 if self.phase.load(SeqCst) == 0 => {
                match fast.and_then(|enabled| fast_models::set_enabled(!enabled)) {
                    Ok(()) if lite => self.switch("litellm"),
                    Ok(()) => {}
                    Err(error) => {
                        nwg::error_message(title(), &tr!("could.not.save.fast.models", error));
                    }
                }
            }
            8 if self.phase.load(SeqCst) == 0 => nwg::stop_thread_dispatch(),
            _ => {}
        }
    }
}
