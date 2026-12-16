import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const difficultyPath = path.join(pageDir, "difficulty.js");
const dataPath = path.join(pageDir, "data.js");

function makeDom() {
  const byId = new Map();
  const docListeners = {};

  const makeClassList = owner => ({
    toggle(cls, force) {
      const set = new Set(String(owner.className || "").split(/\s+/).filter(Boolean));
      const next = force === undefined ? !set.has(cls) : !!force;
      if (next) set.add(cls); else set.delete(cls);
      owner.className = Array.from(set).join(" ");
    },
    contains(cls) {
      return String(owner.className || "").split(/\s+/).filter(Boolean).includes(cls);
    },
    add(...list) {
      const set = new Set(String(owner.className || "").split(/\s+/).filter(Boolean));
      for (const c of list) set.add(c);
      owner.className = Array.from(set).join(" ");
    },
    remove(...list) {
      const set = new Set(String(owner.className || "").split(/\s+/).filter(Boolean));
      for (const c of list) set.delete(c);
      owner.className = Array.from(set).join(" ");
    }
  });

  const matchesSimple = (node, part) => {
    if (!part || typeof node !== "object" || !node.tagName) return false;
    let rem = part.trim();
    const attrMatches = [];
    rem = rem.replace(/\[([^\]=]+)(?:="([^"]*)")?\]/g, (_, k, v) => {
      attrMatches.push([k, v]);
      return "";
    });
    const dotIdx = rem.indexOf(".");
    let tagPart = rem;
    let clsPart = "";
    if (dotIdx >= 0) {
      tagPart = rem.slice(0, dotIdx);
      clsPart = rem.slice(dotIdx + 1);
    }
    if (tagPart && tagPart.startsWith("#")) {
      if (node.id !== tagPart.slice(1)) return false;
    } else if (tagPart && node.tagName !== tagPart.toUpperCase()) {
      return false;
    }
    if (clsPart) {
      const nodeCls = new Set(String(node.className || "").split(/\s+/).filter(Boolean));
      for (const c of clsPart.split(".")) {
        if (c && !nodeCls.has(c)) return false;
      }
    }
    for (const [k, v] of attrMatches) {
      const actual = k.startsWith("data-")
        ? (node.dataset ? node.dataset[k.slice(5).replace(/-([a-z])/g, (_, ch) => ch.toUpperCase())] : undefined)
        : (node.attributes ? node.attributes[k] : undefined);
      if (v === undefined) {
        if (actual === undefined) return false;
      } else if (String(actual) !== v) {
        return false;
      }
    }
    return true;
  };

  const matchTree = (root, sel) => {
    const parts = sel.trim().split(/\s+/).filter(Boolean);
    const out = [];
    const walk = (cur, ancestors) => {
      for (const ch of cur.children || []) {
        if (!ch || typeof ch !== "object" || !ch.tagName) continue;
        if (matchesSimple(ch, parts[parts.length - 1])) {
          let ok = true;
          let idx = ancestors.length - 1;
          for (let pi = parts.length - 2; pi >= 0; pi--) {
            let found = false;
            while (idx >= 0) {
              if (matchesSimple(ancestors[idx], parts[pi])) {
                found = true;
                idx--;
                break;
              }
              idx--;
            }
            if (!found) {
              ok = false;
              break;
            }
          }
          if (ok) out.push(ch);
        }
        walk(ch, [...ancestors, ch]);
      }
    };
    walk(root, [root]);
    return out;
  };

  const mkEl = (tag, props, ns) => {
    const listeners = {};
    const attrs = {};
    const node = {
      tagName: String(tag).toUpperCase(),
      namespaceURI: ns || "http://www.w3.org/1999/xhtml",
      children: [],
      dataset: {},
      attributes: attrs,
      style: {},
      className: "",
      textContent: "",
      value: "",
      checked: false,
      disabled: false,
      hidden: false,
      selected: false,
      listeners,
      setAttribute(k, v) {
        attrs[k] = String(v);
        if (k === "id") {
          node.id = String(v);
          byId.set(node.id, node);
        } else if (k === "class") {
          node.className = String(v);
        } else if (k.startsWith("data-")) {
          const dk = k.slice(5).replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
          node.dataset[dk] = String(v);
        }
      },
      getAttribute(k) {
        if (k === "class") return node.className;
        if (k === "id") return node.id;
        return Object.prototype.hasOwnProperty.call(attrs, k) ? attrs[k] : null;
      },
      addEventListener(type, fn) {
        (listeners[type] = listeners[type] || []).push(fn);
      },
      dispatch(type, ev) {
        const eventObj = Object.assign(
          { target: node, currentTarget: node, preventDefault() {}, stopPropagation() {} },
          ev || {}
        );
        const results = (listeners[type] || []).map(fn => fn(eventObj));
        if (results.some(x => x && typeof x.then === "function")) {
          return Promise.all(results).then(() => eventObj);
        }
        return eventObj;
      },
      click() {
        return node.dispatch("click");
      },
      append(...args) {
        for (const a of args) {
          if (a === null || a === undefined) continue;
          if (typeof a === "object") a.parent = node;
          node.children.push(a);
        }
      },
      replaceChildren(...args) {
        node.children = [];
        node.append(...args);
      },
      cloneNode(deep) {
        const copy = mkEl(node.tagName.toLowerCase(), null, node.namespaceURI);
        copy.className = node.className;
        copy.textContent = node.textContent;
        copy.value = node.value;
        copy.style = Object.assign({}, node.style);
        copy.dataset = Object.assign({}, node.dataset);
        Object.assign(copy.attributes, attrs);
        if (deep) {
          for (const c of node.children) {
            copy.append(typeof c === "object" && c.cloneNode ? c.cloneNode(true) : c);
          }
        }
        return copy;
      },
      querySelector(sel) {
        return matchTree(node, sel)[0] || null;
      },
      querySelectorAll(sel) {
        return matchTree(node, sel);
      },
      getBoundingClientRect() {
        return { left: 0, top: 0, width: 1100, height: 420 };
      },
      setPointerCapture() {}
    };
    node.classList = makeClassList(node);
    if (props) {
      for (const [k, v] of Object.entries(props)) {
        if (k === "id") {
          node.id = v;
          byId.set(v, node);
        } else {
          node[k] = v;
        }
      }
    }
    return node;
  };

  const rootDoc = mkEl("div");
  const doc = {
    body: { dataset: { tab: "data" } },
    listeners: docListeners,
    addEventListener(type, fn) {
      (docListeners[type] = docListeners[type] || []).push(fn);
    },
    dispatch(type, ev) {
      const eventObj = Object.assign({ preventDefault() {}, stopPropagation() {} }, ev || {});
      for (const fn of docListeners[type] || []) fn(eventObj);
    },
    createElement(tag) {
      const e = mkEl(tag, null, "http://www.w3.org/1999/xhtml");
      return e;
    },
    createElementNS(ns, tag) {
      return mkEl(tag, null, ns);
    },
    createTextNode(text) {
      return { nodeType: 3, textContent: String(text), cloneNode() { return doc.createTextNode(text); } };
    },
    getElementById(id) {
      return byId.get(id) || null;
    },
    querySelector(sel) {
      return matchTree(rootDoc, sel)[0] || null;
    },
    querySelectorAll(sel) {
      return matchTree(rootDoc, sel);
    },
    registerRoot(el) {
      rootDoc.append(el);
      return el;
    }
  };
  return { byIdMap: byId, byId: id => doc.getElementById(id), mkEl, doc };
}

