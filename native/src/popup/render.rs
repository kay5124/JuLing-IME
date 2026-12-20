//! 候選窗離屏繪製：輸出預乘 alpha 的 32 位元點陣圖，不需要視窗。

use super::view::{Row, View, MAX_GROUPS};
use layout::Layout;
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

mod layout;

/// 顏色一律 0xRRGGBB。
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    back: u32,
    text: u32,
    muted: u32,
    accent: u32,
    border: u32,
    select: u32,
    on_select: u32,
    on_select_muted: u32,
    shadow: f32,
}

const LIGHT: Palette = Palette {
    back: 0xfcfbfa,
    text: 0x211d19,
    muted: 0x6b635b,
    accent: 0x934600,
    border: 0xd6d0c9,
    select: 0x9c4a00,
    on_select: 0xfffdfa,
    on_select_muted: 0xffe6cc,
    shadow: 0.20,
};

const DARK: Palette = Palette {
    back: 0x262320,
    text: 0xf3efea,
    muted: 0xb3aaa0,
    accent: 0xf3b45f,
    border: 0x4b453f,
    select: 0xefa945,
    on_select: 0x241703,
    on_select_muted: 0x4d3206,
    shadow: 0.46,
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

    fn contrast() -> Self {
        let color = |index| swap(unsafe { GetSysColor(index) });
        let text = color(COLOR_WINDOWTEXT);
        let on_select = color(COLOR_HIGHLIGHTTEXT);
        Self {
            back: color(COLOR_WINDOW),
            text,
            muted: text,
            accent: text,
            border: text,
            select: color(COLOR_HIGHLIGHT),
            on_select,
            on_select_muted: on_select,
            shadow: 0.0,
        }
    }
}

