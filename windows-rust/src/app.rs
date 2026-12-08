use crate::{codex, dialog, litellm, nwg, panel, title};
use crate::{
    language::tr,
    limits_view::{Outcome, Snapshot},
};
use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering::SeqCst},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    thread,
    time::Instant,
};

pub enum Message {
    Progress(String),
    ConfirmRestart(SyncSender<bool>),
    Switched(std::result::Result<String, String>),
    Quota(Outcome<litellm::Quota>),
    Account(Outcome<codex::AccountLimits>),
}

pub struct App {
    pub tray: RefCell<nwg::TrayNotification>,
    pub tray_registered: Cell<bool>,
    pub activation: Cell<Option<(&'static str, Instant, bool)>>,
    pub icon: nwg::Icon,
    pub window: nwg::Window,
    pub focused: Cell<Option<panel::Action>>,
    pub original_proc: Cell<isize>,
    pub _timer: nwg::AnimationTimer,
    pub phase: Arc<AtomicU8>,
    pub status_text: RefCell<String>,
    pub error: RefCell<Option<String>>,
    pub quota: Snapshot<litellm::Quota>,
    pub account: Snapshot<codex::AccountLimits>,
    pub viewing_openai: Cell<bool>,
    pub limit_motion: Cell<bool>,
    pub last_chip_click: Cell<Option<(panel::Action, Instant, i32, i32)>>,
    pub provider: RefCell<Option<String>>,
    pub tx: Sender<Message>,
    pub rx: Receiver<Message>,
}

impl App {
    fn register_tray(&self) {
        use windows_sys::Win32::{
            Foundation::RECT,
            UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect},
        };
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.window.handle.hwnd().unwrap().cast(),
            ..Default::default()
        };
        let mut tray = self.tray.borrow_mut();
        // Drop the old registration before the builder adds the same icon ID.
        *tray = nwg::TrayNotification::default();
        let added = nwg::TrayNotification::builder()
            .parent(&self.window)
            .icon(Some(&self.icon))
            .tip(Some(self.tray_tip()))
            .build(&mut tray);
        // NWG does not report whether Explorer accepted NIM_ADD.
        self.tray_registered.set(
            added.is_ok() && unsafe { Shell_NotifyIconGetRect(&id, &mut RECT::default()) >= 0 },
        );
    }

    pub fn tick(&self) {
        for message in self.rx.try_iter() {
            match message {
                Message::Progress(note) if self.phase.load(SeqCst) != 2 => {
                    *self.status_text.borrow_mut() = note
                }
                Message::Progress(_) => {}
                Message::ConfirmRestart(reply) => {
                    let approved = self.phase.load(SeqCst) == 1 && dialog::confirm_restart();
                    let _ = reply.send(approved);
                }
                Message::Switched(result) => {
                    self.phase.store(0, SeqCst);
                    self.activation.set(None);
                    self.update_animation();
                    match result {
                        Ok(status) => *self.status_text.borrow_mut() = status,
                        Err(error) => {
                            *self.status_text.borrow_mut() = error.clone();
                            *self.error.borrow_mut() = Some(error);
                        }
                    }
                }
                Message::Quota(result) => {
                    self.quota.finish(result);
                    self.update_animation();
                }
                Message::Account(result) => {
                    self.account.finish(result);
                    self.update_animation();
                }
            }
        }
        let provider = codex::provider().ok();
        if provider.is_some() && *self.provider.borrow() != provider {
            self.viewing_openai
                .set(provider.as_deref() == Some("openai"));
        }
        *self.provider.borrow_mut() = provider;
        self.refresh_if_due();
        if !self.tray_registered.get() {
            self.register_tray();
        }
        self.update_tip();
        self.redraw_panel();
    }

    pub fn switch(&self, target: &'static str) {
        let provider = self.provider.borrow();
        if provider.is_none() || self.phase.compare_exchange(0, 1, SeqCst, SeqCst).is_err() {
            return;
        }
        drop(provider);
        let motion = self.animate_activation(true);
        self.activation.set(Some((target, Instant::now(), motion)));
        self.redraw_panel();
        *self.status_text.borrow_mut() = tr!("checking.codex.settings").into();
        *self.error.borrow_mut() = None;
        self.update_tip();
        let phase = Arc::clone(&self.phase);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = codex::change(
                target,
                phase,
                |note| {
                    let _ = tx.send(Message::Progress(note));
                },
                || {
                    let (reply, received) = mpsc::sync_channel(1);
                    tx.send(Message::ConfirmRestart(reply)).is_ok()
                        && received.recv().unwrap_or(false)
                },
            );
            let _ = tx.send(Message::Switched(result.map_err(|error| error.to_string())));
        });
    }

    fn update_tip(&self) {
        if self.tray_registered.get() {
            self.tray.borrow().set_tip(self.tray_tip());
        }
    }

    fn tray_tip(&self) -> &'static str {
        let provider = self.provider.borrow();
        match provider.as_deref() {
            Some("openai") => "Codex: OpenAI",
            Some("litellm") => "Codex: LiteLLM",
            _ => title(),
        }
    }
}
