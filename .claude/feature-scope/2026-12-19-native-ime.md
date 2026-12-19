# Windows 原生句翎注音與安裝 EXE

分支：wt/win-ime
可寫路徑：native/,installer/,.claude/feature-scope/,.claude/land-check,.github/workflows/,.gitattributes,.gitignore,.gitmodules,README.md,assets/icon.svg,package.json,scripts/,src/,tests/,vendor/McBopomofoWeb

## 需求與驗收
### v0.6.0 引擎更新及工作列選單
- [ ] GitHub Actions 驗收 Windows、產出並留存 EXE。僅在授權後，以本機不可匯出金鑰簽署已通過的相同提交產物，再由獨立發布工作核對 SHA、受信任分支、版本與簽章，發布正式版。一般測試與外來 PR 不提供寫入權限。
- 預審採納：先通過受保護欄位檢查才啟動或送鍵。限繼承清單，父程序僅同步權限，跨架構定寬資料，序號與逾時失效，無待處理鍵才換版，撤銷時終止工作程序。
- [x] 原生 TSF 保留焦點、密碼欄保護、插字和內建備援引擎。以獨立 Rust 背景程序執行輸入、詞庫、選字、話術、候選窗。每個服務獨立匿名共用記憶體與事件，只繼承指定控制代碼，不傳字串到命令列、不寫輸入紀錄、無網路。
- [x] Windows 安裝路徑只讀既有 HKLM，檔名 JuLingEngine-版本.exe。版本與協定 v1 握手完成才能交接。僅於無組字、選字或話術時切換。失焦清空；無法啟動走本機備援。異常不重送、限時等待、父程序結束時釋放。驗證舊程序存活時的交接與故障。
- [x] 右鍵使用 Windows TSF 工作列輸入模式圖示及現有選單命令，顯示目前簡繁、全半形及引擎版本。既有設定位置不變，開始功能表繼續可用。
- [x] 整合 x86/x64、版本檢查、診斷、安裝與解除、README。v0.5.0 及更早版本首次過渡需重開載入舊元件的軟體，底層介面變動亦同。發布 v0.6.0 並驗證更新。
### v0.5.0 句翎設定與檢查更新
- [x] 舊話術檔混有錯行或重複代碼時，僅第一筆有效代碼可用。編輯器標示待修正，自動建議新代碼，首次寫入前備份完整原始檔，未修正內容不得意外啟用。
- [x] 全半形只作用於中文標點，預設半形。選單、一般頁、Shift + 空白鍵共用個人 width.txt，在啟用或取得焦點時讀回，畫面標出目前狀態。Model 增加 full_width: bool 與 save_full_width: fn(bool) -> Result<(), String>。
- [x] Windows 輸入法選單、開始功能表可開啟設定。一般與選字使用原有 mode.txt、autoselect.txt，各開關即時儲存。話術庫沿用原編輯器。診斷僅列仍使用較早版句翎或小麥的程式名稱及版本，絕不關閉程式。關於與更新可手動檢查並沿用下載驗簽及確認。
- [x] 設定視窗在 native/editor/src/settings.rs 及同名子目錄實作。入口為 pub fn run(model: Model)，同模組定義 pub struct Model，全部欄位 pub，分別為 simplified: bool、auto_select: bool、version: String、source_version: Option<String>、save_simplified: fn(bool) -> Result<(), String>、save_auto_select: fn(bool) -> Result<(), String>、open_library: fn() -> Result<(), String>、diagnose: fn() -> Result<String, String>、check_update: fn() -> Result<String, String>。version 不含 v 前綴，source_version 為呼叫此視窗的輸入法版本（從開始功能表開啟為 None）。耗時操作另開執行緒，更新檢查自身會顯示安裝確認。
- [x] 主執行者負責接線及其餘檔案，核對同使用者存取、手動更新各狀態、舊版辨識、32/64 位元、安裝移除及發版。只新增標點偏好，未新增網路端點。
- [x] 安裝程式、圖示與應用程式清單採用句翎名稱。Windows 搜尋有設定與話術庫兩個入口。檢查隔離安裝的捷徑目標、參數與移除結果。

