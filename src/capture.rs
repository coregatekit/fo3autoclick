use std::ffi::c_void;
use std::ptr;

use windows::Win32::Foundation::{BOOL, ERROR_ACCESS_DENIED, GetLastError, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DeleteDC,
    DeleteObject, DIB_RGB_COLORS, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
    SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible,
};

use crate::detector::RgbaFrame;
use crate::engine::CaptureOutcome;

const PW_CLIENTONLY_FLAG: u32 = 0x0000_0001;
const PW_RENDERFULLCONTENT_FLAG: u32 = 0x0000_0002;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
}

pub fn title_matches(title: &str, filter: &str) -> bool {
    let filter = filter.trim();
    if filter.is_empty() {
        return false;
    }
    title.to_lowercase().contains(&filter.to_lowercase())
}

pub fn should_match_window(window_pid: u32, current_pid: u32, title: &str, filter: &str) -> bool {
    window_pid != current_pid && title_matches(title, filter)
}

pub fn format_print_window_error(win32_err: u32) -> String {
    if win32_err == ERROR_ACCESS_DENIED.0 {
        "PrintWindow ถูกปฏิเสธสิทธิ์ (ERROR_ACCESS_DENIED) เนื่องจากเกมรันในโหมด Administrator — กรุณาปิดโปรแกรมแล้วคลิกขวาเลือก 'Run as administrator'".to_string()
    } else {
        format!("PrintWindow failed (Win32 error {win32_err})")
    }
}

struct EnumState {
    filter: String,
    current_pid: u32,
    found: Option<WindowInfo>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lparam.0 as *mut EnumState) };
    if unsafe { !IsWindowVisible(hwnd).as_bool() } {
        return BOOL(1);
    }

    let mut window_pid: u32 = 0;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
    }
    if window_pid == state.current_pid {
        return BOOL(1);
    }

    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return BOOL(1);
    }

    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if copied <= 0 {
        return BOOL(1);
    }

    let title = String::from_utf16_lossy(&buf[..copied as usize]);
    if !should_match_window(window_pid, state.current_pid, &title, &state.filter) {
        return BOOL(1);
    }

    let minimized = unsafe { IsIconic(hwnd).as_bool() };
    let mut rect = RECT::default();
    let (width, height) = if unsafe { GetClientRect(hwnd, &mut rect).is_ok() } {
        (
            (rect.right - rect.left).max(0) as u32,
            (rect.bottom - rect.top).max(0) as u32,
        )
    } else {
        (0, 0)
    };

    state.found = Some(WindowInfo {
        hwnd: hwnd.0 as isize,
        title,
        width,
        height,
        minimized,
    });
    BOOL(0)
}

pub fn find_game_window(title_substr: &str) -> Option<WindowInfo> {
    if title_substr.trim().is_empty() {
        return None;
    }
    let mut state = EnumState {
        filter: title_substr.trim().to_string(),
        current_pid: std::process::id(),
        found: None,
    };
    let lparam = LPARAM((&mut state as *mut EnumState) as isize);
    let _ = unsafe { EnumWindows(Some(enum_windows_proc), lparam) };
    state.found
}

struct WindowDcGuard {
    hwnd: HWND,
    hdc: HDC,
}

impl Drop for WindowDcGuard {
    fn drop(&mut self) {
        if !self.hdc.is_invalid() {
            unsafe {
                let _ = ReleaseDC(self.hwnd, self.hdc);
            }
        }
    }
}

struct MemDcGuard(HDC);

impl Drop for MemDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct BitmapGuard(HBITMAP);

impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

struct SelectedObjectGuard {
    hdc: HDC,
    prev: HGDIOBJ,
}

impl Drop for SelectedObjectGuard {
    fn drop(&mut self) {
        if !self.hdc.is_invalid() && !self.prev.is_invalid() {
            unsafe {
                let _ = SelectObject(self.hdc, self.prev);
            }
        }
    }
}

