use std::ffi::c_void;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, IsWindow, PostMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetForegroundWindow, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE,
};

use crate::config::InputMode;

const MK_LBUTTON_FLAG: usize = 0x0001;
const CLICK_HOLD_MS: u64 = 40;

pub fn pack_lparam(x: i32, y: i32) -> isize {
    let lo = (x as u16) as isize;
    let hi = (y as u16) as isize;
    (hi << 16) | lo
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
        PostMessageW(hwnd, WM_MOUSEMOVE, WPARAM(0), lparam)
            .map_err(|e| format!("PostMessageW(WM_MOUSEMOVE) failed: {e}"))?;
        PostMessageW(hwnd, WM_LBUTTONDOWN, WPARAM(MK_LBUTTON_FLAG), lparam)
            .map_err(|e| format!("PostMessageW(WM_LBUTTONDOWN) failed: {e}"))?;
    }
    thread::sleep(Duration::from_millis(CLICK_HOLD_MS));
    unsafe {
        PostMessageW(hwnd, WM_LBUTTONUP, WPARAM(0), lparam)
            .map_err(|e| format!("PostMessageW(WM_LBUTTONUP) failed: {e}"))?;
    }
    Ok(())
}

fn send_foreground_click(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    thread::sleep(Duration::from_millis(50));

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
    if sent_down == 0 {
        return Err("SendInput(move/down) failed".to_string());
    }
    thread::sleep(Duration::from_millis(CLICK_HOLD_MS));
    let sent_up = unsafe { SendInput(&[up_input], size) };
    if sent_up == 0 {
        return Err("SendInput(up) failed".to_string());
    }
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
}
