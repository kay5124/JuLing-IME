//! 句翎注音的個人設定與話術庫。更新交由獨立更新程式處理。
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod diagnostics;
#[path = "../../src/installed.rs"]
mod installed;
mod library;
mod preferences;
mod ui;
#[path = "../../update_result.rs"]
mod update_result;

fn main() {
    ui::run();
}