### v0.4.1 升級與重裝
- 原生版與相容版的注音組字和候選都保留繁體，只在提交給輸入框時依模式轉換。核對手動選字、標點提交與繁體模式。話術預覽仍顯示實際填入內容。
- 同一個 AppId 及輸入法識別碼，每次安裝把 DLL、圖示、話術庫與更新程式放在同一個新目錄。測試舊檔被鎖定時連續安裝兩次。
- 一般安裝只為目前桌面使用者加入句翎並設為預設。卸載移除該鍵盤，保留其他鍵盤及使用者話術。鎖定檔由 Windows 重開機時移除。
- 單按左右 Shift 切換中英，組合鍵不誤切，失焦取消。用兩種架構的 TSF 探針檢查。

### v0.4.0 圖形話術庫
- [x] 匯入由使用者自行選檔，預覽新增與重複筆數，確認才一次寫入。重複代碼或相同內容保留原有，讀檔錯誤與取消不改動。個人範本永不納入公開專案。
- [x] 選單、Ctrl + Shift + 分號、開始功能表共用獨立 Windows 編輯器，原本的話術檔與載入時機不變。
- [x] 新增、搜尋、複製、編輯、確認刪除。標題與內容必填，預填不重複的可改代碼。儲存保護原檔，空清單可再新增。
- [x] native/editor 負責管理畫面，native/engine 共用讀寫邏輯，native/src 負責從輸入法開啟。桌面驗證只使用離屏或隱藏視窗與隔離資料。
- [x] 發布 v0.4.0 EXE 和簽章，以 v0.3.0 更新程式驗證下載。保留舊設定，沒有新增持久設定。

編輯器契約：native/editor/src/main.rs 宣告 mod library，使用 library::{Library, Entry}。Entry 可 Clone、Debug、PartialEq、Eq、Default，公開 code、title、text 三個 String。Library::open() -> Result<Self,String>，entries(&self) -> &[Entry]，suggest_code(&self) -> String，save(&mut self, index: Option<usize>, entry: Entry) -> Result<usize,String>，delete(&mut self, index: usize) -> Result<(),String>。索引以未篩選清單為準。編輯器與 UI 用 Rust 2021、windows 0.62.2。

### v0.3.0
v0.3.0 改名為句翎注音（JuLing IME）。公開倉庫為 JuLing-IME，安裝檔為 JuLing-IME-Setup.exe。保留 AppId、TSF 與 PIME 識別碼及原本的使用者目錄。
## v0.3.0 追加範圍
- [x] 只在未送出的組字中依前後文重排同音詞，保護手動選字。預設開啟，選單切換後保存至個人資料夾的 autoselect.txt，啟用與重新取得焦點時讀取，不儲存輸入內容。
- [x] 候選窗由 native/src/popup.rs 負責，沿用 Popup::show(&self, text: &str, at: Option<POINT>) 與 hide，首行組字，後續行「▶ 1. 詞」或「  2. 詞」。直排、深淺色、反白、縮放、夾限、不搶焦點。獨立測試。
- [x] 原生更新程式獨立於 TSF，登入檢查 GitHub 正式版，僅下載較新、名稱正確且可驗證 SHA-256 的安裝檔，確認才安裝，失敗時不影響輸入法。測試版本、資產、雜湊與拒絕更新。
- [x] 安裝註冊登入啟動，移除時撤銷。文件及發版附下載與完整性驗證。無新業務資料、設定層或遠端寫入。
- [x] 更新路徑預審與交付審查。
在 Windows 用台灣注音打字，首次繁體，可切簡體、搜尋和插入個人話術。安裝包包含原生 TSF 與詞庫，使用時不需要 Node、PIME 或 Rust 工具鏈。

## 口徑與契約
- 既有 %APPDATA%/PIME/Wheat/mode.txt、phrases.txt 格式不變。簡繁切換立即保存，下次啟用讀回。Shift 切英文。話術只填入文字。
- native/engine 為獨立 Rust 2021 crate juling_engine。公開 Engine::new(dir: std::path::PathBuf) -> Self，wants(&self, vk: u16, shift: bool, ctrl: bool) -> bool，press(&mut self, vk: u16, shift: bool, ctrl: bool) -> Option<String>，clear(&mut self)，view(&self) -> String，simplified(&self) -> bool，toggle(&mut self)，edit(&self) -> std::io::Result<()>。vk 為 Windows 虛擬鍵，press 只回傳需要寫入的完整文字，view 為多行候選和組字，空字串隱藏。英文與 Shift 單按由宿主負責。介面不跨行程。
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
