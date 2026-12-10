use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::thread;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONEXCLAMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
};
use windows::core::PCWSTR;

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn trigger_alert(title: &str, message: &str, popup: bool, sound: bool) {
    if sound {
        unsafe {
            let _ = MessageBeep(MB_ICONEXCLAMATION);
        }
    }

    if popup {
        let title_owned = title.to_string();
        let message_owned = message.to_string();
        thread::spawn(move || {
            let title_w = to_wide_null(&title_owned);
            let msg_w = to_wide_null(&message_owned);
            unsafe {
                let _ = MessageBoxW(
                    HWND(std::ptr::null_mut()),
                    PCWSTR(msg_w.as_ptr()),
                    PCWSTR(title_w.as_ptr()),
                    MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
                );
            }
        });
    }
}
