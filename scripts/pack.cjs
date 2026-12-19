const fs = require("node:fs");
const { execFileSync } = require("node:child_process");
const path = require("node:path");

const root = path.resolve(__dirname, "..");
const tar = path.join(process.env.SystemRoot, "System32", "tar.exe");
fs.copyFileSync(path.join(root, "native/target/x86_64-pc-windows-msvc/release/juling-editor.exe"),
  path.join(root, "dist/JuLing/JuLingEditor.exe"));
fs.copyFileSync(path.join(root, "README.md"), path.join(root, "dist/README.txt"));
execFileSync(tar, ["-a", "-cf", "JuLing-Windows.zip", "-C", "dist", "JuLing", "README.txt"],
  { cwd: root, windowsHide: true, stdio: "inherit" });
