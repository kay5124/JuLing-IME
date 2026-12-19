use super::*;
use std::cell::Cell;
use windows::Win32::{
    Graphics::Gdi::*,
    UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*},
};

#[derive(Default)]
pub struct Popup {
    hwnd: Cell<HWND>,
    font: Cell<HFONT>,
}

fn place(p: POINT, w: i32, h: i32, area: RECT) -> (i32, i32) {
    let y = if p.y + h <= area.bottom {
        p.y
    } else {
        p.y - h - 28
    };
    (
        p.x.clamp(area.left, (area.right - w).max(area.left)),
        y.clamp(area.top, (area.bottom - h).max(area.top)),
    )
}

unsafe fn fallback() -> POINT {
    let mut p = POINT::default();
    let hwnd = GetFocus();
    if !hwnd.is_invalid() && GetCaretPos(&mut p).is_ok() && ClientToScreen(hwnd, &mut p).as_bool() {
        p.y += 26;
    } else {
        let _ = GetCursorPos(&mut p);
        p.y += 18;
    }
    p
}

impl Popup {
    pub fn hide(&self) {
        let hwnd = self.hwnd.take();
        unsafe {
            if !hwnd.is_invalid() {
                let _ = DestroyWindow(hwnd);
            }
            let font = self.font.take();
            if !font.is_invalid() {
                let _ = DeleteObject(font.into());
            }
        }
    }
    pub fn show(&self, text: &str, at: Option<POINT>) {
        unsafe {
            let mut hwnd = self.hwnd.get();
            if hwnd.is_invalid() {
                let Ok(created) = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
                    w!("STATIC"),
                    w!(""),
                    WS_POPUP | WS_BORDER | WINDOW_STYLE(0x80),
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                ) else {
                    return;
                };
                hwnd = created;
                self.hwnd.set(hwnd);
                let dpi = GetDpiForWindow(GetFocus()).max(96);
                let font = CreateFontW(
                    -((dpi * 18 / 96) as i32),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Microsoft JhengHei UI"),
                );
                self.font.set(font);
                SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
            }
            let p = at.unwrap_or_else(|| fallback());
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut monitor)
                .as_bool()
            {
                return;
            }
            let area = monitor.rcWork;
            let dc = GetDC(Some(hwnd));
            let old = SelectObject(dc, self.font.get().into());
            let mut display = String::new();
            let mut width = 0;
            let mut height = 0;
            for line in text.lines().take(14) {
                let line = format!("  {}  ", line.chars().take(96).collect::<String>());
                let mut size = SIZE::default();
                let _ =
                    GetTextExtentPoint32W(dc, &line.encode_utf16().collect::<Vec<_>>(), &mut size);
                width = width.max(size.cx);
                height += size.cy.max(20);
                if !display.is_empty() {
                    display.push_str("\r\n")
                }
                display.push_str(&line);
            }
            SelectObject(dc, old);
            ReleaseDC(Some(hwnd), dc);
            let w = (width + 16).max(136).min(area.right - area.left);
            let h = (height + 8).min(area.bottom - area.top);
            let (x, y) = place(p, w, h, area);
            let _ = SetWindowTextW(hwnd, &HSTRING::from(display));
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        self.hide()
    }
}

#[test]
fn keeps_candidates_on_secondary_monitor() {
    let area = RECT {
        left: -1920,
        right: 0,
        top: 0,
        bottom: 1080,
    };
    assert_eq!(
        place(POINT { x: -10, y: 1070 }, 400, 300, area),
        (-400, 742)
    );
}
