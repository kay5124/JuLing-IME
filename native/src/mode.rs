//! 把中英與全半形寫到系統共用的欄位，其他程式（工作列指示、IMM32 查詢）才讀得到。
use super::*;
use crate::service::BarMode;
use windows::Win32::System::Variant::VARIANT;

/// 切到英文時輸入法仍在運作，所以一直是開啟；中英只看 NATIVE。
const OPEN: i32 = 1;

/// 只改句翎管的兩個旗標，其他旗標保留原值。
fn conversion(mode: BarMode, current: i32) -> i32 {
    let flag = |on: bool, bit: u32| if on { bit as i32 } else { 0 };
    let owned = flag(true, TF_CONVERSIONMODE_NATIVE | TF_CONVERSIONMODE_FULLSHAPE);
    (current & !owned)
        | flag(!mode.english, TF_CONVERSIONMODE_NATIVE)
        | flag(mode.full_width, TF_CONVERSIONMODE_FULLSHAPE)
}

unsafe fn read(field: &ITfCompartment) -> Option<i32> {
    let value = field.GetValue().ok()?;
    if value.is_empty() {
        return None;
    }
    i32::try_from(&value).ok()
}

/// 以欄位現值判斷要不要寫，沒變就不寫，避免多餘的變更通知。
unsafe fn write(
    fields: &ITfCompartmentMgr,
    client: u32,
    id: &GUID,
    next: impl FnOnce(i32) -> i32,
) -> Result<()> {
    let field = fields.GetCompartment(id)?;
    let current = read(&field);
    let next = next(current.unwrap_or(0));
    if current == Some(next) {
        return Ok(());
    }
    field.SetValue(client, &VARIANT::from(next))
}

pub(crate) fn publish(manager: &ITfThreadMgr, client: u32, mode: BarMode) -> Result<()> {
    unsafe {
        let fields: ITfCompartmentMgr = manager.cast()?;
        // 先寫中英再開啟，外部不會讀到「已開啟但中英還是舊的」。
        write(
            &fields,
            client,
            &GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION,
            |current| conversion(mode, current),
        )?;
        write(
            &fields,
            client,
            &GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,
            |_| OPEN,
        )
    }
}

#[cfg(test)]
mod tests;
