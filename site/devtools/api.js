"use strict";
const PARALLEL = 4;
const HOSTED = true;
const LIVE_BASE = "http://127.0.0.1:47822";
const NEEDS = "This page reads the game on your own computer and needs a desktop browser with WebAssembly and module workers, such as a current Chrome, Edge or Firefox.";
const JSPI = typeof WebAssembly === "object" && typeof WebAssembly.Suspending === "function" && typeof WebAssembly.promising === "function";
const IN_PLACE = JSPI && typeof window.showDirectoryPicker === "function";
const W = { worker: null, seq: 0, waits: new Map(), dropped: new Map(), game: "", update: "", mods: [] };

async function said(r) {
  let e = `the viewer answered ${r.status}`;
  try { e = (await r.json()).error || e; } catch { e = `the viewer answered ${r.status}`; }
  return new Error(e);
}
function stopped(text) {
  for (const w of W.waits.values()) w.bad(new Error(text));
  W.waits.clear();
}
async function dropAnswer(d) {
  const { serve_entry } = await import("../remote.js");
  try { W.worker.postMessage({ fs_reply: d.fs_ask, ok: true, data: await serve_entry(W.dropped.get(d.root), d) }); }
  catch (e) { W.worker.postMessage({ fs_reply: d.fs_ask, ok: false, message: String((e && (e.message || e.name)) || e) }); }
}
function worker() {
  if (W.worker) return W.worker;
  if (typeof WebAssembly !== "object" || typeof Worker !== "function") throw new Error(NEEDS);
  W.worker = new Worker(new URL("../worker.js?program=ootrr-devtools", document.baseURI), { type: "module" });
  W.worker.onmessage = e => {
    if (e.data.fs_ask) { dropAnswer(e.data); return; }
    const w = W.waits.get(e.data.id);
    if (!w) return;
    W.waits.delete(e.data.id);
    if (e.data.ok) w.ok(e.data); else w.bad(new Error(`The map viewer failed. ${e.data.message}`));
  };
  W.worker.onerror = e => stopped(`The map viewer stopped. ${e.message || ""}`.trim());
  return W.worker;
}
function call(d) {
  return new Promise((ok, bad) => {
    const w = worker(), id = ++W.seq;
    W.waits.set(id, { ok, bad });
    w.postMessage({ id, ...d });
  });
}
async function ask(method, path, body) {
  const r = await call({ op: "req", method, path, body: body === undefined ? null : JSON.stringify(body) });
  if (r.status < 200 || r.status > 299) throw await said(new Response(r.body, { status: r.status }));
  return r.body;
}
const json = b => JSON.parse(new TextDecoder().decode(b));
async function get(url, kind = "json") {
  const b = await ask("GET", url);
  return kind === "json" ? json(b) : b.slice().buffer;
}
async function post(url, body) { return json(await ask("POST", url, body)); }
function unpackTiles(buf) {
  const dv = new DataView(buf), out = [], text = new TextDecoder();
  for (let o = 0; o < buf.byteLength;) {
    const n = dv.getUint32(o, true), ok = dv.getUint32(o + 4, true), len = dv.getUint32(o + 8, true);
    const id = text.decode(new Uint8Array(buf, o + 12, n)), from = o + 12 + n;
    if (from + len > buf.byteLength) throw new Error("the tiles' answer is cut short");
    if (ok) out.push({ id, buf: buf.slice(from, from + len) });
    else out.push({ id, why: text.decode(new Uint8Array(buf, from, len)) });
    o = from + len;
  }
  return out;
}
async function openGame(game, update, mods) {
  const args = ["ootrr-devtools", "--stdio", ...(update ? ["--update", update] : []), ...mods.flatMap(m => ["--mod", m]), game];
  await call({ op: "args", args });
  const info = await get("/api/info");
  if (!info.open) throw new Error(info.why || "that game can't be opened");
  return info;
}
async function readModSeed(i) { return (await get("/api/mod-seed?mod=" + i)).seed; }
function choose(dir, accept) {
  return new Promise(ok => {
    const input = el("input", { type: "file" });
    if (dir) { input.webkitdirectory = true; input.multiple = true; }
    if (accept) input.accept = accept;
    input.style.display = "none";
    const done = files => { input.remove(); ok(files); };
    input.addEventListener("change", () => done([...input.files]));
    input.addEventListener("cancel", () => done([]));
    document.body.append(input);
    input.click();
  });
}
async function pickFolder(kind) {
  if (IN_PLACE) {
    let h;
    try { h = await window.showDirectoryPicker({ id: `ootrr-devtools-${kind}`, mode: "read" }); } catch (e) { if (e.name === "AbortError") return ""; throw e; }
    await call({ op: "mount_handle", at: `/${kind}/${h.name}`, handle: h });
    return `/${kind}/${h.name}`;
  }
  const files = await choose(true);
  if (!files.length) return "";
  const rel = f => f.webkitRelativePath || f.name, top = rel(files[0]).split("/")[0];
  await call({ op: "mount_files", at: `/${kind}/${top}`, entries: files.map(f => [rel(f).split("/").slice(1).join("/"), f]) });
  return `/${kind}/${top}`;
}
async function pickPackage(kind) {
  const [f] = await choose(false, ".nup,.nx");
  if (!f) return "";
  await call({ op: "mount_files", at: `/${kind}-package`, entries: [[f.name, f]] });
  return `/${kind}-package/${f.name}`;
}
function hostedGame(box, info) {
  const why = para(info.why || "", "warn");
  const open = async () => {
    if (!W.game) { why.textContent = "Choose the game first."; return; }
    why.textContent = "opening...";
    try { await openGame(W.game, W.update, W.mods); why.textContent = ""; await begin(); } catch (e) { why.textContent = e.message; }
  };
  const set = async (path, put) => { if (path) { put(path); await open(); } };
  const pick = (text, run, put) => button(text, async () => { try { await set(await run(), put); } catch (e) { why.textContent = e.message; } });
  const game = p => { W.game = p; }, update = p => { W.update = p; }, mod = p => { W.mods = [...W.mods, p]; };
  const out = [para(info.open ? `Open: ${info.game}` : "Choose the extracted game, or a .nup or .nx package. Nothing is uploaded.", "soft"),
    el("div", { className: "row" }, pick("Game folder", () => pickFolder("game"), game), pick("Game package", () => pickPackage("game"), game)),
    el("div", { className: "row" }, pick("Update folder", () => pickFolder("update"), update), pick("Update package", () => pickPackage("update"), update)),
    el("div", { className: "row" }, pick("Add a mod", () => pickFolder(`mod${W.mods.length}`), mod), button("No mods", () => { W.mods = []; open(); }))];
  if (JSPI) {
    const drop = para("Or drop the game's romfs folder here. It's read only as needed.", "soft");
    drop.addEventListener("dragover", e => { e.preventDefault(); e.dataTransfer.dropEffect = "copy"; });
    drop.addEventListener("drop", async e => {
      e.preventDefault();
      const item = [...e.dataTransfer.items].find(i => i.kind === "file"), entry = item && item.webkitGetAsEntry();
      if (!entry || !entry.isDirectory) { why.textContent = "Drop a folder. A package is chosen with Game package."; return; }
      const root = ++W.seq, at = `/game/${entry.name}`;
      W.dropped.set(root, entry);
      try { await call({ op: "mount_entry", at, root, name: entry.name }); await set(at, game); } catch (x) { why.textContent = x.message; }
    });
    out.push(drop);
  }
  box.replaceChildren(...out, why);
}
