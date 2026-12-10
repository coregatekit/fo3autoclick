use std::ffi::c_void;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, IsWindow, PostMessageW, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetForegroundWindow, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE,
};

use crate::config::InputMode;

const MK_LBUTTON_FLAG: usize = 0x0001;
const CLICK_HOLD_MS: u64 = 40;

pub fn pack_lparam(x: i32, y: i32) -> isize {
    let lo = (x as u16) as isize;
    let hi = (y as u16) as isize;
    (hi << 16) | lo
}

fn ensure_foreground_active(set_ok: bool, is_foreground: bool) -> Result<(), String> {
    if !set_ok || !is_foreground {
        return Err(
            "ไม่สามารถดึงหน้าต่างเกมขึ้นมาด้านหน้าได้ (ยกเลิกการส่ง SendInput เพื่อป้องกันคลิกผิดหน้าต่าง)"
                .to_string(),
        );
    }
    Ok(())
}

fn ensure_events_sent(sent: u32, expected: u32, stage: &str) -> Result<(), String> {
    if sent != expected {
        return Err(format!(
            "SendInput({stage}) sent {sent} of {expected} events"
        ));
    }
    Ok(())
}

fn format_post_message_error(stage: &str, win32_err: u32) -> String {
    if win32_err == ERROR_ACCESS_DENIED.0 {
        format!(
            "ส่งคลิก ({stage}) ถูกปฏิเสธสิทธิ์ (ERROR_ACCESS_DENIED) เนื่องจากเกมรันเป็น Administrator — กรุณารัน fo3autoclick แบบ Run as administrator"
        )
    } else {
        format!("PostMessageW({stage}) failed (Win32 error {win32_err})")
    }
}

pub fn send_click(hwnd_raw: isize, x: i32, y: i32, mode: InputMode) -> Result<(), String> {
    if hwnd_raw == 0 {
        return Err("Invalid window handle".to_string());
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if unsafe { !IsWindow(hwnd).as_bool() } {
        return Err("Target window no longer exists".to_string());
    }

    match mode {
        InputMode::BackgroundPostMessage => send_background_click(hwnd, x, y),
        InputMode::ForegroundSendInput => send_foreground_click(hwnd, x, y),
    }
}

fn send_background_click(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    let lparam = LPARAM(pack_lparam(x, y));
    unsafe {
        if PostMessageW(hwnd, WM_MOUSEMOVE, WPARAM(0), lparam).is_err() {
            return Err(format_post_message_error("WM_MOUSEMOVE", GetLastError().0));
        }
        if PostMessageW(hwnd, WM_LBUTTONDOWN, WPARAM(MK_LBUTTON_FLAG), lparam).is_err() {
            return Err(format_post_message_error("WM_LBUTTONDOWN", GetLastError().0));
        }
    }
    thread::sleep(Duration::from_millis(CLICK_HOLD_MS));
    unsafe {
        if PostMessageW(hwnd, WM_LBUTTONUP, WPARAM(0), lparam).is_err() {
            return Err(format_post_message_error("WM_LBUTTONUP", GetLastError().0));
        }
    }
    Ok(())
}

fn send_foreground_click(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    let set_ok = unsafe { SetForegroundWindow(hwnd).as_bool() };
    thread::sleep(Duration::from_millis(50));
    let is_fg = unsafe { GetForegroundWindow() == hwnd };
    ensure_foreground_active(set_ok, is_fg)?;

    let mut pt = POINT { x, y };
    if unsafe { !ClientToScreen(hwnd, &mut pt).as_bool() } {
        return Err("ClientToScreen failed".to_string());
    }

    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1);
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1);

    let abs_x = (((pt.x - vx) as f64 * 65535.0) / (vw - 1).max(1) as f64).round() as i32;
    let abs_y = (((pt.y - vy) as f64 * 65535.0) / (vh - 1).max(1) as f64).round() as i32;

    let move_input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: abs_x,
                dy: abs_y,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                ..Default::default()
            },
        },
    };
    let down_input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: MOUSEEVENTF_LEFTDOWN,
                ..Default::default()
            },
        },
    };
    let up_input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: MOUSEEVENTF_LEFTUP,
                ..Default::default()
            },
        },
    };

    let size = std::mem::size_of::<INPUT>() as i32;
    let sent_down = unsafe { SendInput(&[move_input, down_input], size) };
    ensure_events_sent(sent_down, 2, "move/down")?;
    thread::sleep(Duration::from_millis(CLICK_HOLD_MS));
    let sent_up = unsafe { SendInput(&[up_input], size) };
    ensure_events_sent(sent_up, 1, "up")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_lparam_encodes_x_low_word_and_y_high_word() {
        assert_eq!(
            pack_lparam(1222, 965),
            ((965isize & 0xFFFF) << 16) | (1222isize & 0xFFFF)
        );
        assert_eq!(pack_lparam(0, 0), 0);
        assert_eq!(pack_lparam(1920, 1080), (1080 << 16) | 1920);
    }

    #[test]
    fn validate_foreground_activation_rejects_unfocused_window_and_short_send() {
        assert!(ensure_foreground_active(false, true).is_err());
        assert!(ensure_foreground_active(true, false).is_err());
        assert!(ensure_foreground_active(true, true).is_ok());

        assert!(ensure_events_sent(0, 2, "move/down").is_err());
        assert!(ensure_events_sent(1, 2, "move/down").is_err());
        assert!(ensure_events_sent(2, 2, "move/down").is_ok());
    }

    #[test]
    fn format_post_message_error_explains_access_denied_in_thai() {
        let denied = format_post_message_error("WM_LBUTTONDOWN", 5);
        assert!(denied.contains("Administrator") || denied.contains("administrator"));
        assert!(denied.contains("ACCESS_DENIED"));

        let other = format_post_message_error("WM_LBUTTONDOWN", 1400);
        assert!(other.contains("WM_LBUTTONDOWN"));
        assert!(other.contains("1400"));
    }
}
