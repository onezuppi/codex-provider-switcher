use crate::{language::tr, title};
use std::ptr;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::WindowsAndMessaging::{
        CallNextHookEx, GetClassNameW, HCBT_ACTIVATE, ICON_BIG, ICON_SMALL, IDYES, IMAGE_ICON,
        LR_SHARED, LoadImageW, MB_DEFBUTTON2, MB_SETFOREGROUND, MB_TOPMOST, MB_USERICON, MB_YESNO,
        MSGBOXPARAMSW, MessageBoxIndirectW, SendMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
        WH_CBT, WM_SETICON,
    },
};

const APP_ICON: *const u16 = ptr::without_provenance(1);

pub fn confirm_restart() -> bool {
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let caption = wide(title());
    let prompt = wide(tr!("no.active.chats.force.quit.and.reopen"));
    unsafe {
        // The body icon does not set the icon for the dialog window.
        let hook = SetWindowsHookExW(
            WH_CBT,
            Some(set_dialog_icon),
            ptr::null_mut(),
            GetCurrentThreadId(),
        );
        let choice = MessageBoxIndirectW(&MSGBOXPARAMSW {
            cbSize: size_of::<MSGBOXPARAMSW>() as u32,
            hInstance: GetModuleHandleW(ptr::null()),
            lpszText: prompt.as_ptr(),
            lpszCaption: caption.as_ptr(),
            dwStyle: MB_YESNO | MB_USERICON | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST,
            lpszIcon: APP_ICON,
            ..Default::default()
        });
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        choice == IDYES
    }
}

unsafe extern "system" fn set_dialog_icon(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HCBT_ACTIVATE as i32 {
            let hwnd = w as HWND;
            let mut class = [0u16; 7];
            if GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) == 6
                && class == [b'#', b'3', b'2', b'7', b'7', b'0', 0].map(u16::from)
            {
                let module = GetModuleHandleW(ptr::null());
                for (slot, size) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
                    let icon = LoadImageW(module, APP_ICON, IMAGE_ICON, size, size, LR_SHARED);
                    if !icon.is_null() {
                        SendMessageW(hwnd, WM_SETICON, slot as WPARAM, icon as LPARAM);
                    }
                }
            }
        }
        CallNextHookEx(ptr::null_mut(), code, w, l)
    }
}
