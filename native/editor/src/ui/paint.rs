//! 配色、字型與離屏畫布。所有顏色一律 0xRRGGBB。

use std::ffi::c_void;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        },
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// 左欄底色與右欄底色。
    pub pane: u32,
    pub back: u32,
    pub field: u32,
    pub text: u32,
    pub muted: u32,
    pub border: u32,
    /// 欄位下緣，與底色至少 3:1。
    pub edge: u32,
    pub accent: u32,
    pub fill: u32,
    pub fill_hot: u32,
    pub on_fill: u32,
    pub row: u32,
    pub row_hot: u32,
    pub on_row: u32,
    pub on_row_muted: u32,
    pub danger: u32,
    pub ok: u32,
    /// 下方提問與錯誤時的底色。
    pub ask: u32,
    pub alert: u32,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    pane: 0xf3efea,
    back: 0xfcfbfa,
    field: 0xfffefd,
    text: 0x211d19,
    muted: 0x645c54,
    border: 0xd6d0c9,
    edge: 0x8a8177,
    accent: 0x934600,
    fill: 0xf3b04a,
    fill_hot: 0xe9a136,
    on_fill: 0x241703,
    row: 0xfbdca6,
    row_hot: 0xe8e2da,
    on_row: 0x241703,
    on_row_muted: 0x5c4214,
    danger: 0xb3261e,
    ok: 0x1c6b3f,
    ask: 0xfdf0da,
    alert: 0xfcebe9,
};

pub const DARK: Palette = Palette {
    dark: true,
    pane: 0x1f1c1a,
    back: 0x292623,
    field: 0x34302c,
    text: 0xf3efea,
    muted: 0xbcb3a9,
    border: 0x4f4842,
    edge: 0x9b9188,
    accent: 0xf3b45f,
    fill: 0xefa945,
    fill_hot: 0xf8bd68,
    on_fill: 0x241703,
    row: 0x553d17,
    row_hot: 0x35302b,
    on_row: 0xfff3e0,
    on_row_muted: 0xe3cba3,
    danger: 0xffb4ab,
    ok: 0x86d6a6,
    ask: 0x3d301b,
    alert: 0x472622,
};

impl Palette {
    pub fn system() -> Self {
        if high_contrast() {
            Self::contrast()
        } else if prefers_dark() {
            DARK
        } else {
            LIGHT
        }
    }

    pub fn contrast() -> Self {
        let color = |index| swap(unsafe { GetSysColor(index) });
        let (back, text) = (color(COLOR_WINDOW), color(COLOR_WINDOWTEXT));
        let (select, on_select) = (color(COLOR_HIGHLIGHT), color(COLOR_HIGHLIGHTTEXT));
        Self {
            dark: false,
            pane: back,
            back,
            field: back,
            text,
            muted: text,
            border: text,
            edge: text,
            accent: select,
            fill: select,
            fill_hot: select,
            on_fill: on_select,
            row: select,
            row_hot: back,
            on_row: on_select,
            on_row_muted: on_select,
            danger: text,
            ok: text,
            ask: back,
            alert: back,
        }
    }
}

/// COLORREF 是 0xBBGGRR；來回都用同一個轉換。
fn swap(color: u32) -> u32 {
    (color & 0xff) << 16 | color & 0xff00 | (color >> 16) & 0xff
}

pub fn rgb(color: u32) -> COLORREF {
    COLORREF(swap(color))
}

fn high_contrast() -> bool {
    // 對應 Win32 HIGHCONTRASTW，避免為一個結構多開整組無障礙功能。
    #[repr(C)]
    struct HighContrast {
        size: u32,
        flags: u32,
        scheme: PWSTR,
    }
    const ON: u32 = 1;
    let mut info = HighContrast {
        size: size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: PWSTR::null(),
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.size,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && info.flags & ON != 0
}

fn prefers_dark() -> bool {
    link!("advapi32.dll" "system" fn RegGetValueW(key: isize, path: PCWSTR, name: PCWSTR, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> u32);
    const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const DWORD_ONLY: u32 = 0x10;
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            DWORD_ONLY,
            std::ptr::null_mut(),
            (&raw mut light).cast(),
            &mut size,
        )
    };
    status == 0 && light == 0
}

