use super::*;
use render::{dp, render, Image, Palette};
use std::cell::Cell;
use view::View;
use windows::Win32::{
    Graphics::Gdi::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*},
};

mod render;
mod view;

/// 視窗使用系統的 STATIC 類別並整張貼圖，DLL 不註冊類別也不提供視窗程序，
/// 卸載後不會留下指向本模組的函式指標。
#[derive(Default)]
pub struct Popup {
    hwnd: Cell<HWND>,
    horizontal: Cell<bool>,
}

fn place(p: POINT, w: i32, h: i32, area: RECT, dpi: i32) -> (i32, i32) {
    let y = if p.y + h <= area.bottom {
        p.y
    } else {
        p.y - h - dp(28, dpi)
    };
    (
        p.x.clamp(area.left, (area.right - w).max(area.left)),
        y.clamp(area.top, (area.bottom - h).max(area.top)),
    )
}

pub(crate) unsafe fn fallback() -> POINT {
    let mut p = POINT::default();
    let hwnd = GetFocus();
    if !hwnd.is_invalid() && GetCaretPos(&mut p).is_ok() && ClientToScreen(hwnd, &mut p).as_bool() {
        p.y += dp(26, GetDpiForWindow(hwnd).max(96) as i32);
    } else {
        let _ = GetCursorPos(&mut p);
        p.y += 18;
    }
    p
}

/// 座標與視窗都落在宿主執行緒的 DPI 空間；宿主不支援多螢幕縮放時，由系統代為放大。
unsafe fn scale(monitor: HMONITOR) -> i32 {
    let (mut x, mut y) = (0, 0);
    let per_monitor = GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext())
        == DPI_AWARENESS_PER_MONITOR_AWARE;
    if !per_monitor || GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_err() {
        x = GetDpiForSystem();
    }
    x.clamp(96, 960) as i32
}

unsafe fn create() -> Result<HWND> {
    const SS_NOPREFIX: WINDOW_STYLE = WINDOW_STYLE(0x80);
    CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED,
        w!("STATIC"),
        w!(""),
        WS_POPUP | SS_NOPREFIX,
        0,
        0,
        1,
        1,
        None,
        None,
        None,
        None,
    )
}

unsafe fn present(hwnd: HWND, image: &Image, x: i32, y: i32) -> Result<()> {
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    };
    UpdateLayeredWindow(
        hwnd,
        None,
        Some(&POINT {
            x: x - image.card.left,
            y: y - image.card.top,
        }),
        Some(&image.size()),
        Some(image.dc()),
        Some(&POINT::default()),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    )
}

impl Popup {
    /// 一般選字與預測改為橫排，下次顯示時生效；話術固定直排。
    pub fn set_horizontal(&self, horizontal: bool) {
        self.horizontal.set(horizontal);
    }

    pub fn hide(&self) {
        let hwnd = self.hwnd.take();
        if !hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    pub fn show(&self, text: &str, at: Option<POINT>) {
        self.show_input(text, at, "");
    }

    pub fn show_input(&self, text: &str, at: Option<POINT>, width: &str) {
        let mut view = View::parse(text);
        if !view.is_empty() && !view.passive && view.hint.is_empty() {
            view.hint = width.to_owned();
        }
        if view.is_empty() || unsafe { self.update(text, &view, at) }.is_err() {
            self.hide();
        }
    }

    unsafe fn update(&self, text: &str, view: &View, at: Option<POINT>) -> Result<()> {
        let hwnd = self.prepare(text, view, at)?;
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }

    unsafe fn prepare(&self, text: &str, view: &View, at: Option<POINT>) -> Result<HWND> {
        let p = at.unwrap_or_else(|| fallback());
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let area = info.rcWork;
        let dpi = scale(monitor);
        let limit = SIZE {
            cx: area.right - area.left,
            cy: area.bottom - area.top,
        };
        let horizontal = self.horizontal.get();
        let image = render(view, horizontal, &Palette::system(), dpi, limit).ok_or(E_FAIL)?;
        let RECT {
            left,
            top,
            right,
            bottom,
        } = image.card;
        let (x, y) = place(p, right - left, bottom - top, area, dpi);

        if !IsWindow(Some(self.hwnd.get())).as_bool() {
            self.hwnd.set(create()?);
        }
        let hwnd = self.hwnd.get();
        let _ = SetWindowTextW(hwnd, &HSTRING::from(text));
        present(hwnd, &image, x, y)?;
        Ok(hwnd)
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.hide()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: RECT = RECT {
        left: -1920,
        right: 0,
        top: 0,
        bottom: 1080,
    };

    #[test]
    fn keeps_candidates_on_secondary_monitor() {
        let p = POINT { x: -10, y: 1070 };
        assert_eq!(place(p, 400, 300, SECOND, 96), (-400, 742));
        assert_eq!(place(p, 400, 300, SECOND, 192), (-400, 714));
    }

    #[test]
    fn stays_below_the_caret_when_there_is_room() {
        let p = POINT { x: -1900, y: 100 };
        assert_eq!(place(p, 400, 300, SECOND, 96), (-1900, 100));
        assert_eq!(place(p, 4000, 3000, SECOND, 96), (-1920, 0));
    }

    /// 視窗全程隱藏，只確認系統接受貼圖、樣式不搶焦點且會銷毀。
    #[test]
    fn hidden_window_accepts_the_image_and_is_destroyed() -> Result<()> {
        let _guard = render::tests::serial();
        unsafe {
            let popup = Popup::default();
            let text = "注音\n▶ 1. 住\n  2. 注";
            let at = Some(POINT { x: 100, y: 100 });
            let hwnd = popup.prepare(text, &View::parse(text), at)?;
            assert_eq!(popup.prepare(text, &View::parse(text), at)?, hwnd);
            assert!(!IsWindowVisible(hwnd).as_bool());
            let style = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
            assert!(style.contains(WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED));
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect)?;
            assert!(rect.right - rect.left > 100 && rect.bottom - rect.top > 60);
            let vertical = rect.bottom - rect.top;
            popup.set_horizontal(true);
            assert_eq!(popup.prepare(text, &View::parse(text), at)?, hwnd);
            GetWindowRect(hwnd, &mut rect)?;
            assert!(rect.bottom - rect.top < vertical);
            popup.show("", None);
            assert!(!IsWindow(Some(hwnd)).as_bool());
            Ok(())
        }
    }
}