function buildDataPageDom(dom) {
  const subtabs = dom.mkEl("div", { id: "dt-subtabs" });
  for (const [sub, label, hidden] of [
    ["kinds", "Enemy Kinds", false],
    ["placements", "Enemy Placements", false],
    ["gates", "Gates", false],
    ["enemy_rando_difficulty", "Enemy Rando Difficulty", false],
    ["score_manager", "Score Manager", false]
  ]) {
    const b = dom.mkEl("button", { textContent: label, hidden });
    b.dataset.sub = sub;
    if (sub === "kinds") b.className = "on";
    subtabs.append(b);
  }
  const q = dom.mkEl("input", { id: "dt-q", type: "search" });
  const mp = dom.mkEl("select", { id: "dt-map" });
  const clr = dom.mkEl("button", { id: "dt-clear", textContent: "Clear" });
  const status = dom.mkEl("span", { id: "dt-status" });
  const sources = dom.mkEl("span", { id: "dt-sources" });
  const helpBtn = dom.mkEl("button", { id: "dt-help-btn", type: "button", className: "src-help-btn", textContent: "?" });
  const helpPop = dom.mkEl("div", { id: "dt-help", className: "src-help-pop", hidden: true });
  const srcWrap = dom.mkEl("div", { id: "dt-src-wrap", className: "src-help-wrap" });
  srcWrap.append(sources, helpBtn, helpPop);
  const bar = dom.mkEl("div", { id: "dt-bar" });
  bar.append(subtabs, q, mp, clr, status, srcWrap);
  const goalProgress = dom.mkEl("div", { id: "dt-goal-progress", hidden: true });
  const goalbar = dom.mkEl("div", { id: "dt-goalbar" });
  const table = dom.mkEl("div", { id: "dt-table" });
  const panelScores = dom.mkEl("div", { id: "panel-scores" });
  const panel = dom.mkEl("div", { id: "panel-data" });
  panel.append(bar, goalProgress, goalbar, table, panelScores);
  dom.doc.registerRoot(panel);
  return { subtabs, q, mp, clr, status, sources, helpBtn, helpPop, goalProgress, goalbar, table, panelScores };
}

