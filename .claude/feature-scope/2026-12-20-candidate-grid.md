# candidate-grid — 影響範圍表
需求：使用者選字時可用右方向鍵展開多欄候選。
驗收：按 ↓ 選字，候選超過九項時按 → 展開，跨欄選字只修改游標指定位置。
分支：wt/dedupe
可寫路徑：native/、README.md、.claude/feature-scope/、package.json、installer/JuLing.iss、installer/notes/v0.7.6.md

## 口徑
- 僅限這次選字的暫時狀態。直排一般選字超過九項時 → 或 Tab 展開，原反白不動。每欄九筆，最多三欄，每次只顯示當前組最多 27 筆。
- 展開時沿用既有選字行格式，第一個候選前多一整行 ASCII 控制字元 U+001E 接 GRID，前方可有組字行。順序先由上至下再往右，同一欄編號 1 到 9。全組只有一筆有 ▶，它所在的欄顯示數字，其餘只顯示文字。組字及提示保留。
- 展開後 ↑↓ 逐項、←→ 換欄、第一欄 ← 收合、Page Up / Page Down 翻組、數字選當前欄、Enter 採用、Esc 關閉選字保留原句。重開回到原先偏好。話術、原本橫排與組字中段游標不變。
## 派工
- 主執行緒負責引擎、背景程序整合與說明，Opus 負責既有 Windows 候選窗繪製與版面測試，兩端共用上述文字格式。本機鍵盤與排版修改，不適用 L4 審查。
## 資料層
- [-] 不做：無新增設定、個人資料或通訊版本。
## 後端
- [x] native/engine/src/{lib,composition,candidates}.rs 及 native/engine/tests/keys.rs，驗證展開、跨欄、取消與選字記憶。
## 前端
- [x] native/src/popup/ 解析候選、排列三欄、縮放及邊界測試。
- [x] native/src/bridge/client/tests.rs 驗證背景引擎切換和實際候選窗。
## 配置與文件
- [x] README.md 說明按鍵及顯示條件。
- [x] package.json、native 各 Cargo 版本、installer/JuLing.iss 及 installer/notes/v0.7.6.md 同步 v0.7.6。
## 舊旗標盤點
- native/engine/src/lib.rs 的 horizontal、prediction_cursor 及 phrases 為既有顯示與選字分支，原本行為獨立保留。
