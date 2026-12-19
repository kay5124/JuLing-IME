pub const CURRENT: u8 = 0;
pub const FAILED: u8 = 1;
pub const DEFERRED: u8 = 2;
pub const INSTALLED: u8 = 3;

pub fn message(code: u8) -> Result<String, String> {
    match code {
        CURRENT => Ok("已是最新版本。".into()),
        DEFERRED => Ok("未安裝更新，下次可再檢查。".into()),
        INSTALLED => Ok("更新已完成。請重新開啟句翎設定，在「診斷」查看仍使用舊版的程式。".into()),
        _ => Err("無法完成更新，請檢查網路或稍後再試。".into()),
    }
}