pub fn dp(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

pub struct Font(pub HFONT);

impl Font {
    fn new(size: i32, weight: i32, face: PCWSTR) -> Self {
        Self(unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                face,
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

pub struct Theme {
    pub palette: Palette,
    pub dpi: i32,
    pub heading: Font,
    pub strong: Font,
    pub body: Font,
    pub input: Font,
    pub small: Font,
    pub icon: Font,
}

impl Theme {
    pub fn new(palette: Palette, dpi: i32) -> Self {
        let font = |size, weight| Font::new(dp(size, dpi), weight, w!("Microsoft JhengHei UI"));
        Self {
            palette,
            dpi,
            heading: font(24, 700),
            strong: font(17, 700),
            body: font(16, 400),
            input: font(18, 400),
            small: font(15, 400),
            icon: Font::new(dp(16, dpi), 400, w!("Segoe MDL2 Assets")),
        }
    }
}

/// 32 位元離屏畫布；畫完再一次貼上，避免閃爍。
pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            SetBkMode(dc, TRANSPARENT);
            Some(Self {
                old: SelectObject(dc, bitmap.into()),
                dc,
                bitmap,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize)
        }
    }

    #[cfg(test)]
    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn fill(&mut self, area: RECT, color: u32) {
        self.round(area, 0, color);
    }

    /// 反鋸齒圓角矩形；只有四角逐點計算，其餘整段填滿。
    pub fn round(&mut self, area: RECT, radius: i32, color: u32) {
        let (width, height) = (self.width, self.height);
        let (left, right) = (area.left.max(0), area.right.min(width));
        if left >= right {
            return;
        }
        let pixels = self.pixels();
        for y in area.top.max(0)..area.bottom.min(height) {
            let row = &mut pixels[(y * width + left) as usize..(y * width + right) as usize];
            if y >= area.top + radius && y < area.bottom - radius {
                row.fill(color);
                continue;
            }
            for (x, pixel) in (left..right).zip(row) {
                *pixel = if x >= area.left + radius && x < area.right - radius {
                    color
                } else {
                    mix(*pixel, color, coverage(x, y, area, radius))
                };
            }
        }
    }

    /// 圓角外框：先鋪框色再鋪內裡。
    pub fn outline(&mut self, area: RECT, radius: i32, line: i32, color: u32, inner: u32) {
        self.round(area, radius, color);
        self.round(inset(area, line), (radius - line).max(0), inner);
    }

    pub fn text(
        &self,
        font: &Font,
        color: u32,
        text: &str,
        mut area: RECT,
        align: DRAW_TEXT_FORMAT,
    ) {
        if text.is_empty() || area.right <= area.left {
            return;
        }
        let mut text: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, font.0.into());
            SetTextColor(self.dc, rgb(color));
            DrawTextW(self.dc, &mut text, &mut area, align | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }

    pub fn blit(&self, target: HDC, x: i32, y: i32) {
        unsafe {
            let _ = BitBlt(
                target,
                x,
                y,
                self.width,
                self.height,
                Some(self.dc),
                0,
                0,
                SRCCOPY,
            );
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// 單行高度與文字尺寸；寬度為 0 表示不換行。
pub fn measure(font: &Font, text: &str, width: i32) -> SIZE {
    let mut area = RECT {
        right: width,
        ..Default::default()
    };
    let mut text: Vec<_> = text.encode_utf16().collect();
    if text.is_empty() {
        text.push(b' '.into());
    }
    let wrap = if width > 0 {
        DT_WORDBREAK | DT_EDITCONTROL
    } else {
        DT_SINGLELINE
    };
    unsafe {
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, font.0.into());
        DrawTextW(dc, &mut text, &mut area, DT_CALCRECT | DT_NOPREFIX | wrap);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
    }
    SIZE {
        cx: area.right,
        cy: area.bottom,
    }
}

pub fn inset(area: RECT, by: i32) -> RECT {
    RECT {
        left: area.left + by,
        top: area.top + by,
        right: area.right - by,
        bottom: area.bottom - by,
    }
}

fn coverage(x: i32, y: i32, area: RECT, radius: i32) -> f32 {
    if radius <= 0 {
        return 1.0;
    }
    let radius = radius as f32;
    let axis = |at: i32, low: i32, high: i32| {
        let half = (high - low) as f32 / 2.0;
        (at as f32 + 0.5 - low as f32 - half).abs() - half + radius
    };
    let dx = axis(x, area.left, area.right).max(0.0);
    let dy = axis(y, area.top, area.bottom).max(0.0);
    (0.5 + radius - dx.hypot(dy)).clamp(0.0, 1.0)
}

fn mix(under: u32, over: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let part = |color: u32| (color >> shift & 0xff) as f32;
        ((part(under) + (part(over) - part(under)) * amount).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}