function sampleDifficultyPayload() {
  return {
    weights: {
      very_easy: { "1": 33, "2": 33, "3": 27, "4": 17, "5": 9, "6": 3, "7": 2, "8": 3, "9": 2, "10": 1 },
      easy: { "1": 25, "2": 28, "3": 16, "4": 10, "5": 9, "6": 3, "7": 3, "8": 4, "9": 1, "10": 1 },
      hard: { "1": 11, "2": 13, "3": 6, "4": 4, "5": 9, "6": 9, "7": 10, "8": 10, "9": 8, "10": 6 },
      very_hard: { "1": 5, "2": 6, "3": 3, "4": 3, "5": 10, "6": 18, "7": 27, "8": 33, "9": 33, "10": 31 }
    },
    defaults: {
      very_easy: { "1": 33, "2": 33, "3": 27, "4": 17, "5": 9, "6": 3, "7": 2, "8": 3, "9": 2, "10": 1 },
      easy: { "1": 25, "2": 28, "3": 16, "4": 10, "5": 9, "6": 3, "7": 3, "8": 4, "9": 1, "10": 1 },
      hard: { "1": 11, "2": 13, "3": 6, "4": 4, "5": 9, "6": 9, "7": 10, "8": 10, "9": 8, "10": 6 },
      very_hard: { "1": 5, "2": 6, "3": 3, "4": 3, "5": 10, "6": 18, "7": 27, "8": 33, "9": 33, "10": 31 }
    },
    weights_from_file: true,
    kinds: [
      { id: "Enemy_Keese", name: "Keese", rank: 1, anchors: ["air"], cap: 20, source: "vanilla" },
      { id: "Enemy_Dekubaba", name: "Deku Baba", rank: 1, anchors: ["floor"], cap: 20, source: "vanilla" },
      { id: "Enemy_Stalfos", name: "Stalfos", rank: 6, anchors: ["floor"], cap: 15, source: "vanilla" },
      { id: "Enemy_ReDead", name: "ReDead", rank: 7, anchors: ["floor"], cap: 10, source: "vanilla" },
      { id: "Enemy_C_DarkLink", name: "Custom Dark Link", rank: 10, anchors: ["floor"], cap: 3, source: "custom" }
    ],
    all_kind_ranks: {
      Enemy_Keese: 1,
      Enemy_Dekubaba: 1,
      Enemy_Stalfos: 6,
      Enemy_ReDead: 7,
      Enemy_C_DarkLink: 10,
      Enemy_ReDead_AlwaysRespawn: 5
    },
    vanilla: {
      in_goal: {
        spots: 100,
        mean: 2.96,
        total: 296,
        r6_10: 20,
        vanilla_spots: [60, 0, 0, 0, 20, 10, 8, 0, 0, 2],
        kinds_at_rank: [2, 0, 0, 0, 0, 1, 1, 0, 0, 1],
        by_kind: {
          Enemy_Keese: 40,
          Enemy_Dekubaba: 20,
          Enemy_ReDead_AlwaysRespawn: 20,
          Enemy_Stalfos: 10,
          Enemy_ReDead: 8,
          Enemy_C_DarkLink: 2
        }
      },
      swappable: {
        spots: 80,
        mean: 2.425,
        total: 194,
        r6_10: 18,
        vanilla_spots: [60, 0, 0, 0, 2, 10, 8, 0, 0, 0],
        kinds_at_rank: [2, 0, 0, 0, 0, 1, 1, 0, 0, 1],
        by_kind: {
          Enemy_Keese: 40,
          Enemy_Dekubaba: 20,
          Enemy_ReDead_AlwaysRespawn: 2,
          Enemy_Stalfos: 10,
          Enemy_ReDead: 8
        }
      },
      excluded: {
        boss: 15,
        dream_world: 316,
        gold_skulltula: 114,
        scrub: 77,
        named_exception: 198
      }
    }
  };
}

function loadScripts({ files = ["difficulty.js"], fetchMock, windowExtra, navigatorExtra } = {}) {
  const dom = makeDom();
  const dataDom = buildDataPageDom(dom);
  const hashSyncs = [];
  const toasts = [];
  const win = {
    DevTools: {
      currentTab: () => "data",
      syncHash: push => hashSyncs.push(!!push)
    },
    ...(windowExtra || {})
  };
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
    Promise,
    URLSearchParams,
    Error,
    setTimeout,
    clearTimeout,
    document: dom.doc,
    window: win,
    globalThis: null,
    navigator: navigatorExtra || { clipboard: { writeText: async () => {} } },
    toast: msg => toasts.push(msg),
    fetch: fetchMock || (async () => ({ ok: false, status: 404, json: async () => ({ error: "not mocked" }) }))
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  for (const f of files) {
    const code = fs.readFileSync(path.join(pageDir, f), "utf8");
    vm.runInContext(code, sandbox, { filename: f });
  }
  for (const fn of dom.doc.listeners.DOMContentLoaded || []) fn();
  return { sandbox, win, dom, dataDom, hashSyncs, toasts };
}

test("difficulty.js and data.js contain zero innerHTML/outerHTML/insertAdjacentHTML/document.write/eval", () => {
  for (const file of ["difficulty.js", "data.js"]) {
    const src = fs.readFileSync(path.join(pageDir, file), "utf8");
    for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write"]) {
      assert.equal(src.includes(bad), false, `${file} must not contain ${bad}`);
    }
    assert.equal(/\beval\s*\(/.test(src), false, `${file} must not call eval`);
  }
});

test("equalizer stats math matches expected probabilities, mean, total, CI95, and R6-10 / R1-3 / R9-10 shares", () => {
  const { win } = loadScripts();
  const DT = win.DifficultyTab;
  const payload = sampleDifficultyPayload();
  const st = DT.createState(payload);
  const counts = DT.getRankCounts(st.kinds, st.ranks);
  assert.deepEqual(Array.from(counts), [2, 0, 0, 0, 0, 1, 1, 0, 0, 1]);

  const van = DT.calcVanillaStats(payload, st.ranks, "in_goal");
  assert.equal(van.spots, 100);
  assert.ok(Math.abs(van.mean - 2.96) < 1e-9);
  assert.equal(Math.round(van.expTotal), 296);
  assert.equal(van.r610Count, 20);
  assert.ok(Math.abs(van.low3 - 60) < 1e-9);
  assert.ok(Math.abs(van.top2 - 2) < 1e-9);

  const ve = DT.calcWeightedStats(st.weights, "very_easy", counts, van.spots);
  assert.ok(Math.abs(ve.probs[0] - 66 / 72) < 1e-9);
  assert.ok(Math.abs(ve.probs[5] - 3 / 72) < 1e-9);
  assert.ok(Math.abs(ve.probs[6] - 2 / 72) < 1e-9);
  assert.ok(Math.abs(ve.probs[9] - 1 / 72) < 1e-9);
  const expectedMean = (66 * 1 + 3 * 6 + 2 * 7 + 1 * 10) / 72;
  assert.ok(Math.abs(ve.mean - expectedMean) < 1e-9);
  assert.ok(Math.abs(ve.expTotal - expectedMean * 100) < 1e-9);
  assert.ok(Math.abs(ve.r610Count - (6 / 72) * 100) < 1e-9);
  assert.ok(Math.abs(ve.low3 - (66 / 72) * 100) < 1e-9);
  assert.ok(Math.abs(ve.top2 - (1 / 72) * 100) < 1e-9);
  assert.ok(ve.lo < Math.round(ve.expTotal) && ve.hi > Math.round(ve.expTotal));

  const rand = DT.calcWeightedStats(st.weights, "random", counts, van.spots);
  assert.ok(Math.abs(rand.mean - (1 + 1 + 6 + 7 + 10) / 5) < 1e-9);
});

