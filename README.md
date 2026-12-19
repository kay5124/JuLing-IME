# 小麥注音・話術（Windows）

用台灣標準注音打字。第一次使用是繁體，按 Ctrl + Shift + G 切換簡體，候選和輸出一起變更。切換前先完成選字或按 Esc 取消。下次使用會記住上次的選擇。

## 安裝

1. 在 Windows 語言設定加入「中文（繁體，台灣）」。
2. 從 https://github.com/EasyIME/PIME/releases 安裝官方 PIME，安裝時勾選至少一種 Node 輸入法。壓縮檔只含輸入法模組。
3. 解壓縮，把整個 Wheat 資料夾放進 PIME 的 node\input_methods。請確認檔案位置是 `C:\Program Files (x86)\PIME\node\input_methods\Wheat\ime.json`。如果 PIME 裝在別處，請依實際路徑調整。
4. 用系統管理員身分開啟命令提示字元，依照小麥官方 PIME 說明執行以下指令。

   `regsvr32 "C:\Program Files (x86)\PIME\x86\PIMETextService.dll"`

5. 在系統匣的 PIME Launcher 選「重新啟動」，再按 Win + 空白鍵選「小麥注音・話術」。若清單沒出現，請到繁體中文的語言選項新增鍵盤。
6. 在記事本先打「中國」，切換簡體再打一次，應看到「中国」。按 Shift 切換中英文，工作列圖示顯示目前模式。

## 快速填入話術

1. 在中文模式下，完成組字後按 Ctrl + 分號，或連打兩次半形分號。單次分號照常輸入「ㄤ」。
2. 打英文代碼，例如 `wait`。也可以按 Tab，直接打標題的注音，不用聲調。例如「稍候」打 ㄕㄠ（G、L）就能篩選。
3. 用 ↑↓ 移動、Page Up／Page Down 翻頁，按 Enter 或空白鍵填入。代碼模式也能按 1–9 選當頁話術。按 Esc 取消。選取只填文字，請自行確認再送出。

試打 `;;wait` 再按 Enter，繁體會填入「請稍候，我幫您確認。」，簡體會填入「请稍候，我帮您确认。」。

## 編輯自己的話術

從輸入法設定選單選「編輯話術庫…」，用記事本修改後以 UTF-8 存檔，關閉清單再叫出即可。每行一筆，用半形直線隔開代碼、標題和繁體原文。

    hi|問候|您好，請問有什麼可以幫您的？
    wait|稍候|請稍候，我幫您確認。

代碼可含英文字母、底線、連字號，忽略大小寫且不可重複。內容可用 `\n` 換行。以 # 開頭的行會略過。話術檔上限 1 MB。簡體模式會轉換預覽和填入文字，繁體模式使用檔案原文。專有名詞和一字多義請在送出前確認。

每位 Windows 使用者各自保存。話術檔為 `%APPDATA%\PIME\Wheat\phrases.txt`，簡繁偏好為同目錄的 `mode.txt`。兩者都是明文，請勿存放密碼或個人敏感資料。此版本沒有雲端同步。

## 從原始碼建置

這是以 https://github.com/openvanilla/McBopomofoWeb 核心製作的非官方 Windows 擴充版，使用獨立的 PIME 識別碼。保留上游授權，使用自己的 Windows 按鍵和話術處理。這一版聚焦標準注音，沒有移植 macOS 的完整設定面板。

Rust 在建置時從小麥字典選出常用讀音和多音詞例外，產生話術搜尋索引。執行時由 PIME 載入小麥核心，第一次使用注音搜尋才讀索引。使用者不需要安裝 Rust。

1. 開發環境需要 Git、Node.js 24、Rust 穩定版和 Visual Studio C++ 建置工具。在專案根目錄執行 `npm run setup` 取得固定版本的上游和依賴。
2. 執行 `npm run check` 建置並測試產物。
3. 有官方 PIME 原始碼時，可用 `<PIME>\node\node.exe tests\pime.cjs <PIME>\node` 驗證 NIME 請求。測試使用暫存設定，不動個人話術。
4. 在 Windows 執行 `npm run pack:windows` 產生 Wheat-Windows.zip。
