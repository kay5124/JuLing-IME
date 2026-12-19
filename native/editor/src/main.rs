//! 句翎注音的話術庫視窗。只讀寫本機話術檔，不連網、不使用剪貼簿。
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod library;
mod ui;

fn main() {
    ui::run();
}
