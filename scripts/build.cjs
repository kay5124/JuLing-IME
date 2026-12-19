const fs = require("node:fs");
const path = require("node:path");
const root = path.resolve(__dirname, "..");
const upstream = path.join(root, "vendor/McBopomofoWeb");
const output = path.join(root, "dist/Wheat");
process.chdir(upstream);
const webpack = require("../vendor/McBopomofoWeb/node_modules/webpack");
const config = require("../vendor/McBopomofoWeb/webpack.config.pime.js");
const source = path.join(root, "src");
config.entry = path.join(source, "ime.js");
config.context = upstream;
config.output.path = output;
config.node = { __dirname: false, __filename: false };
config.module.rules[0].use[1].options.compilerOptions.declaration = false;
config.module.rules[0].use[1].options.compilerOptions.declarationMap = false;
config.resolve.modules = [path.join(upstream, "node_modules"), "node_modules"];
config.module.rules.push({
  test: /\.js$/,
  include: source,
  use: config.module.rules[0].use[0]
});
webpack(config, (error, stats) => {
  if (error) throw error;
  if (stats.hasErrors()) throw new Error(stats.toString({all: false, errors: true}));
  const assets = path.join(upstream, "output/pime");
  const manifest = require(path.join(assets, "ime.json"));
  Object.assign(manifest, {
    guid: "{3488368D-B46A-42C6-9AA8-892270ABE8C0}",
    name: "小麥注音・話術",
    version: require("../package.json").version,
    configTool: "", configToolParams: "", configToolDir: ""
  });
  fs.writeFileSync(path.join(output, "ime.json"), JSON.stringify(manifest, null, 2));
  for (const asset of ["icons", "icon.ico"]) {
    fs.cpSync(path.join(assets, asset), path.join(output, asset), { recursive: true });
  }
  fs.copyFileSync(path.join(upstream, "LICENSE.txt"), path.join(output, "McBopomofo-LICENSE.txt"));
  const dependencies = ["chinese_convert", "dayjs", "lunar-typescript", "lodash", "core-js"];
  const notices = dependencies.map(name => {
    const license = fs.readFileSync(path.join(upstream, "node_modules", name, "LICENSE"), "utf8");
    return name + "\n\n" + license;
  });
  fs.writeFileSync(path.join(output, "ThirdPartyNotices.txt"), notices.join("\n\n"));
  console.log(stats.toString({all: false, warnings: true, assets: true}));
});
