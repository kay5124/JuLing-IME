use super::*;
#[cfg(test)]
mod tests;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Session {
    pipe: Channel,
    process: Handle,
    path: PathBuf,
    version: String,
    last: Packet,
    preview: Option<Preedit>,
    english_segment: bool,
    committed: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.pipe.stop.0);
            if WaitForSingleObject(self.process.0, 30) == WAIT_TIMEOUT {
                let _ = TerminateProcess(self.process.0, 1);
            }
        }
    }
}

impl Session {
    fn start(path: &Path, expected: &str) -> Result<Self> {
        let (pipe, process) = channel::spawn(path)?;
        let mut session = Self {
            pipe,
            process,
            path: path.into(),
            version: expected.into(),
            last: Packet::new(),
            preview: None,
            english_segment: false,
            committed: false,
        };
        session.wait(0, READY, 300)?;
        Ok(session)
    }

    fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.process.0, 0) == WAIT_TIMEOUT }
    }

    fn wait(&mut self, seq: u32, op: u32, timeout: u32) -> Result<Option<String>> {
        let handles = [self.pipe.reply.0, self.process.0];
        if unsafe { WaitForMultipleObjects(&handles, false, timeout) } != WAIT_OBJECT_0 {
            return Err(E_FAIL.into());
        }
        let response = self.pipe.receive(seq)?;
        if response.op != op
            || Some(response.build) != version(&self.version)
            || response.flags & !31 != 0
            || (op != PRESS && response.length != 0)
        {
            return Err(E_FAIL.into());
        }
        let text = self.pipe.take_text(&response)?;
        self.last = response;
        if matches!(response.key, INLINE | INLINE_ENGLISH) {
            self.english_segment = response.key == INLINE_ENGLISH;
            self.preview = Some(response.decode_preview(text)?);
            return Ok(None);
        }
        if op == PRESS || op == CLEAR {
            self.english_segment = false;
            self.preview = None;
            self.committed = op == PRESS && text.is_some();
        }
        Ok(text)
    }

    fn send(&mut self, op: u32, key: u32, point: POINT, flags: u32) -> Result<Option<String>> {
        let mut packet = Packet::new();
        packet.seq = self.last.seq.wrapping_add(1);
        packet.op = op;
        packet.key = key;
        packet.flags = flags;
        packet.x = if op == PRESS { INLINE as i32 } else { point.x };
        packet.y = point.y;
        self.pipe.send(&packet, &[], self.pipe.request.0)?;
        self.wait(packet.seq, op, 180)
    }
}

pub(crate) struct Runtime {
    dir: PathBuf,
    local: Engine,
    remote: Option<Session>,
    retry: Option<Instant>,
    flashing: bool,
}

