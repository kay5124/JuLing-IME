//! 候選窗離屏繪製：輸出預乘 alpha 的 32 位元點陣圖，不需要視窗。

use super::view::View;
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
}

impl Fonts {
    fn new(dpi: i32) -> Option<Self> {
        Some(Self {
            main: Font::new(dp(18, dpi), 400, w!("Microsoft JhengHei UI"))?,
            small: Font::new(dp(14, dpi), 400, w!("Microsoft JhengHei UI"))?,
            digit: Font::new(dp(14, dpi), 600, w!("Segoe UI"))?,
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
const ROW: i32 = 32;
const RULE: i32 = 9;
const RADIUS: i32 = 10;
const MIN_WIDTH: i32 = 168;
const MAX_WIDTH: i32 = 640;
const MAX_CODE: i32 = 140;
const MAX_TITLE: i32 = 200;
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

/// 組字過長時換行；超過行數上限則保留尾端，讓剛打的字一定看得到。
fn wrap(memory: &Memory, font: &Font, text: &str, width: i32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for c in text.chars() {
        let line = lines.last_mut().unwrap();
        line.push(c);
        if line.chars().count() > 1 && memory.width(font, line) > width {
            line.pop();
            lines.push(c.to_string());
        }
    }
    if lines.len() > MAX_HEAD_LINES {
        lines.drain(..lines.len() - MAX_HEAD_LINES);
        lines[0].remove(0);
        lines[0].insert(0, '…');
    }
    lines
}

pub fn render(view: &View, palette: &Palette, dpi: i32, limit: SIZE) -> Option<Image> {
    let height = height(view, MAX_HEAD_LINES, dpi);
    // 工作區裝不下時整體縮小，不切掉後面的候選。
    let dpi = if height > limit.cy {
        (dpi * limit.cy / height).max(48)
    } else {
        dpi
    };
    draw(view, palette, dpi, limit.cx)
}

fn height(view: &View, lines: usize, dpi: i32) -> i32 {
    let mut height = 2 * dp(PAD, dpi) + view.rows.len() as i32 * dp(ROW, dpi);
    let head = !view.head.is_empty() || !view.hint.is_empty();
    if head {
        height += lines as i32 * dp(LINE, dpi);
    }
    if head && !view.rows.is_empty() {
        height += dp(RULE, dpi);
    }
    if !view.note.is_empty() {
        height += dp(LINE, dpi);
    }
    height
}

fn draw(view: &View, palette: &Palette, dpi: i32, limit: i32) -> Option<Image> {
    let d = |value| dp(value, dpi);
    let fonts = Fonts::new(dpi)?;
    let memory = Memory::new()?;
    let widest = |font: &Font, pick: &dyn Fn(&super::view::Row) -> &String| {
        view.rows
            .iter()
            .map(|row| memory.width(font, pick(row)))
            .max()
            .unwrap_or(0)
    };
    let spaced = |width: i32| if width > 0 { width + d(GAP) } else { 0 };

    let max = d(MAX_WIDTH).min(limit);
    let frame = 2 * d(PAD + INSET);
    let hint = spaced(memory.width(&fonts.small, &view.hint));
    let preview = widest(&fonts.small, &|row| &row.preview);
    let code = spaced(widest(&fonts.small, &|row| &row.code).min(d(MAX_CODE)));
    let mut title = widest(&fonts.main, &|row| &row.title);
    if preview > 0 {
        title = title.min(d(MAX_TITLE));
    }
    let preview = if preview > 0 { preview + d(GAP) } else { 0 };
    let head = wrap(
        &memory,
        &fonts.main,
        &view.head,
        (max - frame - hint).max(1),
    );
    let width = head
        .iter()
        .map(|line| memory.width(&fonts.main, line) + hint)
        .chain([
            d(NUMBER) + code + title + preview,
            memory.width(&fonts.small, &view.note),
        ])
        .max()
        .unwrap_or(0);
    let width = (width + frame).max(d(MIN_WIDTH)).min(max);

    let margin = if palette.shadow > 0.0 {
        d(SHADOW_DROP + SHADOW_BLUR)
    } else {
        0
    };
    let card = RECT {
        left: margin,
        top: margin,
        right: margin + width,
        bottom: margin + height(view, head.len(), dpi),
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
    if !view.head.is_empty() || !view.hint.is_empty() {
        for (index, line) in head.iter().enumerate() {
            let at = RECT {
                left,
                top: y,
                right,
                bottom: y + d(LINE),
            };
            let memory = &canvas.memory;
            memory.text(&fonts.main, palette.text, line, at, DT_LEFT);
            if index == 0 {
                memory.text(&fonts.small, palette.muted, &view.hint, at, DT_RIGHT);
            }
            y = at.bottom;
        }
        if !view.rows.is_empty() {
            let top = y + (d(RULE) - edge) / 2;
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
            y += d(RULE);
        }
    }
    for row in &view.rows {
        let band = RECT {
            left: card.left + d(PAD),
            top: y,
            right: card.right - d(PAD),
            bottom: y + d(ROW),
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
        let cell = |from: i32, width: i32| RECT {
            left: from,
            top: band.top,
            right: (from + width).min(right),
            bottom: band.bottom,
        };
        let code_x = left + d(NUMBER);
        let title_x = code_x + code;
        let preview_x = title_x + title + d(GAP);
        // 沒有預覽欄時，候選字可用到右緣。
        let title_w = if preview > 0 { title } else { right - title_x };
        memory.text(
            &fonts.digit,
            muted,
            &row.number,
            cell(left, d(NUMBER)),
            DT_LEFT,
        );
        memory.text(
            &fonts.small,
            accent,
            &row.code,
            cell(code_x, code - d(GAP)),
            DT_LEFT,
        );
        memory.text(
            &fonts.main,
            text,
            &row.title,
            cell(title_x, title_w),
            DT_LEFT,
        );
        memory.text(
            &fonts.small,
            muted,
            &row.preview,
            cell(preview_x, right - preview_x),
            DT_LEFT,
        );
        y = band.bottom;
    }
    canvas.memory.text(
        &fonts.small,
        palette.accent,
        &view.note,
        RECT {
            left,
            top: y,
            right,
            bottom: y + d(LINE),
        },
        DT_LEFT,
    );
    canvas.finish(card, d(RADIUS), dpi, palette.shadow);
    Some(Image { canvas, card })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    const WORDS: &str = "今天天氣很ㄏㄠˇ\n  1. 好\n▶ 2. 郝\n  3. 𡥆\n  4. 很好";
    const PHRASES: &str = "常用回覆　↑↓ 選擇　Enter 填入　Tab 注音  1/3\n▶ 1. hi · 問候  您好，很高興為您服務，請問有什麼需要協助的嗎？…\n  2. ship-late · 出貨延遲  不好意思讓您久等了 ↵ 商品預計明天寄出\n  3. bye · 結尾  謝謝您，祝您順心\n無法儲存簡繁設定";
    const SCREEN: SIZE = SIZE { cx: 1920, cy: 1040 };

    /// GDI 物件數是整個行程共用，繪圖測試逐一執行才量得準。
    pub fn serial() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn image(text: &str, palette: &Palette, dpi: i32, limit: SIZE) -> Image {
        render(&View::parse(text), palette, dpi, limit).expect("offscreen render")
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
                    let y = first + row * d(ROW) + d(ROW) / 2;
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
            let image = image(&text, &LIGHT, dpi, limit);
            assert!(image.card.right - image.card.left <= limit.cx);
            assert!(image.card.bottom - image.card.top <= limit.cy);
        }
    }

    #[test]
    fn long_composition_wraps_and_keeps_the_newest_characters() {
        let _guard = serial();
        let (memory, fonts) = (Memory::new().unwrap(), Fonts::new(96).unwrap());
        let text = format!("{}尾", "長".repeat(200));
        let lines = wrap(&memory, &fonts.main, &text, 300);
        assert_eq!(lines.len(), MAX_HEAD_LINES);
        assert!(lines[0].starts_with('…'));
        assert!(lines[2].ends_with('尾'));
        assert!(lines.iter().all(|l| memory.width(&fonts.main, l) <= 300));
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
            for (name, text) in [
                ("words", WORDS),
                ("phrases", PHRASES),
                ("typing", "今天ㄊㄧㄢ"),
                ("long", &long),
                ("empty", "abc  找不到話術"),
            ] {
                for dpi in [96, 192] {
                    let image = image(text, &palette, dpi, SCREEN);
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