pub fn capture_client_frame(hwnd_raw: isize) -> CaptureOutcome {
    if hwnd_raw == 0 {
        return CaptureOutcome::WindowNotFound;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);

    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return CaptureOutcome::WindowNotFound;
        }
        if IsIconic(hwnd).as_bool() {
            return CaptureOutcome::WindowMinimized;
        }

        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_err() {
            return CaptureOutcome::CaptureFailed("GetClientRect failed".to_string());
        }
        let width = (rect.right - rect.left).max(0) as u32;
        let height = (rect.bottom - rect.top).max(0) as u32;
        if width == 0 || height == 0 {
            return CaptureOutcome::CaptureFailed("ขนาดหน้าต่างเกมเป็น 0x0".to_string());
        }

        let screen_dc = GetDC(hwnd);
        if screen_dc.is_invalid() {
            return CaptureOutcome::CaptureFailed("GetDC failed".to_string());
        }
        let _screen_dc_guard = WindowDcGuard {
            hwnd,
            hdc: screen_dc,
        };

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            return CaptureOutcome::CaptureFailed("CreateCompatibleDC failed".to_string());
        }
        let _mem_dc_guard = MemDcGuard(mem_dc);

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut c_void = ptr::null_mut();
        let bitmap = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
            Ok(bmp) if !bmp.is_invalid() && !bits_ptr.is_null() => bmp,
            _ => return CaptureOutcome::CaptureFailed("CreateDIBSection failed".to_string()),
        };
        let _bitmap_guard = BitmapGuard(bitmap);

        let prev_obj = SelectObject(mem_dc, HGDIOBJ(bitmap.0));
        if prev_obj.is_invalid() {
            return CaptureOutcome::CaptureFailed("SelectObject failed".to_string());
        }
        let _selected_guard = SelectedObjectGuard {
            hdc: mem_dc,
            prev: prev_obj,
        };

        let ok = PrintWindow(
            hwnd,
            mem_dc,
            PRINT_WINDOW_FLAGS(PW_CLIENTONLY_FLAG | PW_RENDERFULLCONTENT_FLAG),
        )
        .as_bool()
            || PrintWindow(hwnd, mem_dc, PRINT_WINDOW_FLAGS(PW_CLIENTONLY_FLAG)).as_bool();

        if !ok {
            let err = GetLastError().0;
            return CaptureOutcome::CaptureFailed(format_print_window_error(err));
        }

        let _ = GdiFlush();

        let pixel_count = (width as usize) * (height as usize);
        let bgra = std::slice::from_raw_parts(bits_ptr as *const u8, pixel_count * 4);
        let mut rgba = Vec::with_capacity(pixel_count * 4);
        for chunk in bgra.chunks_exact(4) {
            rgba.push(chunk[2]); // R
            rgba.push(chunk[1]); // G
            rgba.push(chunk[0]); // B
            rgba.push(255);      // A
        }

        let frame = RgbaFrame::new(width, height, rgba);
        if frame.is_all_black() {
            return CaptureOutcome::CaptureFailed(
                "จับภาพได้หน้าจอดำสนิท (กรุณาอย่าพับหน้าต่างเกมและใช้โหมด Windowed)".to_string(),
            );
        }

        CaptureOutcome::Frame(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_matches_is_case_insensitive_substring() {
        assert!(title_matches(
            "Project FIFA ONLINE 3 TH - Developed by SPEARHEAD",
            "project fifa online 3 th"
        ));
        assert!(title_matches("FIFA Online 3", "  fifa  "));
        assert!(!title_matches("Notepad", "FIFA"));
        assert!(!title_matches("FIFA Online 3", "   "));
    }

    #[test]
    fn find_game_window_returns_none_for_nonexistent_title() {
        let info = find_game_window("__FO3_NONEXISTENT_WINDOW_TITLE_987654321__");
        assert!(info.is_none());
    }

    #[test]
    fn should_match_window_excludes_current_process() {
        assert!(!should_match_window(1234, 1234, "FO3 League Autoclick", "FO3"));
        assert!(should_match_window(5678, 1234, "Project FIFA ONLINE 3 TH", "FIFA"));
        assert!(!should_match_window(5678, 1234, "Notepad", "FIFA"));
    }

    #[test]
    fn format_print_window_error_explains_access_denied_in_thai() {
        let denied = format_print_window_error(5);
        assert!(denied.contains("Administrator") || denied.contains("administrator"));
        assert!(denied.contains("ACCESS_DENIED"));

        let other = format_print_window_error(1400);
        assert!(other.contains("1400"));
    }
}
