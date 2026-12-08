use super::{Desktop, activity::active_chats, desktop::Running, terminate::terminate};
use crate::language::tr;
use crate::{Result, fail};
use std::{
    sync::atomic::{AtomicU8, Ordering::SeqCst},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) enum CloseOutcome {
    NotRunning,
    Closed,
    Cancelled,
}

pub(super) fn close_when_idle(
    desktop: &Desktop,
    phase: &AtomicU8,
    progress: &impl Fn(String),
    confirm: &impl Fn() -> bool,
    recheck: &impl Fn() -> Result<()>,
    terminated_since: &mut Option<u64>,
) -> Result<CloseOutcome> {
    let (mut last, mut idle, mut failed, mut approved) = (0, 0, 0, None);
    loop {
        if phase.load(SeqCst) == 2 {
            return Ok(CloseOutcome::Cancelled);
        }
        let Some(app) = desktop.running()? else {
            return Ok(CloseOutcome::NotRunning);
        };
        if last != app.pid {
            last = app.pid;
            idle = 0;
            failed = 0;
        }
        let age = (SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64)
            .saturating_sub(app.started);
        if age < 5_000 {
            progress(tr!("waiting.for.codex.to.start").into());
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        let count = active_chats(app.started);
        if count != Some(0) {
            approved = None;
        }
        idle = if count == Some(0) { idle + 1 } else { 0 };
        failed = if count.is_none() { failed + 1 } else { 0 };
        if failed >= 10 {
            return fail(tr!("could.not.check.for.active.chats.codex"));
        }
        if idle >= 3 {
            if active_chats(app.started) != Some(0) {
                idle = 0;
                approved = None;
                continue;
            }
            let identity = (app.pid, app.started);
            if approved != Some(identity) {
                progress(tr!("waiting.for.restart.approval").into());
                if !confirm() {
                    return Ok(CloseOutcome::Cancelled);
                }
                approved = Some(identity);
                // Recheck the process and chat activity after the confirmation dialog.
                continue;
            }
            recheck()?;
            if active_chats(app.started) != Some(0) {
                approved = None;
                continue;
            }
            if phase.compare_exchange(1, 3, SeqCst, SeqCst).is_err() {
                return Ok(CloseOutcome::Cancelled);
            }
            progress(tr!("closing.codex").into());
            let cutoff = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
            if !terminate(&app)? {
                return fail(tr!("codex.did.not.exit.in.time.settings"));
            }
            *terminated_since = Some(cutoff);
            if desktop.running_since(cutoff)?.is_some() {
                return fail(tr!("codex.restarted.settings.were.not.changed"));
            }
            return Ok(CloseOutcome::Closed);
        }
        progress(match count {
            Some(n) if n > 0 => {
                tr!("waiting.for.active.chats.n", n)
            }
            _ => tr!("checking.active.chats").into(),
        });
        thread::sleep(Duration::from_secs(1));
    }
}

impl Running {
    pub(super) fn ready_since(&self, since: u64) -> Result<bool> {
        if self.started < since {
            return fail(tr!("codex.reopened.too.early"));
        }
        Ok(!self.window.is_null())
    }
}

#[cfg(test)]
#[test]
fn a_visible_window_started_before_config_commit_is_not_success() {
    let mut app = Running {
        pid: 1,
        started: 15,
        window: std::ptr::dangling_mut(),
    };
    assert!(app.ready_since(20).is_err());
    assert!(app.ready_since(15).unwrap());
    app.window = std::ptr::null_mut();
    assert!(!app.ready_since(15).unwrap());
}
