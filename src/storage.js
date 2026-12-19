const fs = require("fs");
const path = require("path");
const childProcess = require("child_process");

const starter = [
  "# 每行一筆，使用 UTF-8 存檔。格式為 英文代碼|標題|繁體原文",
  "# 代碼可用英文字母、底線和連字號。內容可用 \\n 換行。",
  "hi|問候|您好，請問有什麼可以幫您的？",
  "wait|稍候|請稍候，我幫您確認。",
  "thanks|致謝|謝謝您的耐心等候。",
  ""
].join("\r\n");

function folder() {
  if (!process.env.APPDATA) throw new Error("找不到 Windows 使用者資料夾");
  const pime = path.join(process.env.APPDATA, "PIME");
  const wheat = path.join(pime, "Wheat");
  for (const dir of [pime, wheat]) {
    if (!fs.existsSync(dir)) fs.mkdirSync(dir);
  }
  return wheat;
}

function simplified() {
  const file = path.join(folder(), "mode.txt");
  return fs.existsSync(file) && fs.readFileSync(file, "utf8").trim() === "simplified";
}

function setSimplified(enabled) {
  fs.writeFileSync(path.join(folder(), "mode.txt"), enabled ? "simplified" : "traditional");
}

function fullWidth() {
  const file = path.join(folder(), "width.txt");
  return fs.existsSync(file) && fs.readFileSync(file, "utf8").trim() === "full";
}

function setFullWidth(enabled) {
  fs.writeFileSync(path.join(folder(), "width.txt"), enabled ? "full" : "half");
}

function phrasePath() {
  const file = path.join(folder(), "phrases.txt");
  if (!fs.existsSync(file)) fs.writeFileSync(file, "\ufeff" + starter, {flag: "wx"});
  return file;
}

function edit() {
  const editor = path.join(__dirname, "JuLingEditor.exe");
  childProcess.execFile(editor, [], { cwd: __dirname }, err => {
    if (err) console.error("無法開啟句翎話術庫", err.code);
  });
}

function readPhrases() {
  const file = phrasePath();
  if (fs.statSync(file).size > 1024 * 1024) throw new Error("話術檔超過 1 MB");
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  const entries = [];
  const used = new Set();
  let firstProblem = 0;
  lines.forEach((line, index) => {
    if (!line.trim() || line.trim()[0] === "#") return;
    const parts = line.split("|");
    const code = parts.shift().trim().toLowerCase();
    const title = (parts.shift() || "").trim();
    const text = parts.join("|").replace(/\\n/g, "\n");
    if (!/^[a-z_-]+$/.test(code) || !title || !text.trim() || /[\0\r]/.test(line) || used.has(code)) {
      if (!firstProblem) firstProblem = index + 1;
      return;
    }
    used.add(code);
    entries.push({code, title, text});
  });
  if (!entries.length && firstProblem) throw new Error("第 " + firstProblem + " 行待修正，請開啟「句翎話術庫」。");
  if (!entries.length) throw new Error("還沒有話術，請從「句翎話術庫」新增。");
  return entries;
}

module.exports = {simplified, setSimplified, fullWidth, setFullWidth, edit, readPhrases};
