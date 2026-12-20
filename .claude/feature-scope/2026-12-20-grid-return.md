# grid-return — 影響範圍表
需求：橫排也能展開候選，跨頁往左回到上一頁第三欄。
驗收：選字超過九項時直排按 → 展開，橫排按 ↓ 展開。直排第三欄 → 再 ←、橫排第三列 ↓ 再 ↑ 保持展開並回到原字，末組不足九項也能返回。
分支：wt/dedupe
可寫路徑：native/、README.md、.claude/feature-scope/、package.json、installer/JuLing.iss、installer/notes/v0.7.7.md

## 口徑
- 第一頁第一欄按 ← 或第一列按 ↑ 收合。沿用既有 GRID 格式和 horizontal 偏好。直排每欄九項由上往下、最多三欄。橫排每列九項由左往右、最多三列。數字只顯示在反白所在欄或列。不變更組字、話術和預測的操作。
## 派工
- 主執行緒負責按鍵與整合，Opus 負責橫排視窗及排版測試。
## 資料層
- [-] 不做：無設定變更或資料搬移。
## 後端
- [x] native/engine/src/ 和 native/engine/tests/keys.rs 驗證跨頁與短欄返回、重新讀取橫排偏好。
## 前端
- [ ] native/src/popup/ 橫排三列及縮放驗證。
- [x] native/src/bridge/client/tests.rs 驗證兩種排列的實際候選窗展開與收合。
## 配置與文件
- [x] README.md、package.json、native 各 Cargo 版本、installer/JuLing.iss 及 installer/notes/v0.7.7.md 同步說明及版本。
## 舊旗標盤點
- horizontal 保留單列排列偏好，expanded 僅限本次選字。
