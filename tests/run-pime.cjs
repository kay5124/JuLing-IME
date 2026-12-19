const path = require("node:path");
const { execFileSync } = require("node:child_process");

const runtime = path.resolve(__dirname, "../node_modules/PIME/node");
const output = execFileSync(path.join(runtime, "node.exe"),
  ["--expose-gc", path.join(__dirname, "pime.cjs"), runtime],
  {windowsHide: true, timeout: 15000, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"]});
process.stdout.write(output);
