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
    ["le-apply-name", "button"],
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
    { edits: [{ file: "pots_catalog.json", idx: 0, was: "Pot A", verified: true }] },
    { edits: [{ file: "pots_catalog.json", idx: 2, was: "Pot Near", verified: true }] },
    { edits: [{ file: "pots_catalog.json", idx: 1, was: "Pot Far", verified: true }] }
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
        { file: "locations.json", idx: 0, was: "ZR Spot 1", area: "Zora's River" },
        { file: "pots_catalog.json", idx: 4, was: "ZR Spot 2", area: "Zora's River" }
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

test("Batch Rename sends cascade:true and shows Archipelago note in banner", async () => {
  const calls = [];
  const initialRows = [
    { file: "pots_remake.json", idx: 0, name: "KF Remake Pot 1", area: "Kokiri Forest", kind: "pot", hashes: ["1"], verified: false, status: "unverified" }
  ];
  const { dom, LE } = loadEditor({
    fetch: async (url, opts) => {
      calls.push({ url, body: opts && opts.body ? JSON.parse(opts.body) : null });
      if (url === "/api/editor/apply") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            updated: 1,
            files: ["pots_remake.json", "pots_remake_scan.json"],
            dangling_refs: [],
            ap_notice: "Renamed 1 location: Archipelago derives location IDs from names (stable_id), so rebuild ootrr.apworld and update any AP trackers or plando YAMLs using the old name."
          })
        };
      }
      return { ok: true, status: 200, json: async () => ({ rows: initialRows, files: ["pots_remake.json"] }) };
    }
  });

  LE._state.E.rows = initialRows;
  LE._state.E.loaded = true;
  LE._state.E.selected.add("pots_remake.json#0");

  dom.els.get("le-pat").value = "KF House Remake Pot";
  dom.els.get("le-start").value = "1";
  dom.els.get("le-apply-name").dispatch("click");
  await new Promise(r => setTimeout(r, 0));

  assert.deepEqual(calls[0], {
    url: "/api/editor/apply",
    body: {
      edits: [{ file: "pots_remake.json", idx: 0, was: "KF Remake Pot 1", name: "KF House Remake Pot 1" }],
      cascade: true
    }
  });

  const banner = dom.els.get("le-dangling-banner");
  assert.equal(banner.style.display, "flex");
  const bannerText = banner.children.map(c => c.textContent).join(" ");
  assert.ok(bannerText.includes("Archipelago note:"));
  assert.ok(bannerText.includes("stable_id"));
});

test("A batch edit refused as stale (409) tells the user to reload and shows the rows now on disk", async () => {
  const calls = [];
  const loaded = [
    { file: "locations.json", idx: 0, name: "Pot A", area: "Kokiri Forest", kind: "pot", hashes: ["1"], verified: false, status: "unverified" },
    { file: "locations.json", idx: 1, name: "Pot B", area: "Kokiri Forest", kind: "pot", hashes: ["2"], verified: false, status: "unverified" }
  ];
  const onDisk = [
    { file: "locations.json", idx: 0, name: "Pot New", area: "Kokiri Forest", kind: "pot", hashes: ["3"], verified: false, status: "unverified" },
    { file: "locations.json", idx: 1, name: "Pot A", area: "Kokiri Forest", kind: "pot", hashes: ["1"], verified: false, status: "unverified" },
    { file: "locations.json", idx: 2, name: "Pot B", area: "Kokiri Forest", kind: "pot", hashes: ["2"], verified: false, status: "unverified" }
  ];
  const refusal = "locations.json changed on disk since this page read it: row 1 is now 'Pot A', not 'Pot B'. Nothing was saved, reload the page and make the edit again";
  const { dom, LE } = loadEditor({
    fetch: async (url, opts) => {
      calls.push({ url, body: opts && opts.body ? JSON.parse(opts.body) : null });
      if (url === "/api/editor/apply") return { ok: false, status: 409, json: async () => ({ error: refusal }) };
      return { ok: true, status: 200, json: async () => ({ rows: onDisk, files: ["locations.json"] }) };
    }
  });
  LE._state.E.rows = loaded;
  LE._state.E.loaded = true;
  LE._state.E.selected.add("locations.json#1");

  dom.els.get("le-batch-area").value = "Lost Woods";
  dom.els.get("le-apply-area").dispatch("click");
  await new Promise(r => setTimeout(r, 0));
  await new Promise(r => setTimeout(r, 0));

  assert.deepEqual(calls[0], {
    url: "/api/editor/apply",
    body: { edits: [{ file: "locations.json", idx: 1, was: "Pot B", area: "Lost Woods" }] }
  });
  assert.equal(dom.els.get("le-status").textContent, "Save failed: " + refusal);
  assert.equal(calls.filter(c => c.url === "/api/editor/catalog").length, 1);
  assert.deepEqual(LE._state.E.rows.map(r => r.name), ["Pot New", "Pot A", "Pot B"]);
});

