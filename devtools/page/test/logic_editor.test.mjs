import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const editorPath = path.join(pageDir, "editor.js");
const appPath = path.join(pageDir, "app.js");
const htmlPath = path.join(pageDir, "index.html");

function makeMockDom() {
  const els = new Map();
  const docListeners = {};
  const winListeners = {};

  function makeNode(tag, id = "") {
    const handlers = {};
    const children = [];
    const attrs = {};
    const classSet = new Set();
    const node = {
      tagName: String(tag || "div").toUpperCase(),
      id,
      textContent: "",
      value: "",
      checked: false,
      disabled: false,
      hidden: false,
      isConnected: true,
      parentNode: null,
      style: {},
      dataset: {},
      children,
      childNodes: children,
      get className() {
        return [...classSet].join(" ");
      },
      set className(v) {
        classSet.clear();
        for (const c of String(v || "").split(/\s+/).filter(Boolean)) classSet.add(c);
      },
      classList: {
        add(c) { classSet.add(c); },
        remove(c) { classSet.delete(c); },
        contains(c) { return classSet.has(c); },
        toggle(c, force) {
          const on = force === undefined ? !classSet.has(c) : !!force;
          if (on) classSet.add(c); else classSet.delete(c);
          return on;
        }
      },
      setAttribute(k, v) {
        attrs[k] = String(v);
        if (k === "id") { node.id = String(v); els.set(node.id, node); }
        if (k === "class") node.className = String(v);
      },
      getAttribute(k) { return attrs[k]; },
      append(...kids) {
        for (const k of kids) {
          if (k === null || k === undefined) continue;
          if (typeof k === "object") k.parentNode = node;
          children.push(k);
        }
      },
      replaceChildren(...kids) {
        children.length = 0;
        node.append(...kids);
      },
      remove() {
        node.isConnected = false;
        if (node.parentNode) {
          const arr = node.parentNode.children;
          const idx = arr.indexOf(node);
          if (idx >= 0) arr.splice(idx, 1);
          node.parentNode = null;
        }
      },
      querySelector(sel) {
        if (!sel || !sel.startsWith(".")) return null;
        const cls = sel.slice(1);
        const stack = [...children];
        while (stack.length) {
          const cur = stack.shift();
          if (cur && cur.classList && cur.classList.contains(cls)) return cur;
          if (cur && cur.children) stack.push(...cur.children);
        }
        return null;
      },
      addEventListener(ev, fn) {
        (handlers[ev] = handlers[ev] || []).push(fn);
      },
      dispatch(ev, evtObj) {
        const list = handlers[ev] || [];
        let res;
        for (const fn of list) res = fn(evtObj || { target: node, preventDefault() {} });
        return res;
      }
    };
    if (id) els.set(id, node);
    return node;
  }

  const body = makeNode("body");
  body.dataset.tab = "map";

  const document = {
    body,
    getElementById: id => els.get(id) || null,
    querySelectorAll: () => [],
    createElement: tag => makeNode(tag),
    createTextNode: text => ({ textContent: String(text) }),
    addEventListener(ev, fn) { (docListeners[ev] = docListeners[ev] || []).push(fn); },
    dispatch(ev, evtObj) {
      for (const fn of docListeners[ev] || []) fn(evtObj || {});
    }
  };

  const window = {
    addEventListener(ev, fn) { (winListeners[ev] = winListeners[ev] || []).push(fn); },
    dispatch(ev, evtObj) {
      let res;
      for (const fn of winListeners[ev] || []) res = fn(evtObj || {});
      return res;
    }
  };

  return { els, makeNode, document, window };
}