test("vanilla baseline dashed curve stays fixed when dragging SVG handles and switching modes", async () => {
  const payload = sampleDifficultyPayload();
  const { win, dom, dataDom } = loadScripts({
    fetchMock: async url => {
      if (url === "/api/enemies/difficulty") return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      throw new Error("unexpected " + url);
    }
  });
  const DT = win.DifficultyTab;
  await DT.render(dataDom.table);

  const svg = dom.byId("eq-svg");
  assert.equal(svg.namespaceURI, "http://www.w3.org/2000/svg");
  const vanLineBefore = svg.querySelector("polyline.eq-vanilla-line");
  assert.ok(vanLineBefore);
  const ptsBefore = vanLineBefore.getAttribute("points");
  const baselineBefore = Array.from(DT.getVanillaBaselineRow(
    DT.getRankCounts(DT._runtime.st.kinds, DT._runtime.st.ranks),
    payload,
    DT._runtime.st.ranks,
    "in_goal"
  ));
  assert.deepEqual(baselineBefore, [30, 0, 0, 0, 0, 10, 8, 0, 0, 2]);

  const h1 = svg.querySelector('.eq-handle[data-rank="1"]');
  assert.ok(h1);
  const targetY = DT.weightToY(80, 100);
  h1.dispatch("pointerdown", { clientY: targetY, pointerId: 1 });
  svg.dispatch("pointermove", { clientY: targetY });
  svg.dispatch("pointerup", {});

  assert.equal(DT._runtime.st.weights.very_hard["1"], 80);
  const vanLineAfterDrag = svg.querySelector("polyline.eq-vanilla-line");
  assert.equal(vanLineAfterDrag.getAttribute("points"), ptsBefore);

  const easyPill = dom.byId("eq-mode-bar").querySelector('button[data-mode="easy"]');
  easyPill.click();
  assert.equal(DT._runtime.st.activeMode, "easy");
  assert.equal(svg.querySelector("polyline.eq-vanilla-line").getAttribute("points"), ptsBefore);

  const poolSel = dom.byId("eq-pool-select");
  poolSel.value = "swappable";
  poolSel.dispatch("change");
  assert.notEqual(svg.querySelector("polyline.eq-vanilla-line").getAttribute("points"), ptsBefore);
});

test("2-way JSON sync updates weights and ranks both ways and builds valid option_order payload", async () => {
  const payload = sampleDifficultyPayload();
  const { win, dom, dataDom } = loadScripts({
    fetchMock: async url => ({ ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) })
  });
  const DT = win.DifficultyTab;
  await DT.render(dataDom.table);

  const jsonBox = dom.byId("eq-json-box");
  const initJson = JSON.parse(jsonBox.value);
  assert.deepEqual(initJson.option_order, Array.from(DT.OPTION_ORDER));
  assert.deepEqual(initJson.enemy_rank_changes, {});
  assert.equal(initJson.enemy_mode_weights.very_easy["1"], 33);

  const edited = JSON.parse(jsonBox.value);
  edited.enemy_mode_weights.hard["10"] = 44;
  edited.enemy_rank_changes = { Enemy_Keese: 3 };
  jsonBox.value = JSON.stringify(edited, null, 2);
  jsonBox.dispatch("input");

  assert.equal(DT._runtime.st.weights.hard["10"], 44);
  assert.equal(DT._runtime.st.ranks.Enemy_Keese, 3);
  assert.match(dom.byId("eq-subtitle").textContent, /5 placeable kinds · 2 changes/);
  assert.equal(dom.byId("eq-json-status").textContent, "✓ Live synced from JSON");

  jsonBox.value = "{bad json";
  jsonBox.dispatch("input");
  assert.equal(dom.byId("eq-json-status").textContent, "Editing… (invalid JSON)");
  assert.equal(jsonBox.classList.contains("eq-json-err"), true);

  const includeAll = dom.byId("eq-include-all");
  includeAll.checked = true;
  includeAll.dispatch("change");
  const fullJson = JSON.parse(jsonBox.value);
  assert.equal(fullJson.enemy_rank_changes, undefined);
  assert.equal(Object.keys(fullJson.enemy_ranks).length, 5);
  assert.equal(fullJson.enemy_ranks.Enemy_Keese, 3);

  const aliasJson = {
    enemy_mode_weights: {
      easier: { "1": 19, "2": 18, "3": 17, "4": 16, "5": 15, "6": 14, "7": 13, "8": 12, "9": 11, "10": 10 },
      nightmare: { "1": 1, "2": 2, "3": 3, "4": 4, "5": 5, "6": 6, "7": 7, "8": 8, "9": 9, "10": 99 }
    }
  };
  jsonBox.value = JSON.stringify(aliasJson);
  jsonBox.dispatch("input");
  assert.equal(DT._runtime.st.weights.easy["1"], 19);
  assert.equal(DT._runtime.st.weights.very_hard["10"], 99);

  dom.byId("eq-reset-btn").click();
  assert.equal(DT._runtime.st.weights.hard["10"], 6);
  assert.equal(DT._runtime.st.ranks.Enemy_Keese, 1);
  assert.match(dom.byId("eq-subtitle").textContent, /0 changes/);
});

