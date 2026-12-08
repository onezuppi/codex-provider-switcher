use crate::{App, app::Message, codex, language::tr, litellm, nwg};
use std::{
    cell::{Cell, RefCell},
    thread,
    time::{Duration, Instant},
};

pub type Outcome<T> = Result<T, String>;

pub struct Snapshot<T> {
    pub value: RefCell<Option<T>>,
    pub error: RefCell<Option<String>>,
    pub loading: Cell<Option<Instant>>,
    pub next: Cell<Instant>,
}

impl<T> Default for Snapshot<T> {
    fn default() -> Self {
        Self {
            value: RefCell::new(None),
            error: RefCell::new(None),
            loading: Cell::new(None),
            next: Cell::new(Instant::now()),
        }
    }
}

impl<T> Snapshot<T> {
    pub fn finish(&self, result: Outcome<T>) {
        self.loading.set(None);
        self.next
            .set(Instant::now() + Duration::from_secs(if result.is_ok() { 600 } else { 60 }));
        *self.error.borrow_mut() = match result {
            Ok(value) => {
                self.value.replace(Some(value));
                None
            }
            Err(error) => Some(error),
        };
    }
}

impl App {
    pub fn refresh(&self) {
        let open = self.viewing_openai.get();
        let loading = if open {
            &self.account.loading
        } else {
            &self.quota.loading
        };
        if loading.get().is_some() {
            return;
        }
        loading.set(Some(Instant::now()));
        self.update_animation();
        self.redraw_panel();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = if open {
                Message::Account(codex::account_limits().map_err(|e| e.to_string()))
            } else {
                Message::Quota(litellm::Quota::read().map_err(|e| e.to_string()))
            };
            let _ = tx.send(result);
        });
    }

    pub fn select_limits(&self, openai: bool) {
        self.viewing_openai.set(openai);
        self.redraw_panel();
        self.refresh_if_due();
    }

    pub fn refresh_if_due(&self) {
        let next = if self.viewing_openai.get() {
            self.account.next.get()
        } else {
            self.quota.next.get()
        };
        if Instant::now() >= next {
            self.refresh();
        }
    }

    pub fn limits_error(&self) -> Option<String> {
        if self.viewing_openai.get() {
            self.account.error.borrow().clone()
        } else {
            self.quota.error.borrow().clone()
        }
    }

    pub fn selected_loading(&self) -> Option<Instant> {
        if self.viewing_openai.get() {
            self.account.loading.get()
        } else {
            self.quota.loading.get()
        }
    }

    pub fn open_limits(&self, openai: bool) {
        self.select_limits(openai);
        let details = if openai {
            self.account.value.borrow().as_ref().and_then(|account| {
                let codex::AccountLimits::Available { windows, .. } = account else {
                    return None;
                };
                Some(
                    windows
                        .iter()
                        .map(|w| {
                            tr!(
                                "limits.account.detail",
                                w.label,
                                w.remaining,
                                w.reset_text(chrono::Local::now())
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            })
        } else {
            self.quota
                .value
                .borrow()
                .as_ref()
                .map(|quota| quota.details.clone())
        };
        if let Some(details) = details.filter(|text| !text.is_empty()) {
            let caption = if openai {
                tr!("chatgpt.account.limits")
            } else {
                tr!("litellm.limits")
            };
            nwg::simple_message(caption, &details);
        } else {
            self.show_panel();
        }
    }

    pub fn update_animation(&self) {
        self.limit_motion.set(self.animate_activation(
            self.activation.get().is_some()
                || self.account.loading.get().is_some()
                || self.quota.loading.get().is_some(),
        ));
    }
}