/// COLORREF 是 0xBBGGRR，與點陣圖相反；來回都用同一個轉換。
fn swap(color: u32) -> u32 {
    (color & 0xff) << 16 | color & 0xff00 | (color >> 16) & 0xff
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

struct Font(HFONT);

impl Font {
    fn new(size: i32, weight: i32, face: PCWSTR) -> Option<Self> {
        let font = unsafe {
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
        };
        (!font.is_invalid()).then_some(Self(font))
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

struct Fonts {
    main: Font,
    small: Font,
    digit: Font,
    /// 正黑體沒有 ⇥，指定字型以免交給系統替代。
    symbol: Font,
}

impl Fonts {
    fn new(dpi: i32) -> Option<Self> {
        Some(Self {
            main: Font::new(dp(18, dpi), 400, w!("Microsoft JhengHei UI"))?,
            small: Font::new(dp(14, dpi), 400, w!("Microsoft JhengHei UI"))?,
            digit: Font::new(dp(14, dpi), 600, w!("Segoe UI"))?,
            symbol: Font::new(dp(20, dpi), 400, w!("Segoe UI Symbol"))?,
        })
    }
}

/// 記憶體 DC；釋放時還原成建立時選入的物件。
struct Memory(HDC);

impl Memory {
    fn new() -> Option<Self> {
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return None;
        }
        unsafe { SetBkMode(dc, TRANSPARENT) };
        Some(Self(dc))
    }

    fn width(&self, font: &Font, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let text: Vec<_> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let old = SelectObject(self.0, font.0.into());
            let _ = GetTextExtentPoint32W(self.0, &text, &mut size);
            SelectObject(self.0, old);
        }
        size.cx
    }

    fn text(&self, font: &Font, color: u32, text: &str, mut at: RECT, align: DRAW_TEXT_FORMAT) {
        if text.is_empty() || at.right <= at.left {
            return;
        }
        let mut text: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.0, font.0.into());
            SetTextColor(self.0, COLORREF(swap(color)));
            DrawTextW(
                self.0,
                &mut text,
                &mut at,
                align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(self.0, old);
        }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

struct Canvas {
    memory: Memory,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    size: SIZE,
}

impl Canvas {
    fn new(memory: Memory, size: SIZE) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap =
            unsafe { CreateDIBSection(Some(memory.0), &info, DIB_RGB_COLORS, &mut bits, None, 0) }
                .ok()?;
        let old = unsafe { SelectObject(memory.0, bitmap.into()) };
        Some(Self {
            memory,
            bitmap,
            old,
            bits: bits.cast(),
            size,
        })
    }

    #[cfg(test)]
    fn pixels(&self) -> &[u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.size.cx * self.size.cy) as usize)
        }
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.size.cx * self.size.cy) as usize)
        }
    }

    /// 在不透明底色上畫反鋸齒圓角矩形。
    fn round(&mut self, area: RECT, radius: i32, color: u32) {
        let width = self.size.cx;
        let pixels = self.pixels_mut();
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let pixel = &mut pixels[(y * width + x) as usize];
                *pixel = mix(*pixel, color, coverage(x, y, area, radius));
            }
        }
    }

    /// GDI 文字不寫 alpha，最後統一依卡片外形補上圓角與陰影。
    fn finish(&mut self, card: RECT, radius: i32, dpi: i32, strength: f32) {
        let SIZE { cx, cy } = self.size;
        let drop = RECT {
            top: card.top + dp(SHADOW_DROP, dpi),
            bottom: card.bottom + dp(SHADOW_DROP, dpi),
            ..card
        };
        let blur = dp(SHADOW_BLUR, dpi) as f32;
        let pixels = self.pixels_mut();
        for y in 0..cy {
            for x in 0..cx {
                let pixel = &mut pixels[(y * cx + x) as usize];
                let cover = coverage(x, y, card, radius);
                if cover >= 1.0 {
                    *pixel |= 0xff00_0000;
                    continue;
                }
                let fade = (1.0 - distance(x, y, drop, radius).max(0.0) / blur).max(0.0);
                let alpha = cover + (1.0 - cover) * strength * fade * fade;
                let scale = |shift: u32| {
                    let channel = (*pixel >> shift & 0xff) as f32;
                    ((channel * cover).round() as u32) << shift
                };
                *pixel = ((alpha * 255.0).round() as u32) << 24 | scale(16) | scale(8) | scale(0);
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory.0, self.old);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

fn distance(x: i32, y: i32, area: RECT, radius: i32) -> f32 {
    let radius = radius as f32;
    let axis = |at: i32, low: i32, high: i32| {
        let half = (high - low) as f32 / 2.0;
        (at as f32 + 0.5 - low as f32 - half).abs() - half + radius
    };
    let (dx, dy) = (
        axis(x, area.left, area.right),
        axis(y, area.top, area.bottom),
    );
    if dx <= 0.0 || dy <= 0.0 {
        dx.max(dy) - radius
    } else {
        dx.hypot(dy) - radius
    }
}

fn coverage(x: i32, y: i32, area: RECT, radius: i32) -> f32 {
    (0.5 - distance(x, y, area, radius)).clamp(0.0, 1.0)
}

fn mix(under: u32, over: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let (a, b) = (
            (under >> shift & 0xff) as f32,
            (over >> shift & 0xff) as f32,
        );
        ((a + (b - a) * amount).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

pub fn dp(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

const PAD: i32 = 6;
const INSET: i32 = 10;
const GAP: i32 = 12;
const NUMBER: i32 = 22;
const LINE: i32 = 26;
/// 沒有組字時，頁碼與輸入狀態那一行只放小字。
const STATUS_LINE: i32 = 20;
/// 一列候選在文字行高以外的上下留白。
const ROW_PAD: i32 = 6;
const PASSIVE_PAD: i32 = 2;
/// 橫排時編號與候選字的間距。
const NUMBER_GAP: i32 = 6;
const MIN_DPI: i32 = 48;
const RULE: i32 = 9;
const RADIUS: i32 = 10;
const MIN_WIDTH: i32 = 168;
const MAX_WIDTH: i32 = 640;
const MAX_CODE: i32 = 140;
const MAX_TITLE: i32 = 200;
/// 並排時每欄至少容得下四個字，否則改放較少欄；本來就更短的欄不受限。
const MIN_GRID_TEXT: i32 = 72;
const MAX_HEAD_LINES: usize = 3;
const SHADOW_DROP: i32 = 4;
const SHADOW_BLUR: i32 = 14;

pub struct Image {
    canvas: Canvas,
    /// 卡片在點陣圖內的位置，外圍是陰影。
    pub card: RECT,
}

impl Image {
    pub fn dc(&self) -> HDC {
        self.canvas.memory.0
    }

    pub fn size(&self) -> SIZE {
        self.canvas.size
    }
}

pub fn render(
    view: &View,
    horizontal: bool,
    palette: &Palette,
    mut dpi: i32,
    limit: SIZE,
) -> Option<Image> {
    let memory = Memory::new()?;
    let mut max = dp(MAX_WIDTH, dpi).min(limit.cx);
    let mut groups = MAX_GROUPS;
    // 工作區裝不下時先放寬、再縮小，不切掉後面的候選；多組則先減少組數，保留反白那一組。
    loop {
        let fonts = Fonts::new(dpi)?;
        let layout = Layout::new(view, horizontal, &memory, &fonts, dpi, max, groups);
        let height = layout.size.cy;
        if layout.cramped && max < limit.cx {
            max = limit.cx;
            continue;
        }
        let fewer = layout.cramped && layout.groups > 1;
        if height <= limit.cy || (dpi <= MIN_DPI && !fewer) {
            return draw(view, &layout, memory, &fonts, palette, dpi);
        }
        if max < limit.cx {
            max = limit.cx;
        } else if fewer {
            groups = layout.groups - 1;
        } else {
            groups = MAX_GROUPS;
            // 縮小後折行也會變少，每次只縮一點以免縮過頭。
            dpi = (dpi * limit.cy / height)
                .max(dpi * 7 / 8)
                .clamp(MIN_DPI, dpi - 1);
        }
    }
}

fn draw(
    view: &View,
    layout: &Layout,
    memory: Memory,
    fonts: &Fonts,
    palette: &Palette,
    dpi: i32,
) -> Option<Image> {
    let d = |value| dp(value, dpi);

    let margin = if palette.shadow > 0.0 {
        d(SHADOW_DROP + SHADOW_BLUR)
    } else {
        0
    };
    let card = RECT {
        left: margin,
        top: margin,
        right: margin + layout.size.cx,
        bottom: margin + layout.size.cy,
    };
    let size = SIZE {
        cx: card.right + margin,
        cy: card.bottom + margin,
    };
    let mut canvas = Canvas::new(memory, size)?;
    let edge = d(1).max(1);
    canvas.pixels_mut().fill(palette.border);
    canvas.round(
        RECT {
            left: card.left + edge,
            top: card.top + edge,
            right: card.right - edge,
            bottom: card.bottom - edge,
        },
        d(RADIUS) - edge,
        palette.back,
    );

    let left = card.left + d(PAD + INSET);
    let right = card.right - d(PAD + INSET);
    let mut y = card.top + d(PAD);
    if !layout.head.is_empty() {
        for (index, line) in layout.head.iter().enumerate() {
            let at = RECT {
                left,
                top: y,
                right,
                bottom: y + layout.head_line,
            };
            let memory = &canvas.memory;
            memory.text(&fonts.main, palette.text, line, at, DT_LEFT);
            if index == 0 {
                let (color, align) = if !view.head.is_empty() {
                    (palette.muted, DT_RIGHT)
                } else if view.rows.is_empty() {
                    (palette.text, DT_LEFT)
                } else {
                    (palette.muted, DT_LEFT)
                };
                memory.text(&fonts.small, color, &layout.aside, at, align);
            }
            y = at.bottom;
        }
        if layout.rule > 0 {
            let top = y + (layout.rule - edge) / 2;
            canvas.round(
                RECT {
                    left,
                    top,
                    right,
                    bottom: top + edge,
                },
                0,
                palette.border,
            );
            y += layout.rule;
        }
    }
    if view.passive {
        let at = RECT {
            left,
            top: y,
            right,
            bottom: y + d(LINE + PASSIVE_PAD),
        };
        canvas
            .memory
            .text(&fonts.symbol, palette.muted, "⇥", at, DT_LEFT);
    }
    for item in &layout.items {
        let row = &view.rows[item.row];
        let band = RECT {
            left: card.left + d(PAD) + item.area.left,
            top: y + item.area.top,
            right: card.left + d(PAD) + item.area.right,
            bottom: y + item.area.bottom,
        };
        let (text, muted, accent) = if row.selected {
            canvas.round(band, d(6), palette.select);
            (
                palette.on_select,
                palette.on_select_muted,
                palette.on_select_muted,
            )
        } else {
            (palette.text, palette.muted, palette.accent)
        };
        let memory = &canvas.memory;
        let left = band.left + d(INSET);
        let right = (band.right - d(INSET)).min(right);
        let pad = band.bottom - band.top - item.lines.len() as i32 * d(LINE);
        let cell = |line: usize, from: i32, width: i32| {
            let top = band.top + pad / 2 + line as i32 * d(LINE);
            RECT {
                left: from,
                top,
                right: (from + width).min(right),
                bottom: top + d(LINE),
            }
        };
        let code_x = left + layout.number;
        let title_x = code_x + layout.code;
        let preview_x = title_x + layout.title + d(GAP);
        // 沒有預覽欄時，候選字可用到右緣。
        let title_w = if layout.preview > 0 {
            layout.title
        } else {
            right - title_x
        };
        memory.text(
            &fonts.digit,
            muted,
            &row.number,
            cell(0, left, layout.number),
            DT_LEFT,
        );
        memory.text(
            &fonts.small,
            accent,
            &row.code,
            cell(0, code_x, layout.code - d(GAP)),
            DT_LEFT,
        );
        for (index, line) in item.lines.iter().enumerate() {
            let at = cell(index, title_x, title_w);
            memory.text(&fonts.main, text, line, at, DT_LEFT);
        }
        memory.text(
            &fonts.small,
            muted,
            &row.preview,
            cell(0, preview_x, right - preview_x),
            DT_LEFT,
        );
    }
    y += layout.rows_height;
    for line in &layout.note {
        let at = RECT {
            left,
            top: y,
            right,
            bottom: y + d(LINE),
        };
        canvas
            .memory
            .text(&fonts.small, palette.accent, line, at, DT_LEFT);
        y = at.bottom;
    }
    canvas.finish(card, d(RADIUS), dpi, palette.shadow);
    Some(Image { canvas, card })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::popup::view::tests::grid_text;
    use std::sync::{Mutex, MutexGuard};

    const WORDS: &str = "今天天氣很ㄏㄠˇ\n  1. 好\n▶ 2. 郝\n  3. 𡥆\n  4. 很好";
    const PHRASES: &str = "常用回覆　↑↓ 選擇　Enter 填入　Tab 注音  1/3\n▶ 1. hi · 問候  您好，很高興為您服務，請問有什麼需要協助的嗎？…\n  2. ship-late · 出貨延遲  不好意思讓您久等了 ↵ 商品預計明天寄出\n  3. bye · 結尾  謝謝您，祝您順心\n無法儲存簡繁設定";
    const PASSIVE: &str = "⇥ 妳好\n⇥ 你好嗎\n⇥ 你好厲害";
    const SCREEN: SIZE = SIZE { cx: 1920, cy: 1040 };

    /// GDI 物件數是整個行程共用，繪圖測試逐一執行才量得準。
    pub fn serial() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn image(text: &str, palette: &Palette, dpi: i32, limit: SIZE) -> Image {
        arranged(text, false, palette, dpi, limit)
    }

    fn arranged(text: &str, horizontal: bool, palette: &Palette, dpi: i32, limit: SIZE) -> Image {
        render(&View::parse(text), horizontal, palette, dpi, limit).expect("offscreen render")
    }

    fn layout(text: &str, horizontal: bool, dpi: i32, max: i32) -> Layout {
        let (memory, fonts) = (Memory::new().unwrap(), Fonts::new(dpi).unwrap());
        let view = View::parse(text);
        Layout::new(&view, horizontal, &memory, &fonts, dpi, max, MAX_GROUPS)
    }

    fn has_color(image: &Image, color: u32) -> bool {
        let mut pixels = image.canvas.pixels().iter();
        pixels.any(|pixel| pixel & 0xff_ffff == color)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let light = |color: u32| {
            let channel = |shift: u32| {
                let c = (color >> shift & 0xff) as f64 / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_color_is_readable() {
        for p in [LIGHT, DARK] {
            for (text, back) in [
                (p.text, p.back),
                (p.muted, p.back),
                (p.accent, p.back),
                (p.on_select, p.select),
                (p.on_select_muted, p.select),
            ] {
                assert!(contrast(text, back) >= 4.5, "{text:06x} on {back:06x}");
            }
            assert!(
                contrast(p.select, p.back) >= 3.0,
                "selection must stand out"
            );
        }
    }

    #[test]
    fn card_is_opaque_with_transparent_rounded_corners() {
        let _guard = serial();
        for palette in [LIGHT, DARK] {
            for dpi in [96, 120, 144, 192, 288] {
                let image = image(WORDS, &palette, dpi, SCREEN);
                let (size, card, pixels) = (image.size(), image.card, image.canvas.pixels());
                let at = |x: i32, y: i32| pixels[(y * size.cx + x) as usize];
                assert_eq!(at(0, 0), 0);
                assert!(at(card.left, card.top) >> 24 < 128);
                assert_eq!(at(size.cx / 2, (card.top + card.bottom) / 2) >> 24, 255);
                for &pixel in pixels {
                    let alpha = pixel >> 24;
                    assert!([16, 8, 0].iter().all(|s| pixel >> s & 0xff <= alpha));
                }
            }
        }
    }

    #[test]
    fn only_the_selected_row_is_filled_edge_to_edge() {
        let _guard = serial();
        for palette in [LIGHT, DARK] {
            for dpi in [96, 144, 192] {
                let d = |v| dp(v, dpi);
                let image = image(WORDS, &palette, dpi, SCREEN);
                let (width, card, pixels) = (image.size().cx, image.card, image.canvas.pixels());
                let first = card.top + d(PAD) + d(LINE) + d(RULE);
                for row in 0..4 {
                    let height = d(LINE) + d(ROW_PAD);
                    let y = first + row * height + height / 2;
                    let expected = if row == 1 {
                        palette.select
                    } else {
                        palette.back
                    };
                    for x in [card.left + d(PAD) + 1, card.right - d(PAD) - 2] {
                        let found = pixels[(y * width + x) as usize] & 0xff_ffff;
                        assert_eq!(found, expected, "row {row} x {x} dpi {dpi}");
                    }
                }
            }
        }
    }

    #[test]
    fn text_reaches_the_bitmap() {
        let _guard = serial();
        for palette in [LIGHT, DARK] {
            let full = image(WORDS, &palette, 96, SCREEN);
            let ink = |image: &Image| {
                let width = image.size().cx;
                let card = image.card;
                (card.top + 8..card.top + 30)
                    .flat_map(|y| (card.left + 16..card.right - 16).map(move |x| (x, y)))
                    .filter(|(x, y)| {
                        image.canvas.pixels()[(y * width + x) as usize] & 0xff_ffff != palette.back
                    })
                    .count()
            };
            assert!(ink(&full) > 100);
            assert_eq!(ink(&image("\n▶ 1. 好", &palette, 96, SCREEN)).min(1), 1);
        }
    }

    #[test]
    fn long_content_stays_inside_the_work_area() {
        let _guard = serial();
        let long = "長".repeat(96);
        let mut text = long.clone();
        for i in 1..=9 {
            text.push_str(&format!("\n  {i}. {long}"));
        }
        text.push_str("\n提示");
        for (dpi, limit) in [
            (96, SCREEN),
            (288, SCREEN),
            (192, SIZE { cx: 800, cy: 600 }),
            (480, SIZE { cx: 640, cy: 480 }),
        ] {
            let passive = format!("⇥ {long}\n").repeat(9);
            for text in [&text, &passive] {
                for horizontal in [false, true] {
                    let image = arranged(text, horizontal, &LIGHT, dpi, limit);
                    assert!(image.card.right - image.card.left <= limit.cx);
                    assert!(image.card.bottom - image.card.top <= limit.cy);
                }
            }
        }
    }

    #[test]
    fn long_composition_wraps_and_keeps_the_newest_characters() {
        let _guard = serial();
        let (memory, fonts) = (Memory::new().unwrap(), Fonts::new(96).unwrap());
        let text = format!("{}尾", "長".repeat(200));
        let lines = layout::wrap_head(&memory, &fonts.main, &text, 300);
        assert_eq!(lines.len(), MAX_HEAD_LINES);
        assert!(lines[0].starts_with('…'));
        assert!(lines[2].ends_with('尾'));
        assert!(lines.iter().all(|l| memory.width(&fonts.main, l) <= 300));
    }

    #[test]
    fn passive_list_is_small_and_marks_only_the_first_row() {
        let _guard = serial();
        for palette in [LIGHT, DARK] {
            for dpi in [96, 144, 192] {
                let d = |v| dp(v, dpi);
                let image = image(PASSIVE, &palette, dpi, SCREEN);
                let (width, card, pixels) = (image.size().cx, image.card, image.canvas.pixels());
                assert!(card.right - card.left < d(MIN_WIDTH));
                assert!(!has_color(&image, palette.select));
                for row in 0..3 {
                    let top = card.top + d(PAD) + row * (d(LINE) + d(PASSIVE_PAD));
                    let left = card.left + d(PAD + INSET);
                    let marked = (top..top + d(LINE))
                        .flat_map(|y| (left..left + d(NUMBER - 4)).map(move |x| (x, y)))
                        .any(|(x, y)| pixels[(y * width + x) as usize] & 0xff_ffff != palette.back);
                    assert_eq!(marked, row == 0, "row {row} dpi {dpi}");
                }
            }
        }
    }

    #[test]
    fn horizontal_candidates_share_a_line_then_wrap() {
        let _guard = serial();
        for text in [WORDS, PASSIVE] {
            let wide = layout(text, true, 96, 640).items;
            assert!(wide.iter().all(|item| item.area.top == 0));
            assert!(wide
                .windows(2)
                .all(|pair| pair[0].area.right <= pair[1].area.left));
            let narrow = layout(text, true, 96, 160).items;
            assert!(narrow.last().unwrap().area.top > 0);
            assert!(narrow.iter().all(|i| i.area.right <= 160 - 2 * PAD));
            let vertical = layout(text, false, 96, 640).items;
            assert!(vertical
                .windows(2)
                .all(|pair| pair[0].area.bottom == pair[1].area.top));
        }
        assert!(has_color(
            &arranged(WORDS, true, &DARK, 96, SCREEN),
            DARK.select
        ));
    }

    fn with_status(text: &str, status: &str, palette: &Palette, dpi: i32) -> Image {
        render(
            &View::with_status(text, status),
            false,
            palette,
            dpi,
            SCREEN,
        )
        .unwrap()
    }

    /// 文字墨跡離卡片邊緣的距離：左、上、右、下。
    fn blank(image: &Image, palette: &Palette, dpi: i32) -> [i32; 4] {
        let (card, width, edge) = (image.card, image.size().cx, dp(4, dpi));
        let (mut left, mut top) = (card.right, card.bottom);
        let (mut right, mut bottom) = (card.left, card.top);
        for y in card.top + edge..card.bottom - edge {
            for x in card.left + edge..card.right - edge {
                let pixel = image.canvas.pixels()[(y * width + x) as usize] & 0xff_ffff;
                if pixel != palette.back {
                    (left, top) = (left.min(x), top.min(y));
                    (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
                }
            }
        }
        [
            left - card.left,
            top - card.top,
            card.right - right,
            card.bottom - bottom,
        ]
    }

    #[test]
    fn status_alone_is_a_snug_readable_label() {
        let _guard = serial();
        for palette in [LIGHT, DARK, Palette::contrast()] {
            for dpi in [96, 120, 144, 192, 288, 480] {
                let widths = ["半形", "全形 · 大寫", "半形 · 大寫關閉"].map(|status| {
                    let image = with_status("", status, &palette, dpi);
                    let card = image.card;
                    assert_eq!(card.bottom - card.top, 2 * dp(PAD, dpi) + dp(20, dpi));
                    let blank = blank(&image, &palette, dpi);
                    assert!(
                        blank.iter().all(|&gap| gap <= dp(20, dpi)),
                        "{status} {dpi}: {blank:?}"
                    );
                    assert!(has_color(&image, palette.text));
                    card.right - card.left
                });
                assert!(widths[0] < widths[1] && widths[1] < widths[2]);
                assert!(widths[2] < dp(MIN_WIDTH, dpi));
            }
        }
    }

    #[test]
    fn status_adds_one_line_without_moving_the_candidates() {
        let _guard = serial();
        for dpi in [96, 144, 192, 288] {
            for (text, extra) in [
                (PASSIVE, STATUS_LINE),
                ("▶ 1. 好\n  2. 郝", STATUS_LINE),
                (WORDS, 0),
                ("ㄓ", 0),
                (PHRASES, 0),
            ] {
                let height = |image: &Image| image.card.bottom - image.card.top;
                let plain = image(text, &LIGHT, dpi, SCREEN);
                let labelled = with_status(text, "半形 · 大寫", &LIGHT, dpi);
                assert_eq!(height(&labelled), height(&plain) + dp(extra, dpi));
            }
            let plain = image(PHRASES, &LIGHT, dpi, SCREEN);
            let labelled = with_status(PHRASES, "半形 · 大寫", &LIGHT, dpi);
            assert!(plain.canvas.pixels() == labelled.canvas.pixels());
        }
    }

    /// 反白列在點陣圖中的外框。
    fn selection(image: &Image, palette: &Palette) -> Option<RECT> {
        let mut found: Option<RECT> = None;
        for (index, pixel) in image.canvas.pixels().iter().enumerate() {
            if pixel & 0xff_ffff == palette.select {
                let (x, y) = (
                    index as i32 % image.size().cx,
                    index as i32 / image.size().cx,
                );
                let area = found.get_or_insert(RECT {
                    left: x,
                    top: y,
                    right: x + 1,
                    bottom: y + 1,
                });
                area.left = area.left.min(x);
                area.right = area.right.max(x + 1);
                area.bottom = y + 1;
            }
        }
        found
    }

    #[test]
    fn grid_flows_down_then_right_in_aligned_columns() {
        let _guard = serial();
        for dpi in [96, 144, 192, 288] {
            for (count, columns) in [(1, 1), (9, 1), (10, 2), (18, 2), (20, 3), (27, 3)] {
                let max = dp(MAX_WIDTH, dpi);
                let layout = layout(&grid_text("今天ㄊ", count, 0), false, dpi, max);
                let areas: Vec<_> = layout.items.iter().map(|item| item.area).collect();
                assert_eq!(areas.len(), count);
                for (index, area) in areas.iter().enumerate() {
                    let (column, row) = (index / 9, index % 9);
                    assert_eq!(area.left, areas[column * 9].left);
                    assert_eq!(area.right, areas[column * 9].right);
                    assert_eq!((area.top, area.bottom), (areas[row].top, areas[row].bottom));
                    assert!(column == 0 || area.left >= areas[index - 9].right);
                    assert!(row == 0 || area.top == areas[index - 1].bottom);
                }
                assert_eq!(areas[0].left, 0);
                let right = layout.size.cx - 2 * dp(PAD, dpi);
                assert_eq!(areas[(columns - 1) * 9].right, right);
            }
        }
    }

    #[test]
    fn horizontal_grid_flows_right_then_down_in_aligned_rows() {
        let _guard = serial();
        for dpi in [96, 144, 192, 288] {
            for count in [1, 9, 10, 18, 20, 27] {
                let max = dp(MAX_WIDTH, dpi);
                let single_characters = (0..count)
                    .rev()
                    .fold(grid_text("今天ㄊ", count, 0), |text, index| {
                        text.replace(&format!("字{index}"), "字")
                    });
                let layout = layout(&single_characters, true, dpi, max);
                let areas: Vec<_> = layout.items.iter().map(|item| item.area).collect();
                assert_eq!(areas.len(), count);
                for (index, area) in areas.iter().enumerate() {
                    let (row, column) = (index / 9, index % 9);
                    assert_eq!(layout.items[index].row, index);
                    assert_eq!(layout.items[index].lines.len(), 1);
                    assert_eq!(
                        (area.left, area.right),
                        (areas[column].left, areas[column].right)
                    );
                    let height = dp(LINE, dpi) + dp(ROW_PAD, dpi);
                    assert_eq!(area.top, row as i32 * height);
                    assert!(column == 0 || area.left == areas[index - 1].right);
                }
                assert_eq!(areas[0].left, 0);
                assert!(layout.size.cx <= max);
            }
        }
    }

    #[test]
    fn grid_draws_numbers_only_in_the_selected_group() {
        let _guard = serial();
        for (palette, horizontal) in [(LIGHT, false), (DARK, false), (LIGHT, true), (DARK, true)] {
            for dpi in [96, 144, 192] {
                for selected in [2, 13, 26] {
                    let text = grid_text("今天ㄊ", 27, selected);
                    let d = |v| dp(v, dpi);
                    let max = if horizontal { SCREEN.cx } else { d(MAX_WIDTH) };
                    let layout = layout(&text, horizontal, dpi, max);
                    let (areas, number) = (&layout.items, layout.number);
                    let image = arranged(&text, horizontal, &palette, dpi, SCREEN);
                    let (width, card) = (image.size().cx, image.card);
                    let first = card.top + d(PAD) + d(LINE) + d(RULE);
                    let ink = |area: RECT, from: i32, to: i32| {
                        let left = card.left + d(PAD) + area.left;
                        let y = first + area.top + d(ROW_PAD)..first + area.bottom - d(ROW_PAD);
                        let pixels = image.canvas.pixels();
                        let corner = pixels[(y.start * width + left + d(2)) as usize];
                        y.flat_map(|y| (left + from..left + to).map(move |x| (x, y)))
                            .any(|(x, y)| pixels[(y * width + x) as usize] != corner)
                    };
                    for (index, item) in areas.iter().enumerate() {
                        let numbered = ink(item.area, d(INSET), d(INSET) + number - d(2));
                        assert_eq!(numbered, index / 9 == selected / 9, "{index} at {dpi}");
                        let title = d(INSET) + number;
                        assert!(ink(item.area, title, title + d(18)));
                    }
                    let band = selection(&image, &palette).unwrap();
                    let area = areas[selected].area;
                    let left = card.left + d(PAD);
                    let expected = RECT {
                        left: left + area.left,
                        top: first + area.top,
                        right: left + area.right,
                        bottom: first + area.bottom,
                    };
                    assert_eq!(band, expected);
                }
            }
        }
    }

    #[test]
    fn grid_never_moves_while_the_selection_changes_group() {
        let _guard = serial();
        for (horizontal, max) in [(false, MAX_WIDTH), (true, MAX_WIDTH), (true, 360)] {
            for dpi in [96, 144, 288] {
                for word in ["字1\n", "很長的候選詞\n"] {
                    let last_group_has_one = 19;
                    let shape = |selected| {
                        let text = grid_text("今天ㄊ", last_group_has_one, selected);
                        let text = text.replace("字1\n", word);
                        let layout = layout(&text, horizontal, dpi, dp(max, dpi));
                        let areas: Vec<_> = layout.items.iter().map(|item| item.area).collect();
                        assert_eq!(areas.len(), last_group_has_one);
                        (areas, layout.number, layout.size)
                    };
                    for selected in [8, 10, 18] {
                        assert_eq!(shape(0), shape(selected));
                    }
                }
            }
        }
    }

    #[test]
    fn grid_selection_stays_visible_on_small_screens_and_with_long_words() {
        let _guard = serial();
        for (dpi, limit) in [
            (96, SCREEN),
            (288, SCREEN),
            (192, SIZE { cx: 800, cy: 600 }),
            (288, SIZE { cx: 360, cy: 900 }),
            (480, SIZE { cx: 640, cy: 480 }),
        ] {
            for length in [0, 4, 12, 90] {
                let long = "長".repeat(length) + "字";
                for (selected, horizontal) in [0, 8, 9, 17, 18, 26]
                    .iter()
                    .flat_map(|&selected| [(selected, false), (selected, true)])
                {
                    let text = grid_text("今天ㄊ", 27, selected).replace('字', &long) + "\n提示";
                    let image = arranged(&text, horizontal, &LIGHT, dpi, limit);
                    let card = image.card;
                    assert!(card.right - card.left <= limit.cx);
                    assert!(card.bottom - card.top <= limit.cy);
                    let band = selection(&image, &LIGHT).expect("selection is drawn");
                    assert!(band.left >= card.left && band.right <= card.right);
                    assert!(band.top >= card.top && band.bottom <= card.bottom);
                    assert!(has_color(&image, LIGHT.on_select));
                }
            }
        }
    }

    #[test]
    fn grid_uses_the_whole_screen_before_wrapping_a_word() {
        let _guard = serial();
        let text = grid_text("", 27, 0).replace('字', &"長".repeat(14));
        let image = image(&text, &LIGHT, 96, SCREEN);
        assert!(image.card.right - image.card.left > MAX_WIDTH);
        let height = 2 * PAD + 9 * (LINE + ROW_PAD);
        assert_eq!(image.card.bottom - image.card.top, height);
    }

    #[test]
    fn grid_without_room_for_every_column_keeps_the_selected_one() {
        let _guard = serial();
        for selected in [0, 12, 26] {
            let text = grid_text("", 27, selected).replace('字', "很長的候選詞");
            let items = layout(&text, false, 96, 168).items;
            let titles: String = items.iter().flat_map(|item| item.lines.clone()).collect();
            let first = selected / 9 * 9;
            let expected: String = (first..first + 9)
                .map(|index| format!("很長的候選詞{index}"))
                .collect();
            assert_eq!(titles, expected);
            assert!(items.iter().all(|item| item.area.right <= 168 - 2 * PAD));
        }
    }

    #[test]
    fn horizontal_grid_folds_each_group_when_nine_do_not_fit() {
        let _guard = serial();
        for (dpi, max, word) in [
            (96, 168, "很長的候選詞"),
            (96, 360, "候選"),
            (288, 1080, "字"),
            (288, 360, "字"),
        ] {
            let text = grid_text("", 27, 12).replace('字', word);
            let items = layout(&text, true, dpi, max).items;
            assert_eq!(items.len(), 27);
            for (index, item) in items.iter().enumerate() {
                assert_eq!(item.lines.concat(), format!("{word}{index}"));
                assert!(item.area.right <= max - 2 * dp(PAD, dpi));
                if index == 0 {
                    continue;
                }
                let before = items[index - 1].area;
                if item.area.left == 0 {
                    assert_eq!(item.area.top, before.bottom);
                } else {
                    assert!(index % 9 != 0, "每組從新的一行開始");
                    assert_eq!((item.area.left, item.area.top), (before.right, before.top));
                }
                if index >= 9 {
                    let above = items[index - 9].area;
                    assert_eq!((item.area.left, item.area.right), (above.left, above.right));
                }
            }
            assert!(items[8].area.top > 0);
        }
    }

    #[test]
    fn horizontal_grid_drops_other_groups_before_shrinking_the_selected_one() {
        let _guard = serial();
        let (dpi, limit) = (288, SIZE { cx: 480, cy: 900 });
        for selected in [0, 8, 12, 26] {
            let image = arranged(&grid_text("今", 27, selected), true, &LIGHT, dpi, limit);
            assert!(image.card.bottom - image.card.top <= limit.cy);
            let band = selection(&image, &LIGHT).expect("selection is drawn");
            assert_eq!(band.bottom - band.top, dp(LINE, dpi) + dp(ROW_PAD, dpi));
        }
        let (memory, fonts) = (Memory::new().unwrap(), Fonts::new(96).unwrap());
        for selected in [0, 12, 26] {
            let view = View::parse(&grid_text("", 27, selected));
            for groups in [1, 2] {
                let layout = Layout::new(&view, true, &memory, &fonts, 96, 640, groups);
                let rows: Vec<_> = layout.items.iter().map(|item| item.row).collect();
                let first = (selected / 9 + 1_usize).saturating_sub(groups) * 9;
                assert_eq!(rows, (first..first + groups * 9).collect::<Vec<_>>());
                assert_eq!(layout.items[0].area.top, 0);
            }
        }
    }

    #[test]
    fn phrases_stay_vertical() {
        let _guard = serial();
        let areas = |horizontal| -> Vec<RECT> {
            let items = layout(PHRASES, horizontal, 96, 640).items;
            items.iter().map(|item| item.area).collect()
        };
        assert_eq!(areas(true), areas(false));
        assert!(areas(true).windows(2).all(|pair| pair[0].top < pair[1].top));
    }

    #[test]
    fn long_candidates_wrap_without_losing_characters() {
        let _guard = serial();
        let long = "一二三四五六七八九十".repeat(5);
        for text in [format!("⇥ {long}\n⇥ 短"), format!("\n▶ 1. {long}\n  2. 短")] {
            for horizontal in [false, true] {
                for dpi in [96, 192, 288] {
                    let items = layout(&text, horizontal, dpi, 480).items;
                    assert!(items[0].lines.len() > 1);
                    assert_eq!(items[0].lines.concat(), long);
                    assert!(items[1].area.top >= items[0].area.bottom);
                    assert!(items[0].area.right <= 480 - 2 * dp(PAD, dpi));
                }
            }
        }
        let notice = layout("⇥ 好\n無法讀取自動選字設定", false, 288, 400).note;
        assert!(notice.len() > 1);
        assert_eq!(notice.concat(), "無法讀取自動選字設定");
    }

    #[test]
    fn repeated_rendering_releases_every_gdi_object() {
        let _guard = serial();
        link!("kernel32.dll" "system" fn GetCurrentProcess() -> HANDLE);
        link!("user32.dll" "system" fn GetGuiResources(process: HANDLE, flags: u32) -> u32);
        let count = || unsafe { GetGuiResources(GetCurrentProcess(), 0) };
        drop(image(PHRASES, &DARK, 144, SCREEN));
        let before = count();
        assert!(before > 0);
        for _ in 0..300 {
            drop(image(PHRASES, &DARK, 144, SCREEN));
        }
        assert!(count() <= before + 2, "{before} -> {}", count());
    }

    #[test]
    fn system_colors_are_available_without_a_window() {
        assert_eq!(swap(0x112233), 0x332211);
        assert_eq!(Palette::contrast().shadow, 0.0);
        Palette::system();
    }

    /// 人工看圖用：設 POPUP_SNAPSHOT_DIR 後加 `--ignored` 執行，輸出 BMP。
    #[test]
    #[ignore = "writes bitmaps for visual review"]
    fn snapshots() {
        let _guard = serial();
        let dir = std::path::PathBuf::from(std::env::var_os("POPUP_SNAPSHOT_DIR").unwrap());
        let long = format!("{}\n▶ 1. 主\n  2. 住", "今天天氣很好".repeat(9));
        for (theme, palette, desk) in [
            ("light", LIGHT, 0xe9eef3),
            ("dark", DARK, 0x15181c),
            ("contrast", Palette::contrast(), 0x808080),
        ] {
            let wrapped = format!("⇥ {}\n⇥ 你好嗎", "今天天氣很好".repeat(9));
            let mut grid = grid_text("今天的ㄕˋ", 27, 12) + "\n";
            let chars = "是事市式室世士視識試適釋勢示氏飾逝嗜拭誓恃軾仕柿侍噬弒";
            for (index, c) in chars.chars().enumerate() {
                grid = grid.replace(&format!("字{index}\n"), &format!("{c}\n"));
            }
            let grid_long = grid_text("今天ㄊ", 22, 19).replace('字', "較長的候選詞語");
            for (name, text, horizontal) in [
                ("grid", grid.trim_end(), false),
                ("grid-long", &grid_long, false),
                ("grid-horizontal", grid.trim_end(), true),
                ("grid-horizontal-long", &grid_long, true),
                ("words", WORDS, false),
                ("words-horizontal", WORDS, true),
                ("passive", PASSIVE, false),
                ("passive-horizontal", PASSIVE, true),
                ("passive-wrapped", &wrapped, false),
                ("phrases", PHRASES, true),
                ("typing", "今天ㄊㄧㄢ", false),
                ("long", &long, false),
                ("empty", "abc  找不到話術", false),
                ("status", "", false),
                ("inline", "▶ 1. 好\n  2. 郝\n  3. 很好", false),
                ("inline-horizontal", "▶ 1. 好\n  2. 郝\n  3. 很好", true),
                ("paged", "今天ㄊ  1/2\n▶ 1. 他\n  2. 她", false),
            ] {
                for dpi in [96, 192] {
                    let view = View::with_status(text, "半形 · 大寫");
                    let image = render(&view, horizontal, &palette, dpi, SCREEN).unwrap();
                    let SIZE { cx, cy } = image.size();
                    let mut file = b"BM".to_vec();
                    for n in [54 + cx * cy * 4, 0, 54, 40, cx, -cy, 32 << 16 | 1] {
                        file.extend((n as u32).to_le_bytes());
                    }
                    file.extend([0; 24]);
                    for &pixel in image.canvas.pixels() {
                        let rest = 1.0 - (pixel >> 24) as f32 / 255.0;
                        file.extend((pixel + mix(0, desk, rest)).to_le_bytes());
                    }
                    std::fs::write(dir.join(format!("{name}-{theme}-{dpi}.bmp")), file).unwrap();
                }
            }
        }
    }
}
