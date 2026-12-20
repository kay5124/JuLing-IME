mod channel;
mod client;
use crate::{installed::version, popup::Popup};
use channel::{Channel, Handle};
pub(crate) use client::Runtime;
use juling_engine::{Engine, Preedit};
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*},
};

const PROTOCOL: u32 = 0x4A4C_0001;
const MAX_TEXT: usize = 4 * 1024 * 1024;
const BUILD: &str = env!("CARGO_PKG_VERSION");
const READY: u32 = 0;
const PRESS: u32 = 1;
const SHOW: u32 = 2;
const CLEAR: u32 = 3;
const REFRESH: u32 = 4;
const SIMPLE: u32 = 1;
const FULL: u32 = 2;
const AUTO: u32 = 4;
const ACTIVE: u32 = 8;
const SHIFT_OK: u32 = 16;
const INLINE: u32 = 0x494D_4537;
const INLINE_ENGLISH: u32 = 0x494D_4538;
const HAVE_STATUS: u32 = 1;
const CAPS: u32 = 2;
const FLASH: u32 = 4;
const HIDE: u32 = 8;
const CAPS_CHANGED: u32 = 16;

fn status_label(full: bool, caps: bool, flash: bool) -> &'static str {
    match (full, caps, flash) {
        (false, true, _) => "半形 · 大寫",
        (true, true, _) => "全形 · 大寫",
        (false, false, true) => "半形 · 大寫關閉",
        (true, false, true) => "全形 · 大寫關閉",
        (true, false, false) => "全形",
        (false, false, false) => "半形",
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Packet {
    protocol: u32,
    seq: u32,
    op: u32,
    build: [u32; 3],
    key: u32,
    x: i32,
    y: i32,
    flags: u32,
    length: u32,
    keys: [u8; 128],
}
const _: () = assert!(size_of::<Packet>() == 172);

fn key(vk: u16, shift: bool, ctrl: bool) -> u32 {
    u32::from(vk) | ((shift as u32) << 8) | ((ctrl as u32) << 9)
}

impl Packet {
    fn preview(&mut self, request: &Packet, engine: &Engine) -> Option<String> {
        self.key = 0;
        if request.op != PRESS || request.x != INLINE as i32 {
            return None;
        }
        let preview = engine.preedit()?;
        self.x = i32::try_from(preview.start).ok()?;
        self.y = i32::try_from(preview.end).ok()?;
        self.key = if engine.english_segment() {
            INLINE_ENGLISH
        } else {
            INLINE
        };
        Some(preview.text)
    }

    fn decode_preview(&self, text: Option<String>) -> Result<Preedit> {
        let text = text.ok_or(E_FAIL)?;
        if self.op != PRESS || self.flags & ACTIVE == 0 || self.x < 0 || self.y < self.x {
            return Err(E_FAIL.into());
        }
        let start = self.x as usize;
        let end = self.y as usize;
        let mut position = 0;
        for ch in text.chars() {
            let next = position + ch.len_utf16();
            if (position + 1..next).contains(&start) || (position + 1..next).contains(&end) {
                return Err(E_FAIL.into());
            }
            position = next;
        }
        if end > position || text.is_empty() {
            return Err(E_FAIL.into());
        }
        Ok(Preedit { text, start, end })
    }

    fn new() -> Self {
        Self {
            protocol: PROTOCOL,
            seq: 0,
            op: READY,
            build: version(BUILD).unwrap(),
            key: 0,
            x: 0,
            y: 0,
            flags: 0,
            length: 0,
            keys: [0; 128],
        }
    }

    fn snapshot(&mut self, engine: &Engine, visible: bool) {
        self.flags = (engine.simplified() as u32 * SIMPLE)
            | (engine.full_width() as u32 * FULL)
            | (engine.auto_select() as u32 * AUTO)
            | (visible as u32 * ACTIVE)
            | (engine.can_switch_language() as u32 * SHIFT_OK);
        self.keys.fill(0);
        for k in 0..1024 {
            if engine.wants((k & 255) as u16, k & 256 != 0, k & 512 != 0) {
                self.keys[k / 8] |= 1 << (k % 8);
            }
        }
    }

    fn wants(&self, k: u32) -> bool {
        k < 1024 && self.keys[k as usize / 8] & (1 << (k % 8)) != 0
    }
}

fn serve_session(pipe: Channel, parent: Handle, build: [u32; 3]) -> Result<()> {
    let mut engine = Engine::new(juling_engine::library::user_dir().ok_or(E_FAIL)?);
    engine.start_memory_writer();
    let popup = Popup::default();
    let mut view = engine.view();
    let mut response = Packet::new();
    response.build = build;
    response.snapshot(&engine, !view.is_empty());
    pipe.send(&response, &[], pipe.reply.0)?;
    let wait = [parent.0, pipe.stop.0, pipe.request.0];
    let mut expires: Option<Instant> = None;
    loop {
        let timeout = match expires {
            Some(end) => end.saturating_duration_since(Instant::now()).as_millis() as u32,
            None if view.is_empty() => 60_000,
            None => INFINITE,
        };
        match unsafe { MsgWaitForMultipleObjects(Some(&wait), false, timeout, QS_ALLINPUT) }.0 {
            258 if expires.take().is_some() => {
                popup.hide();
                continue;
            }
            0 | 1 | 258 => return Ok(()),
            2 => (),
            3 => {
                let mut msg = MSG::default();
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        if msg.message == WM_QUIT {
                            return Ok(());
                        }
                        DispatchMessageW(&msg);
                    }
                }
                continue;
            }
            _ => return Err(E_FAIL.into()),
        }
        let request = pipe.receive(response.seq.wrapping_add(1))?;
        response.seq = request.seq;
        response.op = request.op;
        response.key = 0;
        let mut text = None;
        if expires.take().is_some() {
            popup.hide();
        }
        match request.op {
            PRESS if response.wants(request.key) => {
                let k = request.key;
                text = engine.press((k & 255) as u16, k & 256 != 0, k & 512 != 0);
                if text.is_none() {
                    text = response.preview(&request, &engine);
                }
            }
            SHOW if request.flags & HIDE != 0 => popup.hide(),
            SHOW => {
                popup.set_horizontal(engine.horizontal());
                let at = POINT {
                    x: request.x,
                    y: request.y,
                };
                let flash = request.flags & FLASH != 0 && view.is_empty();
                if flash {
                    expires = Some(Instant::now() + Duration::from_millis(950));
                }
                let hint = if flash || engine.preedit().is_some() {
                    status_label(
                        engine.full_width(),
                        request.flags & CAPS != 0,
                        flash && request.flags & CAPS_CHANGED != 0,
                    )
                } else {
                    ""
                };
                if request.flags & HAVE_STATUS == 0 && at.x == 0 && (0..=32).contains(&at.y) {
                    popup.hide();
                } else {
                    popup.show_input(&engine.popup_text(request.key == INLINE), Some(at), hint);
                }
            }
            CLEAR => engine.clear(),
            REFRESH => engine.refresh_mode(),
            _ => return Err(E_INVALIDARG.into()),
        }
        if request.op != SHOW {
            view = engine.view();
            if view.is_empty() || request.op == CLEAR {
                popup.hide();
            }
            response.snapshot(&engine, !view.is_empty());
        }
        let bytes = text.as_deref().unwrap_or("").as_bytes();
        response.length = bytes.len() as u32;
        pipe.send(&response, bytes, pipe.reply.0)?;
    }
}

pub fn serve(build: &str) -> Result<()> {
    serve_with_startup(build, || {})
}

pub fn serve_with_startup(build: &str, ready: impl FnOnce()) -> Result<()> {
    use windows::Win32::UI::HiDpi::*;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
    }
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--session-v1") {
        return Err(E_INVALIDARG.into());
    }
    let mut next = || -> Result<Handle> {
        let value = args
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or(E_INVALIDARG)?;
        let h = HANDLE(value as usize as _);
        if h.is_invalid() {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
        }
        Ok(Handle(h))
    };
    let pipe = Channel::map([next()?, next()?, next()?, next()?])?;
    let parent = next()?;
    if args.next().is_some() {
        return Err(E_INVALIDARG.into());
    }
    let build = version(build).ok_or(E_INVALIDARG)?;
    ready();
    serve_session(pipe, parent, build)
}