test("enemy grid dynamically displays kinds.length, filters by search, and sorts cleanly", async () => {
  const payload = sampleDifficultyPayload();
  const { win, dom, dataDom } = loadScripts({
    fetchMock: async url => ({ ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) })
  });
  await win.DifficultyTab.render(dataDom.table);

  const rowsAll = dom.byId("eq-enemy-grid").querySelectorAll(".eq-enemy-row");
  assert.equal(rowsAll.length, 5);
  assert.match(dom.doc.querySelector("#eq-root").textContent || dom.byId("eq-subtitle").textContent, /5 placeable kinds/);

  const search = dom.byId("eq-enemy-q");
  search.value = "air";
  search.dispatch("input");
  const airRows = dom.byId("eq-enemy-grid").querySelectorAll(".eq-enemy-row");
  assert.equal(airRows.length, 1);
  assert.equal(airRows[0].querySelector(".eq-enemy-name").textContent, "Keese");

  search.value = "";
  search.dispatch("input");
  const sortSel = dom.byId("eq-sort-select");
  sortSel.value = "rankDesc";
  sortSel.dispatch("change");
  const sortedNames = dom.byId("eq-enemy-grid").querySelectorAll(".eq-enemy-name").map(n => n.textContent);
  assert.equal(sortedNames[0], "Custom Dark Link");
});

test("Save posts { weights, ranks } and Export posts {} with clear feedback", async () => {
  const payload = sampleDifficultyPayload();
  const calls = [];
  const { win, dom, dataDom } = loadScripts({
    fetchMock: async (url, opts) => {
      const method = (opts && opts.method) || "GET";
      const body = opts && opts.body ? JSON.parse(opts.body) : null;
      calls.push({ url, method, body, headers: opts && opts.headers });
      if (url === "/api/enemies/difficulty" && method === "GET") {
        return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      }
      if (url === "/api/enemies/difficulty" && method === "POST") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            ok: true,
            weights_path: "data/enemy_mode_weights.json",
            weights: body.weights,
            updated_ranks: body.ranks
          })
        };
      }
      if (url === "/api/enemies/export" && method === "POST") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            target: "wt/ootrr/er-v2",
            export: { code: 0, lines: ["exported 5 files"] },
            check: { code: 0, lines: ["0 errors"] }
          })
        };
      }
      throw new Error("unexpected " + method + " " + url);
    }
  });
  const DT = win.DifficultyTab;
  await DT.render(dataDom.table);

  const rankSel = dom.byId("eq-enemy-grid").querySelector('select[data-id="Enemy_Keese"]');
  rankSel.value = "2";
  rankSel.dispatch("change");
  const wInp = dom.byId("eq-inputs").querySelector('input[data-rank="1"]');
  wInp.value = "12";
  wInp.dispatch("input");

  await dom.byId("eq-save-btn").click();
  const postSave = calls.find(c => c.url === "/api/enemies/difficulty" && c.method === "POST");
  assert.ok(postSave);
  assert.equal(postSave.headers["Content-Type"], "application/json");
  assert.equal(postSave.body.weights.very_hard["1"], 12);
  assert.deepEqual(JSON.parse(JSON.stringify(postSave.body.ranks)), { Enemy_Keese: 2 });
  assert.match(dom.byId("eq-action-msg").textContent, /Saved weights \+ 1 kind rank/);
  assert.match(dom.byId("eq-subtitle").textContent, /0 changes/);

  await dom.byId("eq-export-btn").click();
  const postExp = calls.find(c => c.url === "/api/enemies/export" && c.method === "POST");
  assert.ok(postExp);
  assert.deepEqual(JSON.parse(JSON.stringify(postExp.body)), {});
  assert.match(dom.byId("eq-action-msg").textContent, /Exported & checked cleanly/);
  assert.match(dom.byId("eq-export-out").textContent, /Export \(exit 0\)/);
  assert.match(dom.byId("eq-export-out").textContent, /Checker \(exit 0\)/);

  const zeroEdit = JSON.parse(dom.byId("eq-json-box").value);
  for (let i = 1; i <= 10; i++) zeroEdit.enemy_mode_weights.easy[String(i)] = 0;
  dom.byId("eq-json-box").value = JSON.stringify(zeroEdit);
  dom.byId("eq-json-box").dispatch("input");
  const saveCountBeforeZero = calls.filter(c => c.url === "/api/enemies/difficulty" && c.method === "POST").length;
  await dom.byId("eq-save-btn").click();
  const saveCountAfterZero = calls.filter(c => c.url === "/api/enemies/difficulty" && c.method === "POST").length;
  assert.equal(saveCountAfterZero, saveCountBeforeZero);
  assert.match(dom.byId("eq-action-msg").textContent, /Easy weights must sum to more than 0/);
});

