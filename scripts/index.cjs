const fs = require("node:fs");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
const ts = require("../vendor/McBopomofoWeb/node_modules/typescript");

const root = path.join(__dirname, "..");
const cache = path.join(root, "node_modules", ".juling");
fs.mkdirSync(cache, {recursive: true});
const exe = path.join(cache, process.platform === "win32" ? "readings.exe" : "readings");
const localRust = path.join(root, "node_modules/rustup-home/toolchains/stable-x86_64-pc-windows-msvc/bin/rustc.exe");
const rustc = process.env.RUSTC || (fs.existsSync(localRust) ? localRust : "rustc");
const run = (name, args) => execFileSync(name, args, {cwd: root, windowsHide: true, stdio: "inherit"});
if (process.argv.includes("--test")) {
  run(rustc, ["--edition=2021", "--test", "tests/reading.rs", "-o", exe]);
  run(exe, []);
} else {
  run(rustc, ["--edition=2021", "-O", "src/readings.rs", "-o", exe]);
  const file = path.join(root, "vendor/McBopomofoWeb/src/McBopomofo/WebData.ts");
  const tree = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest);
  const literal = tree.statements[0].declarationList.declarations[0].initializer;
  if (!ts.isNoSubstitutionTemplateLiteral(literal)) throw new Error("上游字典格式變更");
  const rows = Object.entries(JSON.parse(literal.text))
    .filter(([key]) => !key.startsWith("_"))
    .map(([key, words]) => key + "\t" + words);
  const result = execFileSync(exe, [], {
    input: rows.join("\n"), encoding: "utf8", maxBuffer: 16 * 1024 * 1024, windowsHide: true
  });
  const index = Object.fromEntries(result.trimEnd().split("\n").map(row => row.split("\t")));
  if (index["稍"] !== "ㄕㄠ" || index["候"] !== "ㄏㄡ") throw new Error("話術注音索引不正確");
  const output = path.join(root, "dist/JuLing");
  fs.mkdirSync(output, {recursive: true});
  fs.writeFileSync(path.join(output, "readings.json"), JSON.stringify(index));
  console.log("話術注音索引", Object.keys(index).length, "筆");
}