test("A verify refused as stale (409) changes no row, asks for a reload and marks the catalog as not loaded", async () => {
  const posts = [];
  const rows = [
    { file: "locations.json", idx: 0, name: "Check 1", hashes: ["501"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" }
  ];
  const { LE } = loadEditor({
    fetch: async (url, opts) => {
      if (url === "/api/editor/apply") {
        posts.push(JSON.parse(opts.body));
        return { ok: false, status: 409, json: async () => ({ error: "row 0 moved" }) };
      }
      return { ok: true, status: 200, json: async () => ({ rows, files: ["locations.json"] }) };
    }
  });
  LE._state.E.rows = rows;
  LE._state.E.loaded = true;

  const res = await LE.verifyCatalogRow(rows[0], true, false);
  assert.deepEqual(posts, [{ edits: [{ file: "locations.json", idx: 0, was: "Check 1", verified: true }] }]);
  assert.equal(res.ok, false);
  assert.equal(res.error, "row 0 moved. The data files changed on disk, reload the page and make the edit again");
  assert.equal(rows[0].verified, false);
  assert.equal(LE._state.E.loaded, false);
  assert.equal(LE._state.MV.statusMsg, "Verify failed: " + res.error);
});

test("An edit refused for another reason keeps its message and the loaded catalog", async () => {
  const rows = [
    { file: "locations.json", idx: 0, name: "Check 1", hashes: ["501"], verified: false, retired: false, ev: [], grade: "", conf: "forced", status: "forced" }
  ];
  const { LE } = loadEditor({
    fetch: async url => {
      if (url === "/api/editor/apply") return { ok: false, status: 422, json: async () => ({ error: "locations.json already has a location named 'X'" }) };
      return { ok: true, status: 200, json: async () => ({ rows, files: ["locations.json"] }) };
    }
  });
  LE._state.E.rows = rows;
  LE._state.E.loaded = true;
  const res = await LE.verifyCatalogRow(rows[0], true, false);
  assert.equal(res.error, "locations.json already has a location named 'X'");
  assert.equal(LE._state.E.loaded, true);
});

test("Region picker filters World regions and buildEditForm preserves was, syncs World logic, and opens Logic Window", async () => {
  const openedTargets = [];
  const { dom, LE } = loadEditor({
    fetch: async () => ({
      ok: true,
      status: 200,
      json: async () => ({
        regions: [
          { file: "logic/World/Overworld/Kokiri Forest.json", region: "Kokiri Forest", scene: "Kokiri Forest", dungeon: "" },
          { file: "logic/World/Overworld/Lost Woods.json", region: "Lost Woods", scene: "Lost Woods", dungeon: "" }
        ]
      })
    })
  });
  dom.window.LogicWindow = { openFor: t => openedTargets.push(t) };
  LE._state.E.regions = [
    { file: "logic/World/Overworld/Kokiri Forest.json", name: "Kokiri Forest", scene: "Kokiri Forest", dungeon: "" },
    { file: "logic/World/Overworld/Lost Woods.json", name: "Lost Woods", scene: "Lost Woods", dungeon: "" }
  ];

  const picker = LE.helpers.buildRegionPicker("logic/World/Overworld/Kokiri Forest.json", "Kokiri Forest");
  assert.equal(picker.getValue().region, "Kokiri Forest");
  picker.filterInp.value = "lost";
  picker.filterInp.dispatch("input");
  const texts = picker.sel.children.map(o => o.textContent);
  assert.ok(texts.some(t => t.includes("Lost Woods")));
  assert.ok(!texts.some(t => t === "Kokiri Forest (Overworld/Kokiri Forest.json)"));

  const row = {
    file: "locations.json",
    idx: 3,
    name: "KF House Pot 1",
    area: "Kokiri Forest",
    kind: "pot",
    conf: "forced",
    grade: "",
    verified: false,
    vanilla: "Rupee (1)",
    vanilla_json: "Rupee (1)",
    item: "Obj_Rupee_Green",
    logic_file: "logic/World/Overworld/Kokiri Forest.json",
    logic_region: "Kokiri Forest",
    logic_rule: "is_child"
  };
  const form = LE.helpers.buildEditForm(row);
  const collected = form.collect();
  assert.equal(collected.was, "KF House Pot 1");
  assert.equal(collected.sync_logic, true);
  assert.equal(collected.sync_vanilla, true);
  assert.equal(collected.region, "Kokiri Forest");
  assert.equal(collected.rule, "is_child");

  const stack = [...form.nodes];
  let lwBtn = null;
  let rmChk = null;
  while (stack.length) {
    const n = stack.shift();
    if (!n || typeof n !== "object") continue;
    if (n.tagName === "BUTTON" && n.textContent === "Open Logic Window") lwBtn = n;
    if (n.tagName === "LABEL" && (n.children || []).some(c => typeof c === "object" && c.textContent === "Remove logic entry")) {
      rmChk = n.children.find(c => typeof c === "object" && c.tagName === "INPUT");
    }
    if (n.children) stack.push(...n.children);
  }
  assert.ok(lwBtn);
  lwBtn.dispatch("click");
  assert.deepEqual(JSON.parse(JSON.stringify(openedTargets)), [{ kind: "location", id: "KF House Pot 1", label: "KF House Pot 1", region: "Kokiri Forest" }]);

  assert.ok(rmChk);
  rmChk.checked = true;
  rmChk.dispatch("change");
  assert.equal(form.collect().remove_logic, true);
});

test("buildCreatePanel validates remake required fields and syncs World logic with was on remove_from", async () => {
  const posts = [];
  const { LE } = loadEditor({
    fetch: async (url, opts) => {
      if (url === "/api/editor/create") {
        posts.push(JSON.parse(opts.body));
        return { ok: true, status: 200, json: async () => ({ file: "locations.json", idx: 1, name: "KF New Pot", files: ["locations.json", "logic/World/Overworld/Kokiri Forest.json"] }) };
      }
      return { ok: true, status: 200, json: async () => ({ rows: [], files: ["locations.json"] }) };
    }
  });
  LE._state.E.regions = [
    { file: "logic/World/Overworld/Kokiri Forest.json", name: "Kokiri Forest", scene: "Kokiri Forest", dungeon: "" }
  ];

  const panel = LE.helpers.buildCreatePanel({
    actors: [{ map: "KokiriForest_Child", area: "Kokiri Forest", gyaml: "Obj_Pot_01", hash: "777", file: "Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs", catalog: [{ file: "locations.json", idx: 0, name: "Old Pot" }] }],
    area: "Kokiri Forest"
  });

  const walk = root => {
    const out = [];
    const st = [root];
    while (st.length) {
      const x = st.shift();
      if (!x || typeof x !== "object") continue;
      out.push(x);
      if (x.children) st.push(...x.children);
    }
    return out;
  };

  const all = walk(panel);
  const selects = all.filter(n => n.tagName === "SELECT");
  const inputs = all.filter(n => n.tagName === "INPUT");
  const textareas = all.filter(n => n.tagName === "TEXTAREA");
  const buttons = all.filter(n => n.tagName === "BUTTON");

  const fFile = selects[0];
  const createBtn = buttons.find(b => b.textContent === "Create Location Entry");
  assert.equal(createBtn.disabled, false);

  fFile.value = "pots_remake.json";
  fFile.dispatch("change");
  const regInp = inputs.find(i => i.placeholder && i.placeholder.includes("Required logic region"));
  assert.ok(regInp);
  regInp.value = "";
  regInp.dispatch("input");
  assert.equal(createBtn.disabled, true);

  fFile.value = "locations.json";
  fFile.dispatch("change");
  assert.equal(createBtn.disabled, false);

  const afterAll = walk(panel);
  const afterInputs = afterAll.filter(n => n.tagName === "INPUT");
  const afterTextareas = afterAll.filter(n => n.tagName === "TEXTAREA");
  const nameInp = afterInputs[0];
  nameInp.value = "KF New Pot";
  afterTextareas[0].value = "is_child";
  const rmChk = afterInputs.find(i => i.parentNode && i.parentNode.className === "cross-rm-row");
  assert.ok(rmChk);
  rmChk.checked = true;

  createBtn.dispatch("click");
  await new Promise(r => setTimeout(r, 0));

  assert.equal(posts.length, 1);
  assert.equal(posts[0].sync_logic, true);
  assert.equal(posts[0].sync_vanilla, true);
  assert.deepEqual(posts[0].remove_from, [{ idx: 0, was: "Old Pot", hash: "777" }]);
  assert.equal(posts[0].logic.region, "Kokiri Forest");
  assert.equal(posts[0].logic.rule, "is_child");
});

test("onLogicWinSaved invalidates cached catalog and refreshes active map actors", async () => {
  let refreshed = 0;
  const { dom, LE } = loadEditor({
    fetch: async () => ({ ok: true, status: 200, json: async () => ({ rows: [], files: [] }) })
  });
  LE._state.E.loaded = true;
  dom.window.mapview = {
    S: { map: { name: "KokiriForest_Child" }, rows: [] },
    async refreshMapActors() { refreshed += 1; }
  };
  await LE.onLogicWinSaved({ file: "World/Overworld/Kokiri Forest.json" });
  assert.equal(LE._state.E.loaded, false);
  assert.equal(refreshed, 1);
});