test("data.js keeps enemy_rando_difficulty un-gated, hides export when can_export is false, hands groups to RomFS, opens score_manager (and legacy ui_manager), and toggles Sources popover", async () => {
  const textOf = node => {
    if (typeof node === "string") return node;
    if (!node || typeof node !== "object") return "";
    if (node.nodeType === 3) return node.textContent || "";
    if (node.children && node.children.length) return node.children.map(textOf).join("");
    return node.textContent || "";
  };
  const payload = sampleDifficultyPayload();
  const tablesPayload = {
    sources: { mod: "", modkit: false },
    kinds: [],
    placements: [],
    gates: [
      { id: "gate_1", name: "Deku Gate", map: "Deku", custom: true, held: false, guards: 2, walls: 1, has_zone: true, in_goal: true, status: "ready", reason: "", sources: ["gates.json"], graph_key: "" },
      { id: "gate_van", name: "Dodongo Gate", map: "Dodongo", custom: false, held: true, guards: 1, walls: 0, has_zone: false, in_goal: false, status: "needs_work", reason: "test", sources: ["romfs"], graph_key: "map:Dodongo:1" }
    ],
    groups: [
      { map: "Deku", stem: "Room1Logic", enemies: "Deku Baba", actors: 4, in_gates: true, has_enemies: true, graph_key: "map:Deku:1" },
      { map: "Forest", stem: "EmptyGroup", enemies: "", actors: 2, in_gates: false, has_enemies: false, graph_key: "map:Forest:2" }
    ]
  };

  const offCtx = loadScripts({
    files: ["difficulty.js", "data.js"],
    windowExtra: { LONGSHOT_MOD: false },
    fetchMock: async url => {
      if (url === "/api/enemies/difficulty") {
        return { ok: true, status: 200, json: async () => ({ ...JSON.parse(JSON.stringify(payload)), can_export: false }) };
      }
      if (url === "/api/tables/summary") return { ok: true, status: 200, json: async () => tablesPayload };
      throw new Error("unexpected " + url);
    }
  });
  await offCtx.win.DataStudio.applyHash(new URLSearchParams("sub=enemy_rando_difficulty"));
  const offBtn = offCtx.dom.doc.querySelector('#dt-subtabs button[data-sub="enemy_rando_difficulty"]');
  assert.equal(offBtn.hidden, false);
  assert.equal(offBtn.classList.contains("on"), true);
  assert.equal(offCtx.win.DataStudio.getHashParams(), "sub=enemy_rando_difficulty");
  assert.equal(offCtx.dataDom.q.hidden, true);
  assert.equal(offCtx.dataDom.mp.hidden, true);
  assert.equal(offCtx.dataDom.clr.hidden, true);
  assert.equal(offCtx.dataDom.goalbar.style.display, "none");
  assert.ok(offCtx.dom.byId("eq-root"));
  assert.equal(offCtx.dom.byId("eq-export-btn").hidden, true);

  let diffLoads = 0;
  let scoreOpens = 0;
  let scoreReloads = 0;
  const logicCalls = [];
  const romfsCalls = [];
  const onCtx = loadScripts({
    files: ["difficulty.js", "data.js"],
    windowExtra: {
      LONGSHOT_MOD: true,
      DevTools: {
        currentTab: () => "data",
        syncHash: push => onCtx.hashSyncs.push(!!push),
        openLogic: (sub, filter) => logicCalls.push({ sub, filter }),
        openRomfs: (sub, filter) => romfsCalls.push({ sub, filter })
      },
      ScoreWeights: {
        open: async () => { scoreOpens++; },
        reload: async () => { scoreReloads++; }
      }
    },
    fetchMock: async url => {
      if (url === "/api/enemies/difficulty") {
        diffLoads++;
        return { ok: true, status: 200, json: async () => ({ ...JSON.parse(JSON.stringify(payload)), can_export: true }) };
      }
      if (url === "/api/tables/summary") return { ok: true, status: 200, json: async () => tablesPayload };
      throw new Error("unexpected " + url);
    }
  });
  await onCtx.win.DataStudio.applyHash(new URLSearchParams("sub=enemy_rando_difficulty"));
  const onBtn = onCtx.dom.doc.querySelector('#dt-subtabs button[data-sub="enemy_rando_difficulty"]');
  assert.equal(onBtn.hidden, false);
  assert.equal(onBtn.classList.contains("on"), true);
  assert.equal(onCtx.win.DataStudio.getHashParams(), "sub=enemy_rando_difficulty");
  assert.equal(onCtx.dataDom.q.hidden, true);
  assert.equal(onCtx.dataDom.mp.hidden, true);
  assert.equal(onCtx.dataDom.clr.hidden, true);
  assert.equal(onCtx.dataDom.goalbar.style.display, "none");
  assert.ok(onCtx.dom.byId("eq-root"));
  assert.equal(onCtx.dom.byId("eq-export-btn").hidden, false);
  assert.equal(diffLoads, 1);

  await onCtx.win.DataStudio.reload();
  assert.equal(diffLoads, 2);

  await onCtx.win.DataStudio.open("kinds");
  assert.equal(onCtx.dataDom.q.hidden, false);
  assert.equal(onCtx.dataDom.mp.hidden, false);
  assert.equal(onCtx.dataDom.clr.hidden, false);
  assert.equal(onCtx.dataDom.goalbar.style.display, "flex");

  await onCtx.win.DataStudio.open("gates");
  assert.equal(onCtx.dom.doc.querySelector('#dt-subtabs button[data-sub="gates"]').classList.contains("on"), true);
  assert.equal(onCtx.dataDom.status.textContent, "2 gates");
  assert.match(textOf(onCtx.dataDom.goalbar), /Custom \(1\).*Vanilla \(1\).*Held \(1\)/);
  assert.match(textOf(onCtx.dataDom.table), /Gate \(ID \/ Name\).*Walls \/ Zone.*Deku Gate/);
  await onCtx.win.DataStudio.applyHash(new URLSearchParams("sub=gates&scope=custom"));
  assert.equal(onCtx.dataDom.status.textContent, "1 gate");
  assert.equal(onCtx.win.DataStudio.getHashParams(), "sub=gates&scope=custom");

  assert.equal(onCtx.dom.doc.querySelector('#dt-subtabs button[data-sub="groups"]'), null);
  await onCtx.win.DataStudio.open("groups", "Deku");
  await onCtx.win.DataStudio.applyHash(new URLSearchParams("sub=groups&scope=enemies"));
  assert.deepEqual(romfsCalls, [{ sub: "groups", filter: "Deku" }, { sub: "groups", filter: undefined }]);
  assert.equal(onCtx.win.DataStudio.getHashParams(), "sub=gates&scope=custom");
  assert.equal(onCtx.dataDom.status.textContent, "1 gate");
  assert.doesNotMatch(textOf(onCtx.dataDom.table), /Room1Logic/);

  await onCtx.win.DataStudio.applyHash(new URLSearchParams("sub=checks&q=Kokiri"));
  assert.deepEqual(logicCalls, [{ sub: "data_checks", filter: "Kokiri" }]);

  await onCtx.win.DataStudio.open("score_manager");
  assert.equal(scoreOpens, 1);
  assert.equal(onCtx.dom.doc.querySelector('#dt-subtabs button[data-sub="score_manager"]').classList.contains("on"), true);
  assert.equal(onCtx.dataDom.panelScores.style.display, "flex");
  assert.equal(onCtx.dataDom.table.style.display, "none");
  assert.equal(onCtx.dataDom.q.hidden, true);
  assert.equal(onCtx.win.DataStudio.getHashParams(), "sub=score_manager");
  await onCtx.win.DataStudio.open("kinds");
  await onCtx.win.DataStudio.open("ui_manager");
  assert.equal(scoreOpens, 2);
  assert.equal(onCtx.win.DataStudio.getHashParams(), "sub=score_manager");
  await onCtx.win.DataStudio.open("kinds");
  await onCtx.win.DataStudio.applyHash(new URLSearchParams("sub=ui_manager"));
  assert.equal(scoreOpens, 3);
  assert.equal(onCtx.win.DataStudio.getHashParams(), "sub=score_manager");
  await onCtx.win.DataStudio.reload();
  assert.equal(scoreReloads, 1);

  assert.equal(onCtx.dataDom.helpPop.hidden, true);
  assert.equal(onCtx.dataDom.helpBtn.classList.contains("on"), false);
  onCtx.dataDom.helpBtn.click();
  assert.equal(onCtx.dataDom.helpPop.hidden, false);
  assert.equal(onCtx.dataDom.helpBtn.classList.contains("on"), true);
  assert.equal(onCtx.dataDom.helpPop.querySelector("h4").textContent, "Sources");
  assert.match(textOf(onCtx.dataDom.helpPop), /Reads from:.*setting_heat_entropy\.json/);
  assert.match(textOf(onCtx.dataDom.helpPop), /Writes to:.*setting_heat_entropy\.json/);

  onCtx.dom.doc.dispatch("click", { target: onCtx.dataDom.table });
  assert.equal(onCtx.dataDom.helpPop.hidden, true);
  assert.equal(onCtx.dataDom.helpBtn.classList.contains("on"), false);

  onCtx.dataDom.helpBtn.click();
  assert.equal(onCtx.dataDom.helpPop.hidden, false);
  onCtx.dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(onCtx.dataDom.helpPop.hidden, true);
  assert.equal(onCtx.dataDom.helpBtn.classList.contains("on"), false);

  await onCtx.win.DataStudio.open("kinds");
  assert.equal(onCtx.dataDom.panelScores.style.display, "none");
  assert.equal(onCtx.dataDom.table.style.display, "");
});

