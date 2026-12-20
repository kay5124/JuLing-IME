use super::*;
use render::{dp, render, Image, Palette};
use std::cell::Cell;
use view::View;
use windows::Win32::{
    Graphics::Gdi::*,
    System::Threading::GetCurrentThreadId,
    UI::{HiDpi::*, WindowsAndMessaging::*},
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

/// 本執行緒的系統插入點下緣；`GetCaretPos` 沒有插入點時也會成功並回傳原點，不能用。
pub(crate) unsafe fn fallback() -> Option<POINT> {
    let thread = GetCurrentThreadId();
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    GetGUIThreadInfo(thread, &mut info).ok()?;
    let (hwnd, caret) = (info.hwndCaret, info.rcCaret);
    if hwnd.is_invalid()
        || GetWindowThreadProcessId(hwnd, None) != thread
        || caret.bottom <= caret.top
    {
        return None;
    }
    let mut p = POINT {
        x: caret.left,
        y: caret.bottom,
    };
    ClientToScreen(hwnd, &mut p).ok().ok()?;
    let inside = POINT { y: p.y - 1, ..p };
    if MonitorFromPoint(inside, MONITOR_DEFAULTTONULL).is_invalid() {
        return None;
    }
    p.y += dp(4, GetDpiForWindow(hwnd).max(96) as i32);
    Some(p)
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

unsafe fn create(at: POINT, size: SIZE) -> Result<HWND> {
    const SS_NOPREFIX: WINDOW_STYLE = WINDOW_STYLE(0x80);
    CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED,
        w!("STATIC"),
        w!(""),
        WS_POPUP | SS_NOPREFIX,
        at.x,
        at.y,
        size.cx,
        size.cy,
        None,
        None,
        None,
        None,
    )
}

unsafe fn present(hwnd: HWND, image: &Image, at: POINT) -> Result<()> {
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    };
    UpdateLayeredWindow(
        hwnd,
        None,
        Some(&at),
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

    /// `hint` 是輸入狀態全文，例如「半形 · 大寫」；`text` 留空時只顯示狀態。
    /// `at` 與系統插入點都沒有時不顯示，下次呼叫會重新定位。
    pub fn show_input(&self, text: &str, at: Option<POINT>, hint: &str) {
        let view = View::with_status(text, hint);
        let title = if text.is_empty() { hint } else { text };
        if view.is_empty() || unsafe { self.update(title, &view, at) }.is_err() {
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
        let p = at.or_else(|| fallback()).ok_or(E_FAIL)?;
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
        let origin = POINT {
            x: x - left,
            y: y - top,
        };

        if !IsWindow(Some(self.hwnd.get())).as_bool() {
            self.hwnd.set(create(origin, image.size())?);
        }
        let hwnd = self.hwnd.get();
        let _ = SetWindowTextW(hwnd, &HSTRING::from(text));
        present(hwnd, &image, origin)?;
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

    fn bounds(hwnd: HWND) -> RECT {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut rect) }.unwrap();
        rect
    }

    /// 在另一個桌面執行，視窗真的顯示也不會出現在使用者的畫面上。
    fn on_hidden_desktop(name: &str, test: fn()) {
        use windows::Win32::System::StationsAndDesktops::*;
        let name = HSTRING::from(format!("JuLingPopupTest-{name}-{}", std::process::id()));
        let thread = std::thread::spawn(move || unsafe {
            let access = 0x10000000;
            let flags = DESKTOP_CONTROL_FLAGS(0);
            let desk = CreateDesktopW(&name, None, None, flags, access, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let result = std::panic::catch_unwind(test);
            (desk.0 as usize, result)
        });
        let (desk, result) = thread.join().unwrap();
        unsafe { CloseDesktop(HDESK(desk as _)) }.unwrap();
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }

    #[test]
    fn window_starts_hidden_at_its_final_place() {
        for at in [POINT { x: 300, y: 200 }, POINT { x: -900, y: -40 }] {
            unsafe {
                let hwnd = create(at, SIZE { cx: 120, cy: 60 }).unwrap();
                let (rect, visible) = (bounds(hwnd), IsWindowVisible(hwnd).as_bool());
                DestroyWindow(hwnd).unwrap();
                assert!(!visible);
                assert_eq!((rect.left, rect.top), (at.x, at.y));
                assert_eq!((rect.right, rect.bottom), (at.x + 120, at.y + 60));
            }
        }
    }

    #[test]
    fn fallback_needs_a_real_caret_on_a_screen() {
        on_hidden_desktop("caret", || unsafe {
            let mut origin = POINT { x: 9, y: 9 };
            assert!(GetCaretPos(&mut origin).is_ok() && origin == POINT::default());
            assert!(fallback().is_none());
            let place = POINT { x: 240, y: 180 };
            let hwnd = create(place, SIZE { cx: 200, cy: 100 }).unwrap();
            assert!(fallback().is_none());
            CreateCaret(hwnd, None, 2, 20).unwrap();
            SetCaretPos(30, 40).unwrap();
            assert_eq!(fallback(), Some(POINT { x: 270, y: 244 }));
            SetCaretPos(-30_000, -30_000).unwrap();
            assert!(fallback().is_none());
            DestroyCaret().unwrap();
            assert!(fallback().is_none());
            DestroyWindow(hwnd).unwrap();
        });
    }

    #[test]
    fn popup_waits_for_a_position_and_hides_without_one() {
        let _guard = render::tests::serial();
        on_hidden_desktop("show", || unsafe {
            let popup = Popup::default();
            popup.show_input("ㄓ", None, "半形");
            assert!(popup.hwnd.get().is_invalid());

            let at = POINT { x: 320, y: 240 };
            for (text, hint) in [("", "半形 · 大寫"), ("ㄓ\n▶ 1. 之", "全形")] {
                popup.show_input(text, Some(at), hint);
                let hwnd = popup.hwnd.get();
                assert!(IsWindowVisible(hwnd).as_bool());
                let rect = bounds(hwnd);
                assert!(rect.left <= at.x && rect.right > at.x);
                assert!(rect.top <= at.y && rect.bottom > at.y);
                assert!(at.x - rect.left < 40 && at.y - rect.top < 40);
            }
            let hwnd = popup.hwnd.get();
            popup.show_input("ㄓ", None, "半形");
            assert!(!IsWindow(Some(hwnd)).as_bool());

            popup.show_input("ㄓ", Some(at), "半形");
            let hwnd = popup.hwnd.get();
            assert!(IsWindowVisible(hwnd).as_bool());
            popup.show_input("", Some(at), "");
            assert!(!IsWindow(Some(hwnd)).as_bool());
        });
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