impl Runtime {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            local: Engine::new(dir.clone()),
            dir,
            remote: None,
            retry: None,
            flashing: false,
        }
    }

    pub fn version(&self) -> &str {
        self.remote.as_ref().map_or(BUILD, |s| s.version.as_str())
    }

    fn switch(&mut self, path: &Path, expected: &str) {
        if self.active()
            || version(expected) < version(self.version())
            || self
                .remote
                .as_ref()
                .is_some_and(|s| s.path == path && s.version == expected)
        {
            return;
        }
        match Session::start(path, expected) {
            Ok(next) => {
                self.local.clear();
                self.remote = Some(next);
                self.retry = None;
            }
            Err(_) => self.retry = Some(Instant::now()),
        }
    }

    fn detach_idle_worker(&mut self) {
        if self.remote.as_ref().is_some_and(|s| !s.alive()) && !self.active() {
            self.disconnect();
        }
    }

    pub fn prepare(&mut self) {
        if self.active() {
            return;
        }
        self.detach_idle_worker();
        if self
            .retry
            .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        if let Some((dir, ver)) = crate::installed::installed() {
            let exe = dir.join(format!("JuLingEngine-{ver}.exe"));
            if exe.is_file() {
                self.switch(&exe, &ver);
            }
        }
    }

    pub fn disconnect(&mut self) {
        self.remote = None;
        self.local.clear();
        self.local.refresh_mode();
    }

    fn request(&mut self, op: u32, key: u32, pos: POINT) -> Result<Option<String>> {
        self.send(op, key, pos, 0)
    }

    fn send(&mut self, op: u32, key: u32, pos: POINT, flags: u32) -> Result<Option<String>> {
        self.flashing = flags & FLASH != 0;
        let session = self.remote.as_mut().ok_or(E_FAIL)?;
        let answer = session.send(op, key, pos, flags);
        if op == REFRESH && !self.local.mixed_input() {
            session.english_segment = false;
        }
        if answer.is_err() {
            self.disconnect();
            self.retry = Some(Instant::now());
        }
        answer
    }

    fn flag(&self, mask: u32, local: impl FnOnce(&Engine) -> bool) -> bool {
        self.remote
            .as_ref()
            .map_or_else(|| local(&self.local), |s| s.last.flags & mask != 0)
    }

    pub fn active(&self) -> bool {
        self.flag(ACTIVE, |e| !e.view().is_empty())
    }
    pub fn simplified(&self) -> bool {
        self.flag(SIMPLE, Engine::simplified)
    }
    pub fn full_width(&self) -> bool {
        self.flag(FULL, Engine::full_width)
    }
    pub fn auto_select(&self) -> bool {
        self.flag(AUTO, Engine::auto_select)
    }
    pub fn mixed_input(&self) -> bool {
        self.local.mixed_input()
    }
    pub fn prediction(&self) -> bool {
        self.local.prediction()
    }
    pub fn horizontal(&self) -> bool {
        self.local.horizontal()
    }
    pub fn memory_enabled(&self) -> bool {
        self.local.memory_enabled()
    }
    pub fn english_segment(&self) -> bool {
        self.mixed_input()
            && self.remote.as_ref().map_or_else(
                || self.local.english_segment(),
                |session| session.english_segment,
            )
    }
    pub fn can_switch_language(&self) -> bool {
        self.flag(SHIFT_OK, Engine::can_switch_language) || self.wants(16, false, false)
    }
    pub fn width_label(&self) -> &'static str {
        if self.full_width() {
            "全形"
        } else {
            "半形"
        }
    }

    pub fn wants(&self, vk: u16, shift: bool, ctrl: bool) -> bool {
        vk < 256
            && self.remote.as_ref().map_or_else(
                || self.local.wants(vk, shift, ctrl),
                |s| s.last.wants(key(vk, shift, ctrl)),
            )
    }

    pub fn press(&mut self, vk: u16, shift: bool, ctrl: bool) -> Result<Option<String>> {
        if self.remote.is_some() {
            self.request(PRESS, key(vk, shift, ctrl), POINT::default())
        } else {
            self.local.start_memory_writer();
            Ok(self.local.press(vk, shift, ctrl))
        }
    }

    pub fn commit_for_shift(&mut self) -> Result<Option<String>> {
        if self.wants(13, false, false) {
            self.press(13, false, false)
        } else {
            self.clear();
            Ok(None)
        }
    }

    /// 選字或預測清單開著時，第一次 Enter 只會採用反白項目。
    pub fn confirm_sentence(&mut self) -> Option<String> {
        for _ in 0..2 {
            self.preedit()?;
            if let Some(text) = self.press(13, false, false).ok()? {
                return Some(text);
            }
        }
        None
    }

    pub fn clear(&mut self) {
        self.local.clear();
        if self
            .remote
            .as_ref()
            .is_some_and(|session| session.committed || self.active() || self.flashing)
        {
            let _ = self.request(CLEAR, 0, POINT::default());
        }
    }

    pub fn preedit(&self) -> Option<Preedit> {
        match &self.remote {
            Some(session) => session.preview.clone(),
            None => self.local.preedit(),
        }
    }

    pub fn show(&mut self, popup: &Popup, at: Option<POINT>, inline: bool) -> Result<()> {
        if !self.active() {
            popup.hide();
            return Ok(());
        }
        self.feedback(popup, at, inline, crate::service::caps_lock(), false)
    }

    pub fn feedback(
        &mut self,
        popup: &Popup,
        at: Option<POINT>,
        inline: bool,
        caps: bool,
        caps_changed: bool,
    ) -> Result<()> {
        let flash = !self.active();
        popup.set_horizontal(self.horizontal());
        let Some(mut point) = at.or_else(|| unsafe { crate::popup::fallback() }) else {
            popup.hide();
            if self.remote.is_some() {
                self.send(SHOW, 0, POINT::default(), HIDE)?;
            }
            return Ok(());
        };
        if self.remote.is_some() {
            popup.hide();
            unsafe {
                use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::GetFocus};
                let focus = GetFocus();
                if !focus.is_invalid()
                    && GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext())
                        != DPI_AWARENESS_PER_MONITOR_AWARE
                {
                    let _ = LogicalToPhysicalPointForPerMonitorDPI(Some(focus), &mut point);
                }
            }
            let flags = HAVE_STATUS
                | (u32::from(caps) * CAPS)
                | (u32::from(flash) * FLASH)
                | (u32::from(caps_changed) * CAPS_CHANGED);
            self.send(SHOW, if inline { INLINE } else { 0 }, point, flags)?;
        } else if !flash {
            let hint = if self.local.preedit().is_some() {
                status_label(self.full_width(), caps, false)
            } else {
                ""
            };
            popup.show_input(&self.local.popup_text(inline), Some(point), hint);
        }
        Ok(())
    }

    pub fn refresh_mode(&mut self) {
        self.detach_idle_worker();
        self.local.refresh_mode();
        if self.remote.is_some() {
            let _ = self.request(REFRESH, 0, POINT::default());
        }
    }

    /// 背景引擎不會回報 Engine 內的儲存錯誤，所以直接寫檔，再讓兩邊重讀。
    pub fn change_memory(
        &mut self,
        save: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let saved = save(&self.dir);
        self.refresh_mode();
        saved
    }

    pub fn change(&mut self, toggle: fn(&mut Engine)) {
        self.detach_idle_worker();
        if self.remote.is_some() {
            self.local.refresh_mode();
        }
        toggle(&mut self.local);
        if self.remote.is_some() {
            let _ = self.request(REFRESH, 0, POINT::default());
        }
    }
}
