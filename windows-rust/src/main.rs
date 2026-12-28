#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod codex;
mod dialog;
mod fast_models;
mod language;
mod limits_view;
mod litellm;
mod panel;
mod tray_menu;

use app::App;
use language::tr;
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    env, fs, ptr,
    sync::{Arc, atomic::AtomicU8, mpsc},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, TranslateMessage, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    },
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(message.into().into())
}

fn title() -> &'static str {
    tr!("codex.switcher")
}
const OPENAI: &str = "OpenAI";
fn litellm_label() -> &'static str {
    "LiteLLM"
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [arg, output] = args.as_slice()
        && arg == "--check"
    {
        let result = (|| -> Result<String> {
            codex::inspect().map_err(|error| format!("Codex: {error}"))?;
            let quota = litellm::Quota::read()?;
            let count =
                codex::check_catalog().map_err(|error| tr!("litellm.catalog.error", error))?;
            Ok(tr!(
                "diagnostics.summary",
                quota.balance(),
                quota.reset_text(),
                count
            ))
        })();
        let ok = result.is_ok();
        let write = fs::write(output, result.unwrap_or_else(|error| error.to_string()));
        if !ok || write.is_err() {
            std::process::exit(1);
        }
        return;
    }
    if let Err(error) = start(
        args.first().and_then(|arg| match arg.to_str() {
            Some("--openai") => Some("openai"),
            Some("--litellm") => Some("litellm"),
            _ => None,
        }),
        args.first().is_some_and(|arg| arg == "--show"),
    ) {
        nwg::error_message(title(), &error.to_string());
    }
}

fn start(target: Option<&'static str>, show: bool) -> Result<()> {
    let name: Vec<_> = "Local\\CodexProviderSwitcherRust"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mutex = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
    if mutex.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let result = if exists {
        fail(tr!("switcher.is.already.running.open.it.from"))
    } else {
        ui(target, show)
    };
    unsafe {
        CloseHandle(mutex);
    }
    result
}

fn ui(target: Option<&'static str>, show: bool) -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    nwg::init()?;
    let mut icon = nwg::Icon::default();
    nwg::Icon::builder()
        .source_bin(Some(include_bytes!("../Codex.ico")))
        .size(Some((32, 32)))
        .build(&mut icon)?;
    let mut window = nwg::Window::default();
    nwg::Window::builder()
        .title(title())
        .flags(nwg::WindowFlags::POPUP)
        .ex_flags(WS_EX_TOOLWINDOW | WS_EX_TOPMOST)
        .build(&mut window)?;
    let mut timer = nwg::AnimationTimer::default();
    nwg::AnimationTimer::builder()
        .parent(&window)
        .interval(Duration::from_millis(500))
        .active(true)
        .build(&mut timer)?;
    let (tx, rx) = mpsc::channel();
    let initial_stamp = codex::config_stamp();
    let initial_provider = codex::provider().ok();
    let app = std::rc::Rc::new(App {
        tray: RefCell::new(nwg::TrayNotification::default()),
        tray_registered: Cell::new(false),
        activation: Cell::new(None),
        icon,
        window,
        focused: Cell::new(None),
        original_proc: Cell::new(0),
        _timer: timer,
        phase: Arc::new(AtomicU8::new(0)),
        status_text: RefCell::new(String::new()),
        error: RefCell::new(None),
        quota: Default::default(),
        account: Default::default(),
        viewing_openai: Cell::new(initial_provider.as_deref() == Some("openai")),
        last_chip_click: Cell::new(None),
        limit_motion: Cell::new(false),
        provider: RefCell::new(initial_provider),
        provider_stamp: Cell::new(Some(initial_stamp)),
        last_tip: Cell::new(None),
        tx,
        rx,
    });
    let hwnd = app.window.handle.hwnd().unwrap().cast();
    if unsafe { panel::bind(hwnd, std::rc::Rc::as_ptr(&app)) } == 0 {
        return fail(tr!("could.not.initialize.the.tray.panel"));
    }
    app.tick();
    if show {
        app.show_panel();
    }
    if let Some(target) = target {
        app.switch(target);
    }
    unsafe {
        // A custom panel handles its own keyboard navigation. IsDialogMessage would consume Esc and Tab.
        let mut message = MSG::default();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        panel::unbind(hwnd, &app);
    }
    Ok(())
}
