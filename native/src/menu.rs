use super::*;
use crate::service::State;
use std::rc::Rc;
use windows::Win32::{
    Graphics::Gdi::HBITMAP,
    UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*},
};

/// BTN_MENU 只有左鍵會由系統展開；BTN_BUTTON 左右鍵都會送進 OnClick。
const STYLE: u32 = TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY;

#[implement(ITfLangBarItemButton, ITfSource)]
pub struct Menu {
    _life: Lifetime,
    state: Rc<State>,
    tracking: std::cell::Cell<bool>,
}

impl Menu {
    pub fn new(state: Rc<State>) -> Self {
        Self {
            _life: Lifetime::new(),
            state,
            tracking: std::cell::Cell::new(false),
        }
    }

    fn status(&self) -> Result<Status> {
        let mut engine = self
            .state
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::from(E_UNEXPECTED))?;
        engine.refresh_mode();
        Ok(Status {
            simple: engine.simplified(),
            auto: engine.auto_select(),
            mixed: engine.mixed_input(),
            prediction: engine.prediction(),
            horizontal: engine.horizontal(),
            english: self.state.english.get(),
            width: engine.width_label(),
            version: engine.version().to_owned(),
        })
    }
}

struct Status {
    mixed: bool,
    prediction: bool,
    horizontal: bool,
    simple: bool,
    auto: bool,
    english: bool,
    width: &'static str,
    version: String,
}

struct Item {
    id: u32,
    flags: u32,
    text: String,
}

impl Status {
    fn items(&self) -> Vec<Item> {
        let checked = |flag: bool| if flag { TF_LBMENUF_CHECKED } else { 0 };
        let width = format!("目前{}標點　Shift + 空白鍵", self.width);
        let version = format!("句翎設定…　引擎 v{}", self.version);
        [
            (1, checked(self.simple), "簡體輸出　Ctrl+Shift+G"),
            (5, 0, width.as_str()),
            (4, checked(self.auto), "自動選字"),
            (8, checked(self.mixed), "中英混打"),
            (9, checked(self.prediction), "即時預測　Tab"),
            (10, checked(self.horizontal), "橫排候選"),
            (3, checked(self.english), "英文輸入　Shift"),
            (0, TF_LBMENUF_SEPARATOR, ""),
            (2, 0, "編輯話術庫…　Ctrl+Shift+;"),
            (6, 0, version.as_str()),
            (7, 0, "檢查更新…"),
        ]
        .map(|(id, flags, text)| Item {
            id,
            flags,
            text: text.into(),
        })
        .into()
    }
}

fn fill(menu: &ITfMenu, items: &[Item]) -> Result<()> {
    for item in items {
        unsafe {
            menu.AddMenuItem(
                item.id,
                item.flags,
                HBITMAP::default(),
                HBITMAP::default(),
                &item.text.encode_utf16().collect::<Vec<_>>(),
                &mut None,
            )?;
        }
    }
    Ok(())
}

fn native_menu(items: &[Item]) -> Result<Owned<HMENU>> {
    unsafe {
        let menu = Owned::new(CreatePopupMenu()?);
        for item in items {
            let mut flags = MF_STRING;
            if item.flags & TF_LBMENUF_SEPARATOR != 0 {
                flags = MF_SEPARATOR;
            }
            if item.flags & TF_LBMENUF_CHECKED != 0 {
                flags |= MF_CHECKED;
            }
            AppendMenuW(
                *menu,
                flags,
                item.id as usize,
                &HSTRING::from(item.text.as_str()),
            )?;
        }
        Ok(menu)
    }
}

/// 優先借用正在輸入的視窗。沒有焦點視窗時才讓隱藏視窗接收選單外的點擊。
struct Owner {
    hwnd: HWND,
    created: bool,
}

