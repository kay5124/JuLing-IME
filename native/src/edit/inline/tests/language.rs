use super::*;
use crate::{bridge::Runtime, menu::Menu, service::Tip};

#[derive(Default)]
struct Display {
    text: RefCell<String>,
    attempts: Cell<usize>,
    fail: Cell<bool>,
}

#[implement(ITfLangBarItemSink)]
struct Bar(ITfLangBarItemButton, Rc<Display>);

impl ITfLangBarItemSink_Impl for Bar_Impl {
    fn OnUpdate(&self, flags: u32) -> Result<()> {
        self.1.attempts.set(self.1.attempts.get() + 1);
        let required = TF_LBI_TEXT | TF_LBI_ICON;
        if self.1.fail.get() || flags & required != required {
            return Err(E_FAIL.into());
        }
        self.1
            .text
            .replace(unsafe { self.0.GetText()? }.to_string());
        Ok(())
    }
}

pub(super) unsafe fn check_language_bar(ctx: &ITfContext, client: u32) -> Result<()> {
    let (keys, state) = Tip::test_keys(client);
    let dir = std::env::temp_dir().join(format!("juling-bar-{}", std::process::id()));
    assert!(!dir.exists());
    state.engine.replace(Runtime::new(dir.clone()));
    let button: ITfLangBarItemButton = Menu::new(state.clone()).into();
    let source: ITfSource = button.cast()?;
    let display = Rc::new(Display::default());
    let sink: ITfLangBarItemSink = Bar(button.clone(), display.clone()).into();
    let subscribe = || source.AdviseSink(&ITfLangBarItemSink::IID, &sink);
    let test_letter = || {
        keys.OnTestKeyDown(ctx, WPARAM(85), LPARAM(0))
            .map(|v| v.as_bool())
    };
    let shown = || display.text.borrow().starts_with('英');
    let first = subscribe()?;
    state.change_language();
    assert!(shown() && !test_letter()?);
    display.fail.set(true);
    state.change_language();
    assert!(shown());
    display.fail.set(false);
    assert!(test_letter()?);
    assert!(!shown());
    let attempts = display.attempts.get();
    for _ in 0..5 {
        assert!(test_letter()?);
    }
    assert_eq!(display.attempts.get(), attempts);
    display.fail.set(true);
    state.change_language();
    for _ in 0..5 {
        assert!(!test_letter()?);
    }
    assert_eq!(display.attempts.get(), attempts + 2);
    source.UnadviseSink(first)?;
    display.fail.set(false);
    let second = subscribe()?;
    assert!(shown() && !test_letter()?);
    keys.OnSetFocus(false)?;
    display.text.replace(String::new());
    keys.OnSetFocus(true)?;
    assert!(shown() && !test_letter()?);
    state.change_language();
    {
        let mut engine = state.engine.borrow_mut();
        for vk in [53, 74, 191, 32, 16] {
            engine.press(vk, false, false)?;
        }
        assert!(engine.english_segment());
    }
    state.update_icon();
    assert!(shown());
    state.engine.borrow_mut().press(27, false, false)?;
    state.reset();
    assert!(!shown() && test_letter()?);
    source.UnadviseSink(second)?;
    assert!(!dir.exists());
    Ok(())
}
