# Windows 原生小麥注音與安裝 EXE

分支：wt/win-ime
可寫路徑：native/,installer/,.claude/feature-scope/,.claude/land-check,.gitattributes,.gitignore,.gitmodules,README.md,package.json,scripts/,src/,tests/,vendor/McBopomofoWeb

## 需求與驗收
在 Windows 用台灣注音打字，首次繁體，可切簡體、搜尋和插入個人話術。安裝包包含原生 TSF 與詞庫，使用時不需要 Node、PIME 或 Rust 工具鏈。

## 口徑與契約
- 既有 %APPDATA%/PIME/Wheat/mode.txt、phrases.txt 格式不變。簡繁切換立即保存，下次啟用讀回。Shift 切英文。話術只填入文字。
- native/engine 為獨立 Rust 2021 crate wheat_engine。公開 Engine::new(dir: std::path::PathBuf) -> Self，wants(&self, vk: u16, shift: bool, ctrl: bool) -> bool，press(&mut self, vk: u16, shift: bool, ctrl: bool) -> Option<String>，clear(&mut self)，view(&self) -> String，simplified(&self) -> bool，toggle(&mut self)，edit(&self) -> std::io::Result<()>。vk 為 Windows 虛擬鍵，press 只回傳需要寫入的完整文字，view 為多行候選和組字，空字串隱藏。英文與 Shift 單按由宿主負責。介面不跨行程。
- 安裝器使用 Inno Setup，獨立 GUID，解除安裝保留使用者檔案。系統輸入法切換由使用者決定。

## 派工與影響
- [x] 引擎包 native/engine/，獨立測試注音、詞庫、簡繁、話術和檔案讀回。
- [x] 主執行者 native/src/、native/Cargo.toml、native/Cargo.lock，TSF、文字插入、候選、選單與註冊。
- [x] 主執行者 installer/、README.md、.claude/land-check，打包與檢查。
- [-] 不做：資料庫、網路與帳號流程，沿用每位使用者的本機檔案。
## 邊界
不在開發機註冊 DLL 或修改系統輸入法。以隔離 COM 和按鍵測試驗收，說明未驗證的桌面項目。依追加需求參考 ReplyNest 的焦點保護，完成後發布 GitHub 公開原始碼與 EXE。
## 舊旗標盤點
舊版 src/ime.js、src/storage.js 讀寫簡繁偏好，沒有資料庫旗標。原生版沿用格式，不移除舊版。