impl Owner {
    unsafe fn new(focus: HWND) -> Result<Self> {
        if !focus.is_invalid() {
            return Ok(Self {
                hwnd: focus,
                created: false,
            });
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        Ok(Self {
            hwnd,
            created: true,
        })
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        if self.created {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// 回傳選到的項目編號，取消時為 0。
unsafe fn track(menu: HMENU, at: POINT, area: Option<RECT>) -> Result<u32> {
    let owner = Owner::new(GetFocus())?;
    let exclude = area.map(|rect| TPMPARAMS {
        cbSize: size_of::<TPMPARAMS>() as u32,
        rcExclude: rect,
    });
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_VERTICAL;
    if owner.created {
        let _ = SetForegroundWindow(owner.hwnd);
    }
    let picked = TrackPopupMenuEx(
        menu,
        flags.0,
        at.x,
        at.y,
        owner.hwnd,
        exclude.as_ref().map(std::ptr::from_ref),
    );
    let _ = PostMessageW(Some(owner.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    Ok(picked.0 as u32)
}

impl ITfLangBarItem_Impl for Menu_Impl {
    fn GetInfo(&self, p: *mut TF_LANGBARITEMINFO) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        let mut info = TF_LANGBARITEMINFO {
            clsidService: self.state.class,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: STYLE,
            ..Default::default()
        };
        for (out, c) in info
            .szDescription
            .iter_mut()
            .zip(DISPLAY_NAME.encode_utf16())
        {
            *out = c
        }
        unsafe {
            *p = info;
        }
        Ok(())
    }
    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }
    fn Show(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn GetTooltipString(&self) -> Result<BSTR> {
        let width = self
            .state
            .engine
            .try_borrow()
            .map_err(|_| E_UNEXPECTED)?
            .width_label();
        Ok(BSTR::from(
            format!("{DISPLAY_NAME}　{width}標點　Shift + 空白鍵").as_str(),
        ))
    }
}

impl ITfLangBarItemButton_Impl for Menu_Impl {
    fn OnClick(&self, _: TfLBIClick, at: &POINT, area: *const RECT) -> Result<()> {
        let menu = native_menu(&self.status()?.items())?;
        if self.tracking.replace(true) {
            return Ok(());
        }
        let result = unsafe { track(*menu, *at, area.as_ref().copied()) };
        self.tracking.set(false);
        let id = result?;
        // 選單開著時仍會處理訊息，輸入法可能已被切走。
        if id == 0 || self.state.manager.borrow().is_none() {
            return Ok(());
        }
        self.OnMenuSelect(id)
    }
    fn InitMenu(&self, menu: Ref<ITfMenu>) -> Result<()> {
        fill(menu.ok()?, &self.status()?.items())
    }
    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        match id {
            1 => self.state.toggle(),
            2 => self.state.edit(),
            4 => self.state.toggle_auto_select(),
            5 => self.state.toggle_width(),
            6 => self.state.settings(),
            7 => self.state.check_update(),
            8 => self.state.change(juling_engine::Engine::toggle_mixed_input),
            9 => self.state.change(juling_engine::Engine::toggle_prediction),
            10 => self.state.change(juling_engine::Engine::toggle_horizontal),
            3 => {
                self.state.reset();
                self.state.change_language();
            }
            _ => return Err(E_INVALIDARG.into()),
        }
        Ok(())
    }
    fn GetIcon(&self) -> Result<HICON> {
        let name = if self.state.english.get()
            || self
                .state
                .engine
                .try_borrow()
                .is_ok_and(|e| e.english_segment())
        {
            "eng.ico"
        } else if self
            .state
            .engine
            .try_borrow()
            .map_err(|_| E_UNEXPECTED)?
            .simplified()
        {
            "simC.ico"
        } else {
            "traC.ico"
        };
        let path = unsafe { crate::registration::installed_path(name)? };
        let file = HSTRING::from_wide(&path);
        unsafe { LoadImageW(None, &file, IMAGE_ICON, 16, 16, LR_LOADFROMFILE).map(|h| HICON(h.0)) }
    }
    fn GetText(&self) -> Result<BSTR> {
        let engine = self.state.engine.try_borrow().map_err(|_| E_UNEXPECTED)?;
        let language = if self.state.english.get() || engine.english_segment() {
            "英"
        } else if engine.simplified() {
            "簡"
        } else {
            "繁"
        };
        let width = if engine.full_width() { "全" } else { "半" };
        Ok(BSTR::from(format!("{language}{width}").as_str()))
    }
}

impl ITfSource_Impl for Menu_Impl {
    fn AdviseSink(&self, iid: *const GUID, object: Ref<IUnknown>) -> Result<u32> {
        if iid.is_null() || unsafe { *iid } != ITfLangBarItemSink::IID {
            return Err(E_NOINTERFACE.into());
        }
        self.state.sink.replace(Some(object.ok()?.cast()?));
        Ok(1)
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        if cookie != 1 {
            return Err(E_INVALIDARG.into());
        }
        self.state.sink.take();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    type Entry = (u32, u32, String);

    #[implement(ITfMenu)]
    struct Recorder(Rc<RefCell<Vec<Entry>>>);

    impl ITfMenu_Impl for Recorder_Impl {
        fn AddMenuItem(
            &self,
            id: u32,
            flags: u32,
            _: HBITMAP,
            _: HBITMAP,
            text: &PCWSTR,
            len: u32,
            _: OutRef<ITfMenu>,
        ) -> Result<()> {
            let text = unsafe { std::slice::from_raw_parts(text.0, len as usize) };
            self.0
                .borrow_mut()
                .push((id, flags, String::from_utf16_lossy(text)));
            Ok(())
        }
    }

    fn status(on: bool) -> Status {
        Status {
            mixed: on,
            prediction: !on,
            horizontal: on,
            simple: on,
            auto: !on,
            english: on,
            version: "0.6.9".into(),
            width: if on { "全形" } else { "半形" },
        }
    }

    fn read(menu: HMENU) -> Vec<Entry> {
        let count = unsafe { GetMenuItemCount(Some(menu)) };
        (0..count)
            .map(|index| unsafe {
                let mut text = [0; 128];
                let len = GetMenuStringW(menu, index as u32, Some(&mut text), MF_BYPOSITION);
                let state = MENU_ITEM_FLAGS(GetMenuState(menu, index as u32, MF_BYPOSITION));
                let mut flags = 0;
                if state.contains(MF_SEPARATOR) {
                    flags |= TF_LBMENUF_SEPARATOR;
                }
                if state.contains(MF_CHECKED) {
                    flags |= TF_LBMENUF_CHECKED;
                }
                (
                    GetMenuItemID(menu, index),
                    flags,
                    String::from_utf16_lossy(&text[..len as usize]),
                )
            })
            .collect()
    }

    #[test]
    fn both_mouse_buttons_reach_on_click() {
        assert_ne!(STYLE & TF_LBI_STYLE_BTN_BUTTON, 0);
        assert_ne!(STYLE & TF_LBI_STYLE_SHOWNINTRAY, 0);
        assert_eq!(STYLE & TF_LBI_STYLE_BTN_MENU, 0);
    }

    #[test]
    fn native_and_tsf_menus_have_the_same_items() -> Result<()> {
        for on in [false, true] {
            let items = status(on).items();
            let native = native_menu(&items)?;
            let recorded = Rc::new(RefCell::default());
            fill(&Recorder(recorded.clone()).into(), &items)?;
            let entries = read(*native);
            assert_eq!(entries, *recorded.borrow());

            let ids: Vec<_> = entries.iter().map(|entry| entry.0).collect();
            assert_eq!(ids, [1, 5, 4, 8, 9, 10, 3, 0, 2, 6, 7]);
            let checked: Vec<_> = entries
                .iter()
                .filter(|entry| entry.1 == TF_LBMENUF_CHECKED)
                .map(|entry| entry.0)
                .collect();
            assert_eq!(checked, if on { vec![1, 8, 10, 3] } else { vec![4, 9] });
            assert!(entries[1].2.contains(status(on).width));
            assert_eq!(entries[5].2, "橫排候選");
            assert_eq!(entries[7].1, TF_LBMENUF_SEPARATOR);
            assert!(entries[9].2.ends_with("0.6.9"));
        }
        Ok(())
    }

    #[test]
    fn menu_owner_keeps_focus_and_cleans_up_only_its_own_window() -> Result<()> {
        unsafe {
            let before = (GetFocus(), GetForegroundWindow());
            let fallback = Owner::new(HWND::default())?;
            let hwnd = fallback.hwnd;
            assert!(!IsWindowVisible(hwnd).as_bool());
            assert_eq!(GetFocus(), before.0);
            assert_ne!(GetForegroundWindow(), hwnd);

            drop(Owner::new(hwnd)?);
            assert!(IsWindow(Some(hwnd)).as_bool());
            drop(fallback);
            assert!(!IsWindow(Some(hwnd)).as_bool());
            Ok(())
        }
    }
}