function loadEditor(extra) {
  const dom = makeMockDom();
  for (const [id, tag] of [
    ["le-status", "span"],
    ["le-kind", "select"],
    ["le-area", "select"],
    ["le-file", "select"],
    ["le-ver", "select"],
    ["le-q", "input"],
    ["le-area-list", "datalist"],
    ["le-batch", "div"],
    ["le-selcnt", "span"],
    ["le-preview", "span"],
    ["le-pat", "input"],
    ["le-start", "input"],
    ["le-batch-area", "input"],
    ["le-apply-area", "button"],
    ["le-rename-area-btn", "button"],
    ["le-rename-area-panel", "div"],
    ["le-dangling-banner", "div"],
    ["le-table", "div"],
    ["le-drawer", "div"],
    ["unc-btn", "button"],
    ["unc-badge", "span"],
    ["unc-panel", "div"],
    ["map-ver-cnt", "span"],
    ["toast", "div"]
  ]) {
    dom.makeNode(tag, id);
  }

  const code = fs.readFileSync(editorPath, "utf8");
  const sandbox = {
    console,
    Math,
    Number,
    String,
    Array,
    Object,
    Set,
    Map,
    JSON,
    URLSearchParams,
    Error,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    devicePixelRatio: 1,
    document: dom.document,
    window: dom.window,
    ...(extra || {})
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "editor.js" });
  dom.document.dispatch("DOMContentLoaded");
  return { dom, sandbox, LE: dom.window.LogicEditor, CM: dom.window.CrossMap };
}

function stripStringsForCommentScan(src) {
  let out = "";
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    if (ch === "\"" || ch === "'" || ch === "`") {
      const q = ch;
      out += " ";
      i += 1;
      while (i < src.length) {
        if (src[i] === "\\") { i += 2; continue; }
        if (src[i] === q) { i += 1; break; }
        i += 1;
      }
      continue;
    }
    out += ch;
    i += 1;
  }
  return out;
}