test("saveChanges preserves in-flight weight and rank edits and surfaces weights_error warnings", async () => {
  const payload = sampleDifficultyPayload();
  payload.weights_error = "enemy_mode_weights.json: invalid JSON";
  let resolvePost;
  const { win, dom, dataDom } = loadScripts({
    files: ["difficulty.js"],
    fetchMock: async (url, opts) => {
      const method = (opts && opts.method) || "GET";
      if (url === "/api/enemies/difficulty" && method === "GET") {
        return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      }
      if (url === "/api/enemies/difficulty" && method === "POST") {
        return new Promise(r => { resolvePost = r; });
      }
      throw new Error("unexpected " + method + " " + url);
    }
  });
  const DT = win.DifficultyTab;
  await DT.render(dataDom.table);
  assert.match(dom.byId("eq-action-msg").textContent, /Invalid weights file \(loaded defaults\)/);

  const wInp = dom.byId("eq-inputs").querySelector('input[data-rank="1"]');
  wInp.value = "12";
  wInp.dispatch("input");
  const pendingSave = DT.saveChanges();

  const rankSel = dom.byId("eq-enemy-grid").querySelector('select[data-id="Enemy_Keese"]');
  rankSel.value = "4";
  rankSel.dispatch("change");
  wInp.value = "15";
  wInp.dispatch("input");

  resolvePost({
    ok: true,
    status: 200,
    json: async () => ({
      ok: true,
      weights_path: "data/enemy_mode_weights.json",
      weights: {
        ...payload.weights,
        very_hard: { ...payload.weights.very_hard, "1": 12 }
      },
      updated_ranks: {}
    })
  });
  await pendingSave;
  assert.equal(DT._runtime.st.weights.very_hard["1"], 15);
  assert.equal(DT._runtime.st.ranks.Enemy_Keese, 4);
  assert.equal(DT._runtime.st.savedRanks.Enemy_Keese, 1);
  assert.match(dom.byId("eq-subtitle").textContent, /2 changes/);
  assert.match(dom.byId("eq-action-msg").textContent, /2 in-flight edits kept unsaved/);
});

