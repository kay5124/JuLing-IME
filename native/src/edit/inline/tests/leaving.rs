use super::*;
use crate::{bridge::Runtime, service::Tip};
use juling_engine::Engine;

const ZHONG: [u16; 4] = [53, 74, 191, 32];
const GUO: [u16; 4] = [69, 74, 73, 54];
const DOWN: u16 = 40;

#[derive(Clone, Copy, Debug)]
enum Leave {
    Focus,
    HostTerminates,
    LanguageMenu,
}

pub(super) unsafe fn check_leaving(ctx: &ITfContext, client: u32, doc: &Document) -> Result<()> {
    let dir = std::env::temp_dir().join(format!("juling-leaving-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let try_leaving = |keys: &[u16], simplified, password: bool, leave, kept: &str| -> Result<()> {
        let (sink, state) = Tip::test_keys(client);
        state.engine.replace(Runtime::new(dir.clone()));
        if state.engine.borrow().simplified() != simplified {
            state.engine.borrow_mut().change(Engine::toggle);
        }
        doc.selection.set(TS_SELECTION_ACP {
            acpStart: 1,
            acpEnd: 1,
            ..Default::default()
        });
        let before = String::from_utf16_lossy(&doc.text.borrow());
        for vk in keys {
            state.engine.borrow_mut().press(*vk, false, false)?;
        }
        let preview = state.engine.borrow().preedit().unwrap();
        let (target, live) = (ctx.clone(), state.clone());
        let start: ITfEditSession = Step(Box::new(move |ec| {
            let range = selection(&target, ec)?;
            let inline = Inline::start(&target, ec, &range, &live).ok_or(E_FAIL)?;
            live.inline.replace(Some(inline.clone()));
            inline.update(ec, &preview).map(|_| ())
        }))
        .into();
        ctx.RequestEditSession(client, &start, TF_ES_SYNC | TF_ES_READWRITE)?
            .ok()?;
        assert_ne!(String::from_utf16_lossy(&doc.text.borrow()), before);
        doc.scope.set(password.then_some(IS_PASSWORD));
        match leave {
            Leave::Focus => sink.OnSetFocus(false)?,
            Leave::HostTerminates => ctx
                .cast::<ITfContextOwnerCompositionServices>()?
                .TerminateComposition(None)?,
            Leave::LanguageMenu => state.settle(),
        }
        doc.scope.set(None);
        let mut expected: Vec<char> = before.chars().collect();
        expected.splice(1..1, kept.chars());
        assert_eq!(
            String::from_utf16_lossy(&doc.text.borrow()),
            expected.into_iter().collect::<String>(),
            "{leave:?} keys={keys:?} simplified={simplified} password={password}"
        );
        assert!(state.inline.borrow().is_none() && !state.engine.borrow().active());
        Ok(())
    };
    let choosing = [&ZHONG[..], &[DOWN]].concat();
    for leave in [Leave::Focus, Leave::HostTerminates, Leave::LanguageMenu] {
        try_leaving(&ZHONG, false, false, leave, "中")?;
        try_leaving(&choosing, false, false, leave, "中")?;
        try_leaving(&GUO, true, false, leave, "国")?;
        try_leaving(&ZHONG[..2], false, false, leave, "ㄓㄨ")?;
        try_leaving(&ZHONG, false, true, leave, "")?;
    }
    std::fs::remove_dir_all(&dir).unwrap();
    Ok(())
}
