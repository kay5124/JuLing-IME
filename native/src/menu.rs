use super::*;
use crate::service::State;
use std::rc::Rc;
use windows::Win32::{Graphics::Gdi::HBITMAP, UI::WindowsAndMessaging::*};

#[implement(ITfLangBarItemButton, ITfSource)]
pub struct Menu {
    _life: Lifetime,
    state: Rc<State>,
}

impl Menu {
    pub fn new(state: Rc<State>) -> Self {
        Self {
            _life: Lifetime::new(),
            state,
        }
    }
}

impl ITfLangBarItem_Impl for Menu_Impl {
    fn GetInfo(&self, p: *mut TF_LANGBARITEMINFO) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        let mut info = TF_LANGBARITEMINFO {
            clsidService: CLASS,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: TF_LBI_STYLE_BTN_MENU | TF_LBI_STYLE_SHOWNINTRAY,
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
        Ok(BSTR::from(format!("{DISPLAY_NAME}　Ctrl + ;").as_str()))
    }
}

impl ITfLangBarItemButton_Impl for Menu_Impl {
    fn OnClick(&self, _: TfLBIClick, _: &POINT, _: *const RECT) -> Result<()> {
        Ok(())
    }
    fn InitMenu(&self, menu: Ref<ITfMenu>) -> Result<()> {
        let simple = self.state.engine.borrow().simplified();
        let auto = self.state.engine.borrow().auto_select();
        let items = [
            (
                1,
                if simple {
                    "切換為繁體　Ctrl+Shift+G"
                } else {
                    "切換為簡體　Ctrl+Shift+G"
                },
            ),
            (2, "編輯話術庫…　Ctrl+Shift+;"),
            (
                4,
                if auto {
                    "關閉自動選字"
                } else {
                    "開啟自動選字"
                },
            ),
            (
                3,
                if self.state.english.get() {
                    "切換為中文　Shift"
                } else {
                    "切換為英文　Shift"
                },
            ),
        ];
        for (id, text) in items {
            unsafe {
                menu.ok()?.AddMenuItem(
                    id,
                    0,
                    HBITMAP::default(),
                    HBITMAP::default(),
                    &text.encode_utf16().collect::<Vec<_>>(),
                    &mut None,
                )?;
            }
        }
        Ok(())
    }
    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        match id {
            1 => self.state.toggle(),
            2 => self.state.edit(),
            4 => self.state.toggle_auto_select(),
            3 => {
                self.state.reset();
                self.state.change_language();
            }
            _ => return Err(E_INVALIDARG.into()),
        }
        Ok(())
    }
    fn GetIcon(&self) -> Result<HICON> {
        let name = if self.state.english.get() {
            "eng.ico"
        } else if self.state.engine.borrow().simplified() {
            "simC.ico"
        } else {
            "traC.ico"
        };
        let path = unsafe { crate::registration::installed_path(name)? };
        let file = HSTRING::from_wide(&path);
        unsafe { LoadImageW(None, &file, IMAGE_ICON, 16, 16, LR_LOADFROMFILE).map(|h| HICON(h.0)) }
    }
    fn GetText(&self) -> Result<BSTR> {
        Ok(if self.state.english.get() {
            "英"
        } else if self.state.engine.borrow().simplified() {
            "简"
        } else {
            "繁"
        }
        .into())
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
