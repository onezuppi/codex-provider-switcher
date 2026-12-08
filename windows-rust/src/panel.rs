mod activation;
mod back_buffer;
mod canvas;
mod chips;
mod input;
mod quota;
mod view;

use crate::{App, nwg};
use std::{mem::size_of, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{
        Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
        Gdi::{
            GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint,
        },
    },
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            CallWindowProcW, DefWindowProcW, GWLP_USERDATA, GWLP_WNDPROC, GetWindowLongPtrW,
            GetWindowRect, HWND_TOPMOST, IsWindowVisible, SWP_SHOWWINDOW, SetForegroundWindow,
            SetWindowLongPtrW, SetWindowPos, WNDPROC,
        },
    },
};

pub unsafe fn bind(hwnd: HWND, app: *const App) -> i32 {
    // The UI owns the Rc through the message loop and restores the old procedure before dropping it.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app as isize);
        let original = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, panel_proc as *const () as isize);
        (*app).original_proc.set(original);
        i32::from(original != 0)
    }
}
pub unsafe fn unbind(hwnd: HWND, app: &App) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, app.original_proc.get());
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }
}
unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        let Some(app) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const App).as_ref() else {
            return DefWindowProcW(hwnd, msg, w, l);
        };
        match app.panel_event(hwnd, msg, w, l) {
            Some(result) => result,
            None => CallWindowProcW(
                std::mem::transmute::<isize, WNDPROC>(app.original_proc.get()),
                hwnd,
                msg,
                w,
                l,
            ),
        }
    }
}

const WIDTH: i32 = 328;
const HEIGHT: i32 = 302;
const FOOTER_INSET: i32 = 16;
const FOOTER_BUTTON_WIDTH: i32 = 105;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    OpenAi,
    LiteLlm,
    Refresh,
    Cancel,
    Error,
    Menu,
}

impl Action {
    fn rect(self) -> [i32; 4] {
        match self {
            Self::OpenAi => [16, 44, 160, 92],
            Self::LiteLlm => [168, 44, 312, 92],
            Self::Refresh => [FOOTER_INSET, 266, FOOTER_INSET + FOOTER_BUTTON_WIDTH, 296],
            Self::Cancel | Self::Error => [
                WIDTH - FOOTER_INSET - FOOTER_BUTTON_WIDTH,
                266,
                WIDTH - FOOTER_INSET,
                296,
            ],
            Self::Menu => [280, 6, 312, 38],
        }
    }
}

impl App {
    pub fn show_panel(&self) {
        self.tick();
        self.focused.set(None);
        let hwnd = self.window.handle.hwnd().unwrap().cast();
        let (x, y) = nwg::GlobalCursor::position();
        let point = POINT { x, y };
        unsafe {
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mut old = RECT::default();
            GetWindowRect(hwnd, &mut old);
            let work = if GetMonitorInfoW(monitor, &mut info) != 0 {
                info.rcWork
            } else {
                RECT {
                    left: old.left,
                    top: old.top,
                    right: old.left + 800,
                    bottom: old.top + 600,
                }
            };
            let mut dpi = 96;
            let mut vertical = 96;
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
            let scale = |value| px(value, dpi);
            let (width, height, gap) = (scale(WIDTH), scale(HEIGHT), scale(8));
            let left = (x - width + scale(24)).clamp(
                work.left + gap,
                (work.right - width - gap).max(work.left + gap),
            );
            let top = if y < work.top {
                work.top + gap
            } else {
                (y - height - gap).clamp(
                    work.top + gap,
                    (work.bottom - height - gap).max(work.top + gap),
                )
            };
            let corner = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&corner as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            SetWindowPos(hwnd, HWND_TOPMOST, left, top, width, height, SWP_SHOWWINDOW);
            SetForegroundWindow(hwnd);
        }
        self.redraw_panel();
    }

    pub fn redraw_panel(&self) {
        let hwnd = self.window.handle.hwnd().unwrap().cast();
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                InvalidateRect(hwnd, ptr::null(), 0);
            }
        }
    }
}

pub(super) fn px(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}
pub(super) const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}