test("page scripts and index.html contain zero unsafe sinks and zero comments", () => {
  const unsafePatterns = [
    /\binnerHTML\b/,
    /\bouterHTML\b/,
    /\binsertAdjacentHTML\b/,
    /\bdocument\.write\b/,
    /\beval\s*\(/
  ];
  for (const p of [editorPath, appPath]) {
    const raw = fs.readFileSync(p, "utf8");
    for (const pat of unsafePatterns) {
      assert.equal(pat.test(raw), false, path.basename(p) + " matched forbidden pattern " + pat);
    }
    const stripped = stripStringsForCommentScan(raw);
    assert.equal(stripped.includes("/*"), false, path.basename(p) + " must not contain block comments");
    const lines = stripped.split(/\r?\n/);
    for (const line of lines) {
      const cleaned = line.replace(/\/[^/\n]+\/[gimsuy]*/g, "");
      assert.equal(cleaned.includes("//"), false, path.basename(p) + " must not contain line comments: " + line);
    }
  }
  const html = fs.readFileSync(htmlPath, "utf8");
  assert.equal(html.includes("<!--"), false, "index.html must not contain HTML comments");
  const styleMatch = html.match(/<style>([\s\S]*?)<\/style>/);
  assert.ok(styleMatch, "index.html must contain style block");
  assert.equal(styleMatch[1].includes("/*"), false, "index.html CSS must not contain block comments");
});

test("Uncovered worklist filters default vs optional categories, sorts by room & pos, and pre-fills Create location", async () => {
  const fetchedUrls = [];
  const sampleItems = [
    {
      hash: "2002",
      gyaml: "Obj_Pot_01",
      category: "pot",
      pos: [10, 0, 5],
      room: 2,
      banc_file: "Banc/ShadowTemple/ShadowTemple_Adult_Dynamic.bcett.byml.zs",
      drop: { single_drop: true, base_drop_actor: "Obj_MagicJar_Small", base_drop_names: ["Small Magic Jar"], drop_source: "Drop__DropTable", drop_table: "DropTable_ResourceSupply_00" },
      region: "Shadow Temple Beginning"
    },
    {
      hash: "1001",
      gyaml: "Obj_RupeeToken_Silver",
      category: "silver_rupee",
      pos: [1, 0, 1],
      room: 0,
      banc_file: "Banc/ShadowTemple/ShadowTemple_Adult_Dynamic.bcett.byml.zs",
      drop: { single_drop: false, base_drop_actor: "", base_drop_names: [] },
      region: "Shadow Temple Beginning"
    },
    {
      hash: "3003",
      gyaml: "Obj_BrokenBox_01",
      category: "crate",
      pos: [2, 0, 3],
      room: 1,
      banc_file: "Banc/ShadowTemple/ShadowTemple_Adult_Dynamic.bcett.byml.zs",
      drop: { single_drop: true, base_drop_actor: "Obj_Heart", base_drop_names: ["Recovery Heart"] },
      region: "Shadow Temple Boat"
    }
  ];

  const { dom, LE } = loadEditor({
    fetch: async url => {
      fetchedUrls.push(url);
      if (url.startsWith("/api/editor/uncovered")) {
        return { ok: true, status: 200, json: async () => ({ map: "ShadowTemple_Adult", items: sampleItems }) };
      }
      return { ok: true, status: 200, json: async () => ({ rows: [{ file: "pots_catalog.json", idx: 0, folder: "ShadowTemple", area: "Shadow Temple", hashes: ["9999"], verified: false }], files: ["pots_catalog.json"] }) };
    }
  });

  dom.window.mapview = {
    S: { map: { name: "ShadowTemple_Adult", area: "ShadowTemple" }, rows: [] },
    touch() {}
  };

  await LE.toggleUncovered();
  assert.equal(LE._state.U.on, true);
  assert.deepEqual(fetchedUrls, ["/api/editor/uncovered?map=ShadowTemple_Adult"]);

  const visibleDefault = LE.helpers.filterUncoveredItems(LE._state.U.items, LE._state.U.cats);
  assert.deepEqual(visibleDefault.map(x => x.hash), ["3003", "2002"]);
  assert.equal(dom.els.get("unc-badge").textContent, "(2)");

  LE._state.U.cats.add("silver_rupee");
  const visibleWithOpt = LE.helpers.filterUncoveredItems(LE._state.U.items, LE._state.U.cats);
  assert.deepEqual(visibleWithOpt.map(x => x.hash), ["1001", "3003", "2002"]);

  const prefill = LE.helpers.uncoveredCreateOptions(sampleItems[0], "ShadowTemple_Adult", "ShadowTemple", [
    { file: "pots_catalog.json", idx: 0, folder: "ShadowTemple", area: "Shadow Temple" }
  ]);
  assert.equal(prefill.hash, "2002");
  assert.equal(prefill.banc_file, "Banc/ShadowTemple/ShadowTemple_Adult_Dynamic.bcett.byml.zs");
  assert.equal(prefill.kind, "pot");
  assert.equal(prefill.file, "pots_catalog.json");
  assert.equal(prefill.vanilla, "Small Magic Jar");
  assert.equal(prefill.item, "Obj_MagicJar_Small");
  assert.equal(prefill.folder, "ShadowTemple");
  assert.equal(prefill.area, "Shadow Temple");
  assert.equal(prefill.region, "Shadow Temple Beginning");

  LE._state.U.includeScenery = true;
  LE.onMapChange("ShadowTemple_Adult");
  await new Promise(r => setTimeout(r, 0));
  assert.equal(fetchedUrls.includes("/api/editor/uncovered?map=ShadowTemple_Adult&include_scenery=1"), true);
});

test("Verify snapshots payload before await, updates live counter without map reload, and Verify & Next uses tour order", async () => {
  const posts = [];
  let resolveFirst;
  const firstGate = new Promise(r => { resolveFirst = r; });
  let callNum = 0;

  const catalogRows = [
    { file: "pots_catalog.json", idx: 0, name: "Pot A", area: "Shadow Temple", kind: "pot", hashes: ["101"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" },
    { file: "pots_catalog.json", idx: 1, name: "Pot Far", area: "Shadow Temple", kind: "pot", hashes: ["102"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" },
    { file: "pots_catalog.json", idx: 2, name: "Pot Near", area: "Shadow Temple", kind: "pot", hashes: ["103"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" }
  ];
  const mapRows = [
    { h: "101", p: [0, 0, 0] },
    { h: "102", p: [100, 0, 0] },
    { h: "103", p: [5, 0, 0] }
  ];

  const selectedIndices = [];
  let openMapCalls = 0;
  const { dom, LE } = loadEditor({
    fetch: async (url, opts) => {
      if (url === "/api/editor/apply") {
        callNum += 1;
        const body = JSON.parse(opts.body);
        posts.push(body);
        if (callNum === 1) await firstGate;
        return { ok: true, status: 200, json: async () => ({ updated: 1, files: ["pots_catalog.json"], dangling_refs: [] }) };
      }
      return { ok: true, status: 200, json: async () => ({ rows: catalogRows, files: ["pots_catalog.json"] }) };
    }
  });

  LE._state.E.rows = catalogRows;
  LE._state.E.loaded = true;
  dom.window.mapview = {
    S: { map: { name: "ShadowTemple_Adult", area: "ShadowTemple" }, rows: mapRows, t: [0, 0, 0], d: 40 },
    openMap() { openMapCalls += 1; },
    select(i) { selectedIndices.push(i); },
    touch() {}
  };

  LE.updateMapVerifiedCounter();
  assert.equal(dom.els.get("map-ver-cnt").textContent, "Verified: 0 / 3");

  LE._state.MV.activeMap = "ShadowTemple_Adult";
  LE._state.MV.activeRow = mapRows[0];
  LE._state.MV.activeCatRows = [catalogRows[0]];

  const pending = LE.verifyCatalogRow(catalogRows[0], true, true);
  LE._state.MV.activeRow = mapRows[1];
  LE._state.MV.activeCatRows = [catalogRows[1]];
  resolveFirst();
  const res1 = await pending;

  assert.equal(res1.ok, true);
  assert.equal(catalogRows[0].verified, true);
  assert.equal(catalogRows[1].verified, false);
  assert.equal(openMapCalls, 0);
  assert.equal(dom.els.get("map-ver-cnt").textContent, "Verified: 1 / 3");
  assert.equal(res1.next.hash, "103");
  assert.deepEqual(selectedIndices, [2]);

  LE._state.MV.activeRow = mapRows[2];
  LE._state.MV.activeCatRows = [catalogRows[2]];
  const res2 = await LE.verifyCatalogRow(catalogRows[2], true, true);
  assert.equal(res2.next.hash, "102");
  assert.equal(dom.els.get("map-ver-cnt").textContent, "Verified: 2 / 3");

  LE._state.MV.activeRow = mapRows[1];
  LE._state.MV.activeCatRows = [catalogRows[1]];
  const res3 = await LE.verifyCatalogRow(catalogRows[1], true, true);
  assert.equal(res3.next, null);
  assert.equal(res3.allDone, true);
  assert.equal(dom.els.get("map-ver-cnt").textContent, "Verified: 3 / 3");
  assert.equal(dom.els.get("toast").textContent, "All checks on ShadowTemple_Adult verified");
  assert.deepEqual(posts, [
    { edits: [{ file: "pots_catalog.json", idx: 0, verified: true }] },
    { edits: [{ file: "pots_catalog.json", idx: 2, verified: true }] },
    { edits: [{ file: "pots_catalog.json", idx: 1, verified: true }] }
  ]);
});

test("V and Shift+V hotkeys work when actor card is open and are suppressed inside form inputs", async () => {
  const posts = [];
  const rows = [
    { file: "locations.json", idx: 0, name: "Check 1", hashes: ["501"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" },
    { file: "locations.json", idx: 1, name: "Check 2", hashes: ["502"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" }
  ];
  const { dom, LE } = loadEditor({
    fetch: async (url, opts) => {
      if (url === "/api/editor/apply") {
        posts.push(JSON.parse(opts.body));
        return { ok: true, status: 200, json: async () => ({ updated: 1, files: ["locations.json"], dangling_refs: [] }) };
      }
      return { ok: true, status: 200, json: async () => ({ rows, files: ["locations.json"] }) };
    }
  });
  LE._state.E.rows = rows;
  LE._state.E.loaded = true;
  dom.window.mapview = {
    S: { map: { name: "KokiriForest_Child" }, rows: [{ h: "501", p: [0, 0, 0] }, { h: "502", p: [3, 0, 0] }], t: [0, 0, 0], d: 20 },
    select() {},
    touch() {}
  };
  const card = dom.makeNode("div", "card");
  card.style.display = "block";
  LE._state.MV.activeCard = card;
  LE._state.MV.activeMap = "KokiriForest_Child";
  LE._state.MV.activeRow = { h: "501", p: [0, 0, 0] };
  LE._state.MV.activeCatRows = [rows[0]];

  for (const tag of ["INPUT", "TEXTAREA", "SELECT"]) {
    assert.equal(LE.handleMapVerifyKey({ key: "v", shiftKey: false, target: { tagName: tag } }), false);
  }
  assert.equal(LE.handleMapVerifyKey({ key: "v", shiftKey: false, target: { tagName: "DIV", isContentEditable: true } }), false);
  assert.equal(posts.length, 0);

  assert.equal(LE.handleMapVerifyKey({ key: "v", shiftKey: false, target: { tagName: "BODY" } }), true);
  await new Promise(r => setTimeout(r, 0));
  assert.equal(rows[0].verified, true);

  rows[0].verified = false;
  assert.equal(LE.handleMapVerifyKey({ key: "V", shiftKey: true, target: { tagName: "BODY" } }), true);
  await new Promise(r => setTimeout(r, 0));
  assert.equal(rows[0].verified, true);
  assert.equal(posts.length, 2);
});

test("Batch Set Area, Rename Area Everywhere, and Dangling Rename banner", async () => {
  const calls = [];
  const initialRows = [
    { file: "locations.json", idx: 0, name: "ZR Spot 1", area: "Zoras River", kind: "pot", hashes: ["1"], verified: false, status: "unverified" },
    { file: "pots_catalog.json", idx: 4, name: "ZR Spot 2", area: "Zoras River", kind: "pot", hashes: ["2"], verified: false, status: "unverified" },
    { file: "locations.json", idx: 5, name: "KF Spot 1", area: "Kokiri Forest", kind: "chest", hashes: ["3"], verified: true, status: "verified" }
  ];
  const { dom, LE } = loadEditor({
    fetch: async (url, opts) => {
      calls.push({ url, body: opts && opts.body ? JSON.parse(opts.body) : null });
      if (url === "/api/editor/apply") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            updated: 2,
            files: ["locations.json", "pots_catalog.json"],
            dangling_refs: [{ file: "tracker_targets.json", count: 2 }, { file: "logic/World/Zoras River.json", count: 1 }]
          })
        };
      }
      if (url === "/api/editor/rename-area") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            ok: true,
            from: "Zoras River",
            to: "Zora's River",
            updated: 2,
            files: [{ file: "locations.json", count: 1 }, { file: "pots_catalog.json", count: 1 }]
          })
        };
      }
      return { ok: true, status: 200, json: async () => ({ rows: initialRows, files: ["locations.json", "pots_catalog.json"] }) };
    }
  });

  LE._state.E.rows = initialRows;
  LE._state.E.loaded = true;
  LE._state.E.selected.add("locations.json#0");
  LE._state.E.selected.add("pots_catalog.json#4");

  const summary = JSON.parse(JSON.stringify(LE.helpers.areaSummary(initialRows)));
  assert.deepEqual(summary, [
    { area: "Kokiri Forest", total: 1, files: [{ file: "locations.json", count: 1 }] },
    { area: "Zoras River", total: 2, files: [{ file: "locations.json", count: 1 }, { file: "pots_catalog.json", count: 1 }] }
  ]);

  dom.els.get("le-batch-area").value = "Zora's River";
  dom.els.get("le-apply-area").dispatch("click");
  await new Promise(r => setTimeout(r, 0));

  assert.deepEqual(calls[0], {
    url: "/api/editor/apply",
    body: {
      edits: [
        { file: "locations.json", idx: 0, area: "Zora's River" },
        { file: "pots_catalog.json", idx: 4, area: "Zora's River" }
      ]
    }
  });

  const banner = dom.els.get("le-dangling-banner");
  assert.equal(banner.style.display, "flex");
  const bannerText = banner.children.map(c => c.textContent).join(" ");
  assert.ok(bannerText.includes("tracker_targets.json (2)"));
  assert.ok(bannerText.includes("logic/World/Zoras River.json (1)"));

  const raRes = await LE.submitRenameArea("Zoras River", "Zora's River");
  assert.equal(raRes.ok, true);
  assert.equal(raRes.updated, 2);
  const renameCall = calls.find(c => c.url === "/api/editor/rename-area");
  assert.deepEqual(renameCall, {
    url: "/api/editor/rename-area",
    body: { from: "Zoras River", to: "Zora's River" }
  });
});