test("saveBtn title adapts to data_source (data_dir vs modkit)", async () => {
  const payload = sampleDifficultyPayload();
  payload.data_source = "data_dir";
  payload.can_export = false;
  const { dom, win, dataDom } = loadScripts({
    files: ["difficulty.js"],
    fetchMock: async url => {
      if (url === "/api/enemies/difficulty") return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      throw new Error("unexpected " + url);
    }
  });
  await win.DifficultyTab.render(dataDom.table);
  assert.match(dom.byId("eq-save-btn").title, /--data/);
  assert.equal(dom.byId("eq-export-btn").hidden, true);
});

test("Placements sub-tab renders canonical Swappable Placements Goal progress bar, defaults to In Goal, and filters all chips", async () => {
  const summary = {
    sources: { romfs: true, mod: null, modkit: true },
    placements_goal: {
      goal_total: 4,
      can_be_swapped: 2,
      remaining: 2,
      pct: 50.0,
      room_logic: { ok: 2, untested: 1, blocked: 1 },
      spot_geometry: { verified: 1, auto_captured: 2, needs_fix: 1 },
      both_ok_and_verified: 1,
      out_of_goal: { total: 1, vanilla_enemy_exceptions: 1, extra: 0, non_enemy_scope: 0 }
    },
    kinds: [],
    gates: [],
    groups: [],
    placements: [
      { kind: "Enemy_Keese", map: "DekuTree", hash: "1", scope: "enemy", in_goal: true, can_be_swapped: true, room_logic_status: "ok", spot_geometry_status: "verified", status: "swapped", reason: "", pos: [0, 0, 0], groups: [] },
      { kind: "Enemy_Stalfos", map: "ForestTemple", hash: "2", scope: "enemy", in_goal: true, can_be_swapped: true, room_logic_status: "ok", spot_geometry_status: "auto_captured", status: "swapped", reason: "", pos: [1, 0, 0], groups: [] },
      { kind: "Enemy_Anubis", map: "SpiritTemple", hash: "3", scope: "enemy", in_goal: true, can_be_swapped: false, room_logic_status: "untested", spot_geometry_status: "needs_fix", status: "in scope, not yet", reason: "untested", pos: [2, 0, 0], groups: [] },
      { kind: "Enemy_Moblin", map: "SacredForestMeadow", hash: "4", scope: "enemy", in_goal: true, can_be_swapped: false, room_logic_status: "blocked", spot_geometry_status: "auto_captured", status: "needs fixing", reason: "crash", pos: [3, 0, 0], groups: [] },
      { kind: "Enemy_Skulltula_Gold", map: "KokiriForest", hash: "5", scope: "gold_skulltula", in_goal: false, can_be_swapped: false, room_logic_status: "out_of_scope", spot_geometry_status: "auto_captured", status: "out of scope", reason: "", pos: [4, 0, 0], groups: [] }
    ]
  };
  const { win, dataDom } = loadScripts({
    files: ["data.js"],
    fetchMock: async url => {
      if (url === "/api/tables/summary") return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(summary)) };
      throw new Error("unexpected " + url);
    }
  });

  const textOf = n => (n.textContent || "") + (n.children || []).map(textOf).join("");
  await win.DataStudio.open("placements");
  assert.equal(dataDom.goalProgress.hidden, false);
  const gpText = textOf(dataDom.goalProgress);
  assert.match(gpText, /Swappable Placements Goal: 2 \/ 4 \(50\.0%\)/);
  assert.match(gpText, /Room Logic: 2\/4 \(untested 1, blocked 1\)/);
  assert.match(gpText, /Spot Geometry: 1\/4 \(auto 2, needs_fix 1\)/);
  assert.match(gpText, /Both: 1\/4/);
  assert.match(gpText, /check_enemy_data\.py --goals/);

  const rowCount = () => dataDom.table.querySelectorAll("tbody tr").length;
  assert.equal(rowCount(), 4);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements");

  const clickChip = prefix => {
    const btn = dataDom.goalbar.querySelectorAll("button").find(b => b.textContent.startsWith(prefix));
    assert.ok(btn, "missing chip: " + prefix);
    btn.click();
  };

  clickChip("Remaining (2)");
  assert.equal(rowCount(), 2);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=remaining");

  clickChip("Untested (1)");
  assert.equal(rowCount(), 1);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=rl_untested");

  clickChip("Blocked (1)");
  assert.equal(rowCount(), 1);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=rl_blocked");

  clickChip("Auto (2)");
  assert.equal(rowCount(), 2);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=sg_auto");

  clickChip("Needs Fix (1)");
  assert.equal(rowCount(), 1);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=sg_fix");

  clickChip("Out of Scope (1)");
  assert.equal(rowCount(), 1);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=out");

  clickChip("All (5)");
  assert.equal(rowCount(), 5);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements&goal=all");

  clickChip("In Goal (4)");
  assert.equal(rowCount(), 4);
  assert.equal(win.DataStudio.getHashParams(), "sub=placements");

  dataDom.helpBtn.click();
  assert.match(textOf(dataDom.helpPop), /placements_goal/);
  assert.match(textOf(dataDom.helpPop), /check_enemy_data\.py --goals/);
});
