import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..");
const assets = join(repo, "web", "assets");
const args = process.argv.slice(2);
const flag = (k, d) => {
  const i = args.indexOf(k);
  return i >= 0 ? args[i + 1] : d;
};
const wasm = flag("--wasm", join(repo, "target", "wasm32-wasip1", "release", "ootrr.wasm"));
const devtools_wasm = flag("--devtools-wasm", join(dirname(wasm), "ootrr-devtools.wasm"));
const out = flag("--out", join(here, "dist"));
const SOURCE = "https://github.com/ootrando/ootrr";
const MODS = "/zip/mods";

if (!existsSync(wasm)) {
  console.error(`no ${wasm}. Run: cargo build --release -p ootrr --target wasm32-wasip1`);
  process.exit(1);
}

function edit(p, f) {
  const before = readFileSync(p, "utf8").replace(/\r\n/g, "\n");
  const after = f(before);
  if (after === before) throw new Error(`${p} did not change, the page source moved on and make.mjs needs an update`);
  writeFileSync(p, after);
}

function must(text, find, put) {
  if (!text.includes(find)) throw new Error(`expected to find:\n${find}\nThe page source moved on, update site/make.mjs.`);
  return text.replaceAll(find, put);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
cpSync(assets, out, { recursive: true, filter: (p) => !/[\\/]fonts$/.test(p) && !/tracker[^\\/]*\.(html|css|js)$/.test(p) });
mkdirSync(join(out, "fonts"));
const fonts = {
  "cinzel.woff2": "cinzel-latin-wght-normal.woff2",
  "garamond.woff2": "eb-garamond-latin-wght-normal.woff2",
  "garamond-italic.woff2": "eb-garamond-latin-wght-italic.woff2",
  "inter.woff2": "inter-latin-wght-normal.woff2",
  "space-grotesk.woff2": "space-grotesk-latin-wght-normal.woff2",
  "jetbrains-mono.woff2": "jetbrains-mono-latin-wght-normal.woff2",
};
for (const [to, from] of Object.entries(fonts)) cpSync(join(assets, "fonts", from), join(out, "fonts", to));
for (const f of readdirSync(join(assets, "fonts")).filter((x) => x.startsWith("OFL-"))) cpSync(join(assets, "fonts", f), join(out, "fonts", f));

for (const f of ["api.js", "picker.js", "folders.js", "drop.js"]) cpSync(join(here, "web", f), join(out, "js", f));
const ROOT = ["worker.js", "host.js", "wasi.js", "zip.js", "remote.js"];
for (const f of ROOT) cpSync(join(here, f), join(out, f));
cpSync(wasm, join(out, "ootrr.wasm"));
for (const f of ["LICENSE", "NOTICE"]) if (existsSync(join(repo, f))) cpSync(join(repo, f), join(out, `${f}.txt`));

const js = (f) => join(out, "js", f);

edit(js("run.js"), (t) => must(t, "Check the server window.", "Reload the page and try again."));

edit(js("ap.js"), (t) => must(t, "Check the server window.", "Reload the page and try again."));

edit(js("config.js"), (t) => {
  let s = must(t, '  if (f.id === "game" || f.id === "mod" || f.id === "dev") {',
    `  if (f.id === "mod") return row(f, terms, h("p", { class: "muted" }, "In the browser the mod is built in memory on your computer and offered as a zip download when it is ready. Unzip it into the game's mod folder. In Lichii or Eden, right click the game and choose Open Mod Data Location."));
  if (f.id === "game" || f.id === "mod" || f.id === "dev") {`);
  s = must(s, "  return `${base}${base.endsWith(sep) ? \"\" : sep}${mid}${state.paths.name}`;", "  return `${state.paths.name}, in the zip`;");
  s = must(s, '  if (f.id === "n64_rom") {',
    `  if (f.id === "n64_rom") return null;
  if (f.id === "n64_rom") {`);
  s = must(s, '  if (f.id === "custom_music") {',
    `  if (f.id === "custom_music") return row(f, terms, h("p", { class: "muted" }, "Custom music needs the OOTRR app: the browser cannot read a folder of songs."));
  if (f.id === "custom_music") {`);
  s = must(s, 'import { pick_folder, pick_package } from "./picker.js";', 'import { pick_folder, pick_package } from "./picker.js";\nimport { drop_zone } from "./drop.js";');
  s = must(s, 'const el = row(f, terms, h("div", { class: "pathrow" }, inp, browse, pack), [out, upd && upd.el], stat);',
    'const el = row(f, terms, h("div", { class: "pathrow" }, inp, browse, pack), [out, f.id === "game" ? drop_zone(set) : null, upd && upd.el], stat);');
  return s;
});

edit(js("store.js"), (t) => {
  let s = must(t, 'paths: { game: "", update: "", mod: "", dev: "", merge: "", name: "OOTRR-<seed>", host: "eden" },', `paths: { game: "", update: "", mod: "${MODS}", dev: "", merge: "", name: "OOTRR-<seed>", host: "eden" },`);
  s = must(s, 'if (!["eden", "hookshot", "longshot", "nx2navi"].includes(state.paths.host)) state.paths.host = "eden";',
    `if (!["eden", "hookshot", "longshot", "nx2navi"].includes(state.paths.host)) state.paths.host = "eden";\n    state.paths.mod = "${MODS}";`);
  return s;
});

edit(js("menu.js"), (t) => must(t, 'h("a", { class: "mtab", href: tracker_link(), target: "_blank", rel: "noopener" }, "Tracker", icon("0 0 12 12", OUT, false)),', `h("a", { class: "mtab", href: tracker_link(), target: "_blank", rel: "noopener" }, "Tracker", icon("0 0 12 12", OUT, false)),\n    h("a", { class: "mtab", href: "${SOURCE}", target: "_blank", rel: "noopener" }, "Source", icon("0 0 12 12", OUT, false)),`));

for (const f of readdirSync(out).filter((x) => x.endsWith(".js") && !ROOT.includes(x))) {
  const p = join(out, f);
  const t = readFileSync(p, "utf8");
  if (t.includes('"/js/')) writeFileSync(p, t.replaceAll('"/js/', '"./js/'));
}
for (const f of readdirSync(join(out, "js")).filter((x) => x.endsWith(".js"))) {
  const p = js(f);
  const t = readFileSync(p, "utf8");
  if (t.includes('"/js/')) writeFileSync(p, t.replaceAll('"/js/', '"./'));
}
for (const f of readdirSync(out).filter((x) => x.endsWith(".css"))) {
  const p = join(out, f);
  writeFileSync(p, readFileSync(p, "utf8").replaceAll('url("/fonts/', 'url("fonts/'));
}
edit(join(out, "index.html"), (t) => {
  let s = t.replace(/(href|src)="\/(?!\/)/g, '$1="');
  s = must(s, "<title>OOTRR</title>", '<title>OOTRR Web</title>\n<link rel="icon" href="data:,">');
  return s;
});

if (existsSync(devtools_wasm)) {
  cpSync(join(repo, "devtools", "page"), join(out, "devtools"), { recursive: true });
  cpSync(join(here, "devtools", "api.js"), join(out, "devtools", "api.js"));
  cpSync(devtools_wasm, join(out, "ootrr-devtools.wasm"));
}

const left = [];
for (const f of readdirSync(out, { recursive: true }).filter((x) => /\.(js|html|css)$/.test(x))) {
  const t = readFileSync(join(out, f), "utf8");
  if (/["'(]\/(js|fonts)\//.test(t) || /(href|src)="\/[^/]/.test(t) || /["']\/tracker["']/.test(t)) left.push(f);
}
if (left.length) throw new Error(`root paths left in ${left.join(", ")}`);
console.log(`site written to ${out}`);
