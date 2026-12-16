import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const scriptPath = path.join(pageDir, "score_weights.js");
const shellPath = path.join(pageDir, "shell.js");
const panelPath = path.join(pageDir, "panel.js");
const htmlPath = path.join(pageDir, "index.html");

function makeDom() {
  const byId = new Map();
  const docListeners = {};
  const doc = {
    body: { dataset: { tab: "scores" } },
    activeElement: null,
    listeners: docListeners,
    addEventListener(type, fn) {
      (docListeners[type] = docListeners[type] || []).push(fn);
    },
    dispatch(type, ev) {
      for (const fn of docListeners[type] || []) fn(ev);
    },
    createElement(tag) {
      return mkEl(tag, "http://www.w3.org/1999/xhtml");
    },
    createElementNS(ns, tag) {
      return mkEl(tag, ns);
    },
    createTextNode(text) {
      return { nodeType: 3, textContent: String(text) };
    },
    getElementById(id) {
      return byId.get(id) || null;
    },
    registerRoot(el) {
      rootDoc.append(el);
      return el;
    },
    querySelectorAll(sel) {
      return matchTree(rootDoc, sel);
    },
    querySelector(sel) {
      return matchTree(rootDoc, sel)[0] || null;
    }
  };

  function makeClassList(owner) {
    return {
      toggle(cls, force) {
        const set = new Set(String(owner.className || "").split(/\s+/).filter(Boolean));
        const next = force === undefined ? !set.has(cls) : !!force;
        if (next) set.add(cls);
        else set.delete(cls);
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
    };
  }

  function matchesSimple(node, part) {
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
    if (tagPart.startsWith("#")) {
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
      const actual = node.attributes ? node.attributes[k] : undefined;
      if (v === undefined) {
        if (actual === undefined) return false;
      } else if (String(actual) !== v) {
        return false;
      }
    }
    return true;
  }

  function matchTree(root, sel) {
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
  }

  function collectText(node) {
    if (typeof node === "string") return node;
    if (!node || typeof node !== "object") return "";
    if (node.nodeType === 3) return node.textContent || "";
    if (node.children && node.children.length > 0) {
      return node.children.map(collectText).join("");
    }
    return node.textContent || "";
  }

  function mkEl(tag, ns) {
    const listeners = {};
    const attrs = {};
    const node = {
      tagName: String(tag).toUpperCase(),
      namespaceURI: ns,
      children: [],
      parent: null,
      attributes: attrs,
      dataset: {},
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
      removeAttribute(k) {
        delete attrs[k];
        if (k === "class") node.className = "";
        else if (k === "id") node.id = "";
        else if (k.startsWith("data-")) {
          const dk = k.slice(5).replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
          delete node.dataset[dk];
        }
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
      focus() {
        doc.activeElement = node;
        return node.dispatch("focus");
      },
      blur() {
        if (doc.activeElement === node) doc.activeElement = null;
        return node.dispatch("blur");
      },
      closest(sel) {
        let cur = node;
        while (cur) {
          if (matchesSimple(cur, sel)) return cur;
          cur = cur.parent;
        }
        return null;
      },
      append(...args) {
        for (const a of args) {
          if (a === null || a === undefined) continue;
          if (typeof a === "object") a.parent = node;
          node.children.push(a);
        }
      },
      replaceChildren(...args) {
        for (const c of node.children) {
          if (c && typeof c === "object" && doc.activeElement && isDescendant(doc.activeElement, c)) {
            doc.activeElement = null;
          }
        }
        node.children = [];
        node.append(...args);
      },
      querySelector(sel) {
        return matchTree(node, sel)[0] || null;
      },
      querySelectorAll(sel) {
        return matchTree(node, sel);
      },
      getBoundingClientRect() {
        return { left: 100, right: 122, top: 80, bottom: 102, width: 22, height: 22 };
      },
      allText() {
        return collectText(node);
      }
    };
    let internalId = "";
    Object.defineProperty(node, "id", {
      get() { return internalId; },
      set(val) {
        internalId = String(val);
        if (internalId) byId.set(internalId, node);
      }
    });
    node.classList = makeClassList(node);
    return node;
  }

  function isDescendant(target, ancestor) {
    let cur = target;
    while (cur) {
      if (cur === ancestor) return true;
      cur = cur.parent;
    }
    return false;
  }

  const rootDoc = mkEl("div", "http://www.w3.org/1999/xhtml");
  const panel = mkEl("div", "http://www.w3.org/1999/xhtml");
  panel.id = "panel-scores";
  doc.registerRoot(panel);

  return { doc, byId: id => doc.getElementById(id), panel };
}

function loadScoreWeights({ fetchMock, extraGlobals, switchCalls } = {}) {
  const dom = makeDom();
  const win = {
    innerWidth: 1280,
    innerHeight: 800,
    DevTools: {
      switchTab: tab => { if (switchCalls) switchCalls.push(tab); }
    }
  };
  const code = fs.readFileSync(scriptPath, "utf8");
  const sandbox = {
    console,
    Math,
    Number,
    BigInt,
    String,
    Boolean,
    Array,
    Object,
    Set,
    Map,
    JSON,
    Promise,
    Error,
    setTimeout,
    clearTimeout,
    document: dom.doc,
    window: win,
    globalThis: null,
    fetch: fetchMock || (async () => ({ ok: false, status: 404, json: async () => ({ error: "not mocked" }) })),
    ...(extraGlobals || {})
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "score_weights.js" });
  return { sandbox, win, dom };
}

function samplePayload(overrides = {}) {
  return {
    found: true,
    weights_path: "data/setting_heat_entropy.json",
    error: null,
    version: 1,
    settings_count: 5,
    categories: [
      { id: "pool", label: "Pool & Checks", is_entropy: true },
      { id: "keys", label: "Keys & Routing", is_entropy: true },
      { id: "topology", label: "Topology & Logic", is_entropy: true },
      { id: "gating", label: "Gating & Loadout", is_entropy: true },
      { id: "goals_info", label: "Goals & Scouting", is_entropy: true },
      { id: "heat", label: "Heat", is_entropy: false },
      { id: "none", label: "None", is_entropy: false }
    ],
    catalog: [
      {
        id: "shuffle_pots",
        num: 1,
        label: "Shuffle Pots",
        tip: "Randomizes pot contents.",
        kind: "choice",
        tag: "common",
        group: "locations",
        legacy: false,
        unsupported: false,
        deps: [],
        default: "off",
        heading: "Main",
        major: "Item Pool",
        major_id: "pool",
        major_idx: 0,
        minor: "Containers",
        minor_idx: 0,
        hidden: false,
        options: [
          { value: "off", label: "Off", tip: "", hidden: false, is_default: true },
          { value: "dungeons", label: "Dungeons", tip: "Only dungeon pots.", hidden: false, is_default: false },
          { value: "all", label: "All", tip: "", hidden: false, is_default: false }
        ]
      },
      {
        id: "no_heart_drops",
        num: 2,
        label: "No Heart Drops",
        tip: "Removes recovery hearts from drops.",
        kind: "toggle",
        tag: "niche",
        group: "combat",
        legacy: false,
        unsupported: false,
        deps: [],
        default: false,
        heading: "Main",
        major: "Combat",
        major_id: "combat",
        major_idx: 1,
        minor: "Survival",
        minor_idx: 0,
        hidden: false,
        options: [
          { value: "false", label: "Off", tip: "", hidden: false, is_default: true },
          { value: "true", label: "On", tip: "", hidden: false, is_default: false }
        ]
      },
      {
        id: "easy_mode_toggle",
        num: 3,
        label: "Helpful Hints",
        tip: "Defaults on; turning off increases confusion.",
        kind: "toggle",
        tag: "core",
        group: "world",
        legacy: false,
        unsupported: false,
        deps: [],
        default: true,
        heading: "Main",
        major: "World",
        major_id: "world",
        major_idx: 2,
        minor: "Info",
        minor_idx: 0,
        hidden: false,
        options: [
          { value: "false", label: "Off", tip: "", hidden: false, is_default: false },
          { value: "true", label: "On", tip: "", hidden: false, is_default: true }
        ]
      },
      {
        id: "enemy_health",
        num: 4,
        label: "Enemy Health",
        tip: "Scales enemy HP percentage.",
        kind: "number",
        tag: "common",
        group: "combat",
        legacy: false,
        unsupported: false,
        deps: [],
        default: 100,
        heading: "Main",
        major: "Combat",
        major_id: "combat",
        major_idx: 1,
        minor: "Enemies",
        minor_idx: 1,
        hidden: false,
        is_slider: true,
        min: 25,
        max: 500,
        step: 25,
        times: 1,
        min_label: "Insta-kill"
      },
      {
        id: "starting_items",
        num: 5,
        label: "Starting Items",
        tip: "Items Link starts with.",
        kind: "multi",
        tag: "core",
        group: "loadout",
        legacy: false,
        unsupported: false,
        deps: [],
        default: [],
        heading: "Main",
        major: "World",
        major_id: "world",
        major_idx: 2,
        minor: "Loadout",
        minor_idx: 1,
        hidden: false,
        per_item: true,
        default_count: 0,
        options: [
          { value: "ocarina", label: "Ocarina", tip: "", hidden: false, is_default: false },
          { value: "bow", label: "Bow", tip: "", hidden: false, is_default: false }
        ]
      }
    ],
    presets: {
      default: {
        shuffle_pots: "off",
        no_heart_drops: false,
        easy_mode_toggle: true,
        enemy_health: 100,
        starting_items: []
      },
      max_heat: {
        shuffle_pots: "off",
        no_heart_drops: true,
        easy_mode_toggle: true,
        enemy_health: 500,
        starting_items: ["ocarina", "bow"]
      },
      max_entropy: {
        shuffle_pots: "all",
        no_heart_drops: false,
        easy_mode_toggle: false,
        enemy_health: 100,
        starting_items: []
      }
    },
    weights: {
      version: 1,
      settings: {
        shuffle_pots: {
          category: "pool",
          options: {
            off: { entropy: 0, heat: 0 },
            dungeons: { entropy: 20, heat: 0 },
            all: { entropy: 90, heat: 0 }
          }
        },
        no_heart_drops: {
          category: "heat",
          options: {
            false: { entropy: 0, heat: 0 },
            true: { entropy: 0, heat: 20 }
          }
        },
        easy_mode_toggle: {
          category: "goals_info",
          options: {
            false: { entropy: 10, heat: 0 },
            true: { entropy: 0, heat: 0 }
          }
        },
        enemy_health: {
          category: "heat",
          knots: [
            { value: 25, entropy: 0, heat: -10 },
            { value: 100, entropy: 0, heat: 0 },
            { value: 500, entropy: 0, heat: 78 }
          ]
        },
        starting_items: {
          category: "gating",
          options: {},
          per_item: { entropy: -2, heat: 1 }
        },
        retired_legacy_setting: {
          category: "none",
          options: { off: { entropy: 0, heat: 0 } }
        }
      }
    },
    summary: {
      schema_count: 5,
      weights_count: 6,
      mapped_count: 5,
      missing_ids: [],
      unknown_ids: ["retired_legacy_setting"],
      default: { heat: 0, raw_heat: 0, entropy: 0, raw_entropy: 0, entropy_categories: { pool: 0, keys: 0, topology: 0, gating: 0, goals_info: 0 } },
      max_heat: { heat: 100, raw_heat: 100, entropy: 0, raw_entropy: -4, entropy_categories: { pool: 0, keys: 0, topology: 0, gating: -4, goals_info: 0 } },
      max_entropy: { heat: 0, raw_heat: 0, entropy: 100, raw_entropy: 100, entropy_categories: { pool: 90, keys: 0, topology: 0, gating: 0, goals_info: 10 } }
    },
    ...overrides
  };
}

test("score_weights.js and index.html contain zero unsafe sinks, zero comments, and sw-prefixed functions", () => {
  const js = fs.readFileSync(scriptPath, "utf8");
  const html = fs.readFileSync(htmlPath, "utf8");
  for (const [name, src] of [["score_weights.js", js], ["index.html", html]]) {
    for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write"]) {
      assert.equal(src.includes(bad), false, `${name} must not contain ${bad}`);
    }
    assert.equal(/\beval\s*\(/.test(src), false, `${name} must not call eval`);
  }
  assert.equal(js.includes("/*"), false, "score_weights.js must have no block comments");
  for (const line of js.split(/\r?\n/)) {
    const stripped = line.replace(/"http:\/\/www\.w3\.org\/2000\/svg"/g, "\"\"");
    assert.equal(stripped.includes("//"), false, `score_weights.js must have no line comments: ${line}`);
  }
  const otherScripts = fs.readdirSync(pageDir).filter(f => f.endsWith(".js") && f !== "score_weights.js");
  const existingFns = new Map();
  for (const f of otherScripts) {
    const src = fs.readFileSync(path.join(pageDir, f), "utf8");
    for (const line of src.split(/\r?\n/)) {
      const m = /^(?:async\s+)?function\s+([A-Za-z0-9_$]+)\s*\(/.exec(line);
      if (m) existingFns.set(m[1], f);
    }
  }
  const swFns = [];
  for (const line of js.split(/\r?\n/)) {
    const m = /^(?:async\s+)?function\s+([A-Za-z0-9_$]+)\s*\(/.exec(line);
    if (m) {
      swFns.push(m[1]);
      assert.ok(m[1].startsWith("sw"), `top-level function ${m[1]} must start with sw`);
      assert.equal(existingFns.get(m[1]), undefined, `duplicate function name ${m[1]}`);
    }
  }
  assert.ok(swFns.length >= 10);
});

test("swEvalKnots matches Rust integer lerp rounding parity", () => {
  const { sandbox } = loadScoreWeights();
  const knots = [
    { value: 25, entropy: 0, heat: -10 },
    { value: 100, entropy: 0, heat: 0 },
    { value: 500, entropy: 0, heat: 8 }
  ];
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 0))), { entropy: 0, heat: -10 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 25))), { entropy: 0, heat: -10 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 50))), { entropy: 0, heat: -7 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 100))), { entropy: 0, heat: 0 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 300))), { entropy: 0, heat: 4 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 500))), { entropy: 0, heat: 8 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots(knots, 999))), { entropy: 0, heat: 8 });

  const oddKnots = [
    { value: 500, entropy: 0, heat: 9 },
    { value: 25, entropy: 0, heat: -10 },
    { value: 100, entropy: 0, heat: 0 }
  ];
  assert.equal(sandbox.swEvalKnots(oddKnots, 300).heat, 5);

  const negSlope = [
    { value: 0, entropy: 0, heat: 0 },
    { value: 10, entropy: 0, heat: -5 }
  ];
  assert.equal(sandbox.swEvalKnots(negSlope, 5).heat, -3);
  assert.equal(sandbox.swEvalKnots(negSlope, 3).heat, -2);
  assert.equal(sandbox.swEvalKnots(negSlope, 2).heat, -1);
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalKnots([], 50))), { entropy: 0, heat: 0 });
});

test("swEvalEntry evaluates boolean, string, number, and per_item array values", () => {
  const { sandbox } = loadScoreWeights();
  const toggleEntry = { category: "heat", options: { false: { entropy: 0, heat: 0 }, true: { entropy: 2, heat: 5 } } };
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(toggleEntry, false))), { entropy: 0, heat: 0 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(toggleEntry, true))), { entropy: 2, heat: 5 });

  const choiceEntry = { category: "pool", options: { off: { entropy: 0, heat: 0 }, all: { entropy: 14, heat: 1 } } };
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(choiceEntry, "all"))), { entropy: 14, heat: 1 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(choiceEntry, "missing"))), { entropy: 0, heat: 0 });

  const numEntry = { category: "heat", knots: [{ value: 25, entropy: 0, heat: -10 }, { value: 100, entropy: 0, heat: 0 }] };
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(numEntry, 50))), { entropy: 0, heat: -7 });

  const listEntry = { category: "gating", options: {}, per_item: { entropy: -2, heat: 1 } };
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(listEntry, ["ocarina", "bow", "hookshot"]))), { entropy: -6, heat: 3 });
  assert.deepEqual(JSON.parse(JSON.stringify(sandbox.swEvalEntry(listEntry, []))), { entropy: 0, heat: 0 });
});

test("swComputeSummary returns Default 0/0 and Max 100/100 and reflects live edits", () => {
  const { sandbox } = loadScoreWeights();
  const payload = samplePayload();
  const s1 = JSON.parse(JSON.stringify(sandbox.swComputeSummary(payload.catalog, payload.weights.settings, payload.presets)));
  assert.equal(s1.default.entropy, 0);
  assert.equal(s1.default.heat, 0);
  assert.equal(s1.default.entropyRaw, 0);
  assert.equal(s1.default.heatRaw, 0);
  assert.equal(s1.max.entropy, 100);
  assert.equal(s1.max.heat, 100);
  assert.equal(s1.max.entropyRaw, 100);
  assert.equal(s1.max.heatRaw, 100);
  assert.deepEqual(s1.maxEntropy.categories, { pool: 90, keys: 0, topology: 0, gating: 0, goals_info: 10 });

  const edited = JSON.parse(JSON.stringify(payload.weights.settings));
  edited.shuffle_pots.options.all.entropy = 95;
  edited.no_heart_drops.options.true.heat = 25;
  edited.no_heart_drops.options.true.entropy = 3;
  edited.shuffle_pots.options.off.heat = -2;
  const s2 = JSON.parse(JSON.stringify(sandbox.swComputeSummary(payload.catalog, edited, payload.presets)));
  assert.equal(s2.default.heat, 0);
  assert.equal(s2.default.heatRaw, -2);
  assert.equal(s2.max.entropy, 100);
  assert.equal(s2.max.entropyRaw, 105);
  assert.equal(s2.max.heat, 100);
  assert.equal(s2.max.heatRaw, 103);
  const mh = JSON.parse(JSON.stringify(sandbox.swEvalPreset(edited, payload.presets.max_heat, payload.catalog)));
  assert.equal(mh.categories.pool, 3);
  assert.equal(mh.categories.gating, -4);
});

test("swBadgeMeta and swFormatBadges format signed, range, per-item, and toggle deltas", () => {
  const { sandbox } = loadScoreWeights();
  const p = samplePayload();
  const byId = new Map(p.catalog.map(c => [c.id, c]));

  const toggleOff = sandbox.swFormatBadges(byId.get("no_heart_drops"), p.weights.settings.no_heart_drops);
  assert.deepEqual(JSON.parse(JSON.stringify(toggleOff)), { entropy: "", heat: "+20" });

  const toggleDefTrue = sandbox.swFormatBadges(byId.get("easy_mode_toggle"), p.weights.settings.easy_mode_toggle);
  assert.deepEqual(JSON.parse(JSON.stringify(toggleDefTrue)), { entropy: "+10", heat: "" });

  const negToggle = sandbox.swFormatBadges(
    { kind: "toggle", default: false },
    { category: "pool", options: { false: { entropy: 0, heat: 0 }, true: { entropy: -2, heat: 0 } } }
  );
  assert.deepEqual(JSON.parse(JSON.stringify(negToggle)), { entropy: "-2", heat: "" });

  const slider = sandbox.swFormatBadges(byId.get("enemy_health"), p.weights.settings.enemy_health);
  assert.deepEqual(JSON.parse(JSON.stringify(slider)), { entropy: "", heat: "-10 \u2013 +78" });

  const choice = sandbox.swFormatBadges(byId.get("shuffle_pots"), p.weights.settings.shuffle_pots);
  assert.deepEqual(JSON.parse(JSON.stringify(choice)), { entropy: "0 \u2013 +90", heat: "" });

  const multi = sandbox.swFormatBadges(byId.get("starting_items"), p.weights.settings.starting_items);
  assert.deepEqual(JSON.parse(JSON.stringify(multi)), { entropy: "-2 / item", heat: "+1 / item" });

  const zero = sandbox.swBadgeMeta(
    byId.get("no_heart_drops"),
    { category: "none", options: { false: { entropy: 0, heat: 0 }, true: { entropy: 0, heat: 0 } } }
  );
  assert.equal(zero, null);
});

test("swFilterCatalog filters by search, major, category, and quick filters", () => {
  const { sandbox } = loadScoreWeights();
  const p = samplePayload();
  const cat = p.catalog;
  const w = p.weights.settings;
  const dirty = new Set(["shuffle_pots"]);

  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { search: "recovery hearts" }, dirty).map(x => x.id),
    ["no_heart_drops"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { search: "Loadout" }, dirty).map(x => x.id),
    ["starting_items"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { major: "combat" }, dirty).map(x => x.id),
    ["no_heart_drops", "enemy_health"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { category: "goals_info" }, dirty).map(x => x.id),
    ["easy_mode_toggle"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { quick: "heat" }, dirty).map(x => x.id),
    ["no_heart_drops", "enemy_health", "starting_items"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { quick: "entropy" }, dirty).map(x => x.id),
    ["shuffle_pots", "easy_mode_toggle", "starting_items"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { quick: "sliders" }, dirty).map(x => x.id),
    ["enemy_health"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { quick: "per_item" }, dirty).map(x => x.id),
    ["starting_items"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { search: "Combat > Survival" }, dirty).map(x => x.id),
    ["no_heart_drops"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(cat, w, { quick: "edited" }, dirty).map(x => x.id),
    ["shuffle_pots"]
  );

  const extraCat = [
    ...cat,
    { id: "hid_opt", label: "Hidden Opt", kind: "toggle", hidden: true, unsupported: false, heading: "Debug", major: "Hidden", major_id: "hid", major_idx: 3, minor: "Misc", minor_idx: 0 },
    { id: "unsup_opt", label: "Unsupported Opt", kind: "toggle", hidden: false, unsupported: true, heading: "In Dev", major: "Port", major_id: "port", major_idx: 4, minor: "WIP", minor_idx: 0 }
  ];
  assert.deepEqual(
    sandbox.swFilterCatalog(extraCat, w, { quick: "hidden" }, dirty).map(x => x.id),
    ["hid_opt"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(extraCat, w, { quick: "unsupported" }, dirty).map(x => x.id),
    ["unsup_opt"]
  );
  assert.deepEqual(
    sandbox.swFilterCatalog(extraCat, w, { quick: "unmapped" }, dirty).map(x => x.id),
    ["hid_opt", "unsup_opt"]
  );
});

test("DOM compact table & drawer render, live edits preserve focus, popover updates, knot add/remove, and Save preserves unknown_ids", async () => {
  const payload = samplePayload();
  const calls = [];
  const elCalls = [];
  const customEl = (tag, props, ...kids) => {
    elCalls.push(tag);
    const node = domRef.doc.createElement(tag);
    Object.assign(node, props || {});
    node.append(...kids);
    return node;
  };
  let domRef;
  const { win, dom } = loadScoreWeights({
    extraGlobals: { el: customEl },
    fetchMock: async (url, opts) => {
      const method = (opts && opts.method) || "GET";
      const body = opts && opts.body ? JSON.parse(opts.body) : null;
      calls.push({ url, method, body });
      if (url === "/api/score-weights" && method === "GET") {
        return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      }
      if (url === "/api/score-weights" && method === "POST") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            ok: true,
            weights_path: "data/setting_heat_entropy.json",
            version: 1,
            settings_count: Object.keys(body.settings).length,
            weights: body,
            summary: {
              schema_count: 5,
              weights_count: Object.keys(body.settings).length,
              mapped_count: 5,
              missing_ids: [],
              unknown_ids: ["retired_legacy_setting"],
              default: { heat: 0, raw_heat: 0, entropy: 0, raw_entropy: 0, entropy_categories: { pool: 0, keys: 0, topology: 0, gating: 0, goals_info: 0 } },
              max_heat: { heat: 95, raw_heat: 95, entropy: 0, raw_entropy: -4, entropy_categories: { pool: 0, keys: 0, topology: 0, gating: -4, goals_info: 0 } },
              max_entropy: { heat: 0, raw_heat: 0, entropy: 98, raw_entropy: 98, entropy_categories: { pool: 88, keys: 0, topology: 0, gating: 0, goals_info: 10 } }
            }
          })
        };
      }
      throw new Error("unexpected " + method + " " + url);
    }
  });
  domRef = dom;

  await win.ScoreWeights.open();
  assert.ok(elCalls.length > 0);
  assert.equal(dom.panel.querySelector(".sw-title").textContent, "Score Manager");
  assert.equal(dom.byId("sw-banner").hidden, true);
  assert.equal(dom.byId("sw-drawer").hidden, true);
  assert.ok(dom.byId("sw-table"));
  assert.equal(dom.panel.querySelectorAll("#sw-cards .sw-row").length, 5);
  assert.match(dom.byId("sw-default-pill").allText(), /Default: 0 \/ 0/);
  assert.match(dom.byId("sw-max-pill").allText(), /Max: 100 \/ 100/);
  assert.equal(dom.byId("sw-default-pill").classList.contains("ok"), true);
  assert.equal(dom.byId("sw-max-pill").classList.contains("ok"), true);

  const svgIcons = dom.panel.querySelectorAll("svg");
  assert.ok(svgIcons.length > 0);
  assert.equal(svgIcons[0].namespaceURI, "http://www.w3.org/2000/svg");

  const potRow = dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="shuffle_pots"]');
  assert.ok(potRow);
  assert.equal(potRow.classList.contains("sel"), false);
  potRow.click();

  const drawer = dom.byId("sw-drawer");
  assert.equal(drawer.hidden, false);
  assert.equal(drawer.getAttribute("data-setting-id"), "shuffle_pots");
  assert.equal(potRow.classList.contains("sel"), true);

  const potTipBtn = drawer.querySelector(".sw-tip-btn");
  potTipBtn.click();
  assert.equal(dom.byId("sw-tooltip").hidden, false);
  assert.match(dom.byId("sw-tooltip").allText(), /0 – \+90/);

  const allEntInp = drawer.querySelector('input[data-opt="all"][data-field="entropy"]');
  allEntInp.focus();
  assert.equal(dom.doc.activeElement, allEntInp);
  allEntInp.value = "88";
  allEntInp.dispatch("input");

  assert.equal(dom.doc.activeElement, allEntInp, "live input edit must not replace or steal focus");
  assert.equal(drawer.querySelector('input[data-opt="all"][data-field="entropy"]'), allEntInp);
  assert.equal(win.ScoreWeights.isDirty(), true);
  assert.equal(dom.byId("sw-unsaved-pill").textContent, "1 unsaved");
  assert.match(dom.byId("sw-max-pill").allText(), /Max: 98 \/ 100/);
  assert.match(drawer.querySelector(".sw-head-badges").allText(), /0 – \+88/);
  assert.equal(potRow.classList.contains("dirty"), true);
  assert.equal(potRow.querySelector(".sw-tag.dirty").hidden, false);
  assert.match(potRow.querySelector(".sw-row-entropy").allText(), /0 – \+88/);
  assert.match(dom.byId("sw-tooltip").allText(), /0 – \+88/);

  const ehRow = dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="enemy_health"]');
  ehRow.click();
  assert.equal(drawer.getAttribute("data-setting-id"), "enemy_health");
  assert.equal(potRow.classList.contains("sel"), false);
  assert.equal(potRow.classList.contains("dirty"), true);
  assert.equal(ehRow.classList.contains("sel"), true);

  drawer.querySelector(".sw-add-knot").click();
  const knotValInputs = drawer.querySelectorAll('input[data-field="value"]');
  assert.equal(knotValInputs.length, 4);
  const rmButtons = drawer.querySelectorAll(".sw-rm-knot");
  assert.equal(rmButtons[0].disabled, false);
  rmButtons[1].click();
  assert.equal(drawer.querySelectorAll('input[data-field="value"]').length, 3);

  await dom.byId("sw-save-btn").click();
  const postCall = calls.find(c => c.url === "/api/score-weights" && c.method === "POST");
  assert.ok(postCall);
  assert.equal(postCall.body.version, 1);
  assert.equal(postCall.body.settings.shuffle_pots.options.all.entropy, 88);
  assert.ok(postCall.body.settings.retired_legacy_setting, "must preserve unknown_ids in POST body");
  assert.equal(win.ScoreWeights.isDirty(), false);
  assert.equal(dom.byId("sw-unsaved-pill").textContent, "0 unsaved");
  assert.equal(potRow.classList.contains("dirty"), false);
  assert.equal(potRow.querySelector(".sw-tag.dirty").hidden, true);
  assert.match(dom.byId("sw-status").textContent, /Server summary.*Max 98\/95/);
});

test("found === false shows warning banner and Open Settings calls DevTools.switchTab('settings')", async () => {
  const switchCalls = [];
  const missingPayload = samplePayload({
    found: false,
    weights_path: "custom/setting_heat_entropy.json",
    error: "custom/setting_heat_entropy.json not found; switch Data Folder in Settings or save to create it",
    settings_count: 0,
    weights: { version: 1, settings: {} }
  });
  const { win, dom } = loadScoreWeights({
    switchCalls,
    fetchMock: async url => {
      if (url === "/api/score-weights") {
        return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(missingPayload)) };
      }
      throw new Error("unexpected " + url);
    }
  });

  await win.ScoreWeights.open();
  const banner = dom.byId("sw-banner");
  assert.equal(banner.hidden, false);
  assert.match(banner.allText(), /not found/);

  const openSettingsBtn = dom.byId("sw-open-settings-btn");
  assert.ok(openSettingsBtn);
  openSettingsBtn.click();
  assert.deepEqual(switchCalls, ["settings"]);
});

test("category select, per_item live edit, Reset Unsaved, duplicate knot validation, and reload/get/post globals", async () => {
  const payload = samplePayload();
  const postCalls = [];
  const getCalls = [];
  const { win, dom } = loadScoreWeights({
    extraGlobals: {
      get: async url => {
        getCalls.push(url);
        return JSON.parse(JSON.stringify(payload));
      },
      post: async (url, body) => {
        postCalls.push({ url, body });
        return {
          ok: true,
          weights_path: "data/setting_heat_entropy.json",
          version: 1,
          settings_count: Object.keys(body.settings).length,
          weights: body,
          summary: payload.summary
        };
      }
    }
  });

  await win.ScoreWeights.open();
  assert.deepEqual(getCalls, ["/api/score-weights"]);

  const drawer = dom.byId("sw-drawer");
  dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="shuffle_pots"]').click();
  const catSel = drawer.querySelector(".sw-cat-select");
  catSel.value = "keys";
  catSel.dispatch("change");
  assert.match(dom.byId("sw-cat-breakdown").allText(), /Keys & Routing: 90/);
  assert.equal(dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="shuffle_pots"] .sw-row-cat').textContent, "Keys & Routing");

  const multiRow = dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="starting_items"]');
  multiRow.click();
  const piHeat = drawer.querySelector('input[data-field="per_item_heat"]');
  piHeat.focus();
  piHeat.value = "3";
  piHeat.dispatch("input");
  assert.equal(dom.doc.activeElement, piHeat);
  assert.match(drawer.querySelector(".sw-head-badges").allText(), /\+3 \/ item/);
  assert.match(multiRow.querySelector(".sw-row-heat").allText(), /\+3 \/ item/);
  assert.match(dom.byId("sw-max-pill").allText(), /Max: 100 \/ 100 \(raw 100\/104\)/);

  dom.byId("sw-reset-btn").click();
  assert.equal(win.ScoreWeights.isDirty(), false);
  assert.match(dom.byId("sw-cat-breakdown").allText(), /Pool & Checks: 90/);
  assert.match(dom.byId("sw-max-pill").allText(), /Max: 100 \/ 100/);
  assert.match(dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="starting_items"] .sw-row-heat').allText(), /\+1 \/ item/);

  const ehRow = dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="enemy_health"]');
  ehRow.click();
  const firstKval = drawer.querySelector('input[data-knot-idx="0"][data-field="value"]');
  firstKval.value = "100";
  firstKval.dispatch("input");
  assert.equal(dom.byId("sw-save-btn").disabled, true);
  assert.equal(drawer.classList.contains("invalid"), true);
  assert.equal(ehRow.classList.contains("invalid"), true);
  assert.equal(ehRow.querySelector(".sw-tag.bad").hidden, false);
  await dom.byId("sw-save-btn").click();
  assert.equal(postCalls.length, 0);

  firstKval.value = "25";
  firstKval.dispatch("input");
  assert.equal(dom.byId("sw-save-btn").disabled, false);
  assert.equal(drawer.classList.contains("invalid"), false);
  assert.equal(ehRow.classList.contains("invalid"), false);

  await win.ScoreWeights.reload();
  assert.equal(getCalls.length, 2);
});

test("column sorting, Hidden/Unsupported/Unmapped chips, Sources popover, Arrow navigation, Escape, and From Rust read-only metadata", async () => {
  const payload = samplePayload();
  payload.catalog.push(
    {
      id: "bridge_stones",
      num: 25,
      label: "Stones for the bridge",
      tip: "How many Spiritual Stones open the bridge.",
      kind: "number",
      tag: "common",
      group: "goal",
      legacy: true,
      unsupported: true,
      deps: ["Rainbow Bridge is Spiritual Stones"],
      default: 3,
      heading: "Main",
      major: "World",
      major_id: "world",
      major_idx: 2,
      minor: "Bridge",
      minor_idx: 2,
      hidden: true,
      is_slider: true,
      min: 0,
      max: 3,
      step: 1,
      times: 1,
      min_label: null,
      options: [
        { value: "legacy_opt", label: "Legacy Choice", tip: "Old option note.", hidden: true, is_default: false }
      ]
    }
  );
  const { win, dom } = loadScoreWeights({
    fetchMock: async url => {
      if (url === "/api/score-weights") {
        return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      }
      throw new Error("unexpected " + url);
    }
  });

  await win.ScoreWeights.open();
  assert.equal(dom.panel.querySelectorAll("#sw-cards .sw-row").length, 6);

  const srcBtn = dom.byId("sw-src-btn");
  const srcPop = dom.byId("sw-src-pop");
  assert.ok(srcBtn && srcPop);
  assert.equal(srcPop.hidden, true);
  srcBtn.click();
  assert.equal(srcPop.hidden, false);
  assert.equal(srcBtn.classList.contains("on"), true);
  assert.equal(srcPop.querySelector("h4").textContent, "Sources");
  assert.match(srcPop.allText(), /Reads from:.*Rust ootrr_core::settings.*setting_heat_entropy\.json/);
  assert.match(srcPop.allText(), /Writes to:.*setting_heat_entropy\.json/);
  dom.doc.dispatch("click", { target: dom.byId("sw-table") });
  assert.equal(srcPop.hidden, true);
  assert.equal(srcBtn.classList.contains("on"), false);

  const rowIds = () => dom.panel.querySelectorAll("#sw-cards .sw-row").map(r => r.getAttribute("data-setting-id"));

  const thSetting = dom.panel.querySelector('#sw-table th[data-sort-col="setting"]');
  thSetting.click();
  assert.match(dom.panel.querySelector('#sw-table th[data-sort-col="setting"]').textContent, /▲/);
  assert.deepEqual(rowIds(), [
    "enemy_health",
    "easy_mode_toggle",
    "no_heart_drops",
    "shuffle_pots",
    "starting_items",
    "bridge_stones"
  ]);
  dom.panel.querySelector('#sw-table th[data-sort-col="setting"]').click();
  assert.match(dom.panel.querySelector('#sw-table th[data-sort-col="setting"]').textContent, /▼/);
  assert.deepEqual(rowIds(), [
    "bridge_stones",
    "starting_items",
    "shuffle_pots",
    "no_heart_drops",
    "easy_mode_toggle",
    "enemy_health"
  ]);

  dom.panel.querySelector('#sw-table th[data-sort-col="entropy"]').click();
  assert.deepEqual(rowIds().slice(0, 3), ["starting_items", "easy_mode_toggle", "shuffle_pots"]);
  dom.panel.querySelector('#sw-table th[data-sort-col="entropy"]').click();
  assert.deepEqual(rowIds().slice(0, 3), ["shuffle_pots", "easy_mode_toggle", "starting_items"]);

  dom.panel.querySelector('#sw-quick-chips button[data-quick="hidden"]').click();
  assert.deepEqual(rowIds(), ["bridge_stones"]);
  dom.panel.querySelector('#sw-quick-chips button[data-quick="unsupported"]').click();
  assert.deepEqual(rowIds(), ["bridge_stones"]);
  dom.panel.querySelector('#sw-quick-chips button[data-quick="unmapped"]').click();
  assert.deepEqual(rowIds(), ["bridge_stones"]);
  assert.equal(dom.byId("sw-filter-count").textContent, "Showing 1 of 6 settings");

  const bridgeRow = dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="bridge_stones"]');
  bridgeRow.click();
  const drawer = dom.byId("sw-drawer");
  assert.equal(drawer.hidden, false);
  const rustBox = drawer.querySelector(".sw-rust-box");
  assert.ok(rustBox);
  assert.match(rustBox.allText(), /From Rust \(read-only\)/);
  assert.equal(rustBox.querySelector('[data-rust-field="id"]').allText(), "bridge_stones");
  assert.equal(rustBox.querySelector('[data-rust-field="num"]').allText(), "25");
  assert.equal(rustBox.querySelector('[data-rust-field="tag"]').allText(), "common");
  assert.equal(rustBox.querySelector('[data-rust-field="group"]').allText(), "goal");
  assert.equal(rustBox.querySelector('[data-rust-field="section"]').allText(), "Main > World > Bridge");
  assert.equal(rustBox.querySelector('[data-rust-field="hidden"]').allText(), "true");
  assert.equal(rustBox.querySelector('[data-rust-field="legacy"]').allText(), "true");
  assert.equal(rustBox.querySelector('[data-rust-field="unsupported"]').allText(), "true");
  assert.equal(rustBox.querySelector('[data-rust-field="deps"]').allText(), "Rainbow Bridge is Spiritual Stones");
  const legOpt = rustBox.querySelector('[data-rust-opt="legacy_opt"]');
  assert.ok(legOpt);
  assert.match(legOpt.allText(), /Legacy Choice/);
  assert.match(legOpt.allText(), /Old option note\./);
  assert.match(legOpt.allText(), /hidden: true/);

  dom.panel.querySelector('#sw-quick-chips button[data-quick="all"]').click();
  dom.panel.querySelector('#sw-table th[data-sort-col="setting"]').click();
  dom.panel.querySelector('#sw-cards .sw-row[data-setting-id="shuffle_pots"]').click();
  const potInp = drawer.querySelector('input[data-opt="all"][data-field="entropy"]');
  potInp.focus();
  potInp.value = "77";
  potInp.dispatch("input");
  dom.doc.dispatch("keydown", { key: "ArrowDown", target: potInp });
  assert.equal(win.ScoreWeights.state.selectedId, "shuffle_pots", "ArrowDown inside input must not step rows");

  potInp.blur();
  dom.doc.dispatch("keydown", { key: "ArrowDown", target: dom.doc.body });
  assert.equal(win.ScoreWeights.state.selectedId, "starting_items");
  assert.equal(drawer.getAttribute("data-setting-id"), "starting_items");
  assert.equal(win.ScoreWeights.state.settings.shuffle_pots.options.all.entropy, 77);

  dom.doc.dispatch("keydown", { key: "ArrowUp", target: dom.doc.body });
  assert.equal(win.ScoreWeights.state.selectedId, "shuffle_pots");
  assert.equal(drawer.querySelector('input[data-opt="all"][data-field="entropy"]').value, "77");

  drawer.querySelector(".sw-tip-btn").click();
  assert.equal(dom.byId("sw-tooltip").hidden, false);
  dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(dom.byId("sw-tooltip").hidden, true, "first Escape closes pinned tooltip");
  assert.equal(drawer.hidden, false, "drawer stays open when Escape closes tooltip");

  dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(drawer.hidden, true, "second Escape closes drawer");
  assert.equal(win.ScoreWeights.state.selectedId, "");
  assert.equal(dom.panel.querySelectorAll("#sw-cards .sw-row.sel").length, 0);

  bridgeRow.click();
  assert.equal(drawer.hidden, false);
  dom.byId("sw-drawer-close").click();
  assert.equal(drawer.hidden, true);
  assert.equal(win.ScoreWeights.state.selectedId, "");
});

test("shell.js routes #tab=scores -> #tab=data&sub=score_manager, openScores(), and #tab=data&sub=checks -> #tab=logic&sub=data_checks", async () => {
  const dom = makeDom();
  dom.doc.body.dataset.tab = "map";
  const tabNames = ["map", "data", "logic", "actor-mod", "romfs", "settings"];
  for (const t of tabNames) {
    const btn = dom.doc.createElement("button");
    btn.id = "tab-" + t;
    dom.doc.registerRoot(btn);
    const p = dom.doc.createElement("div");
    p.id = "panel-" + t;
    dom.doc.registerRoot(p);
  }
  const dtGoalbar = dom.doc.createElement("div");
  dtGoalbar.id = "dt-goalbar";
  const dtTable = dom.doc.createElement("div");
  dtTable.id = "dt-table";
  const panelScores = dom.byId("panel-scores");
  dom.byId("panel-data").append(dtGoalbar, dtTable, panelScores);

  const winListeners = {};
  const loc = { hash: "#tab=scores", pathname: "/", search: "" };
  const historyCalls = [];
  const history = {
    pushState(_s, _t, url) {
      loc.hash = url.startsWith("#") ? url : "";
      historyCalls.push({ op: "push", url });
    },
    replaceState(_s, _t, url) {
      loc.hash = url.startsWith("#") ? url : "";
      historyCalls.push({ op: "replace", url });
    }
  };
  const win = {
    innerWidth: 1280,
    innerHeight: 800,
    location: loc,
    history,
    addEventListener(type, fn) {
      (winListeners[type] = winListeners[type] || []).push(fn);
    },
    dispatch(type, ev) {
      for (const fn of winListeners[type] || []) fn(ev);
    }
  };
  const payload = samplePayload();
  const sandbox = {
    console,
    Math,
    Number,
    BigInt,
    String,
    Boolean,
    Array,
    Object,
    Set,
    Map,
    JSON,
    Promise,
    Error,
    URLSearchParams,
    Event: function Event(type) { this.type = type; },
    setTimeout,
    clearTimeout,
    document: dom.doc,
    window: win,
    location: loc,
    history,
    globalThis: null,
    fetch: async url => {
      if (url === "/api/score-weights") {
        return { ok: true, status: 200, json: async () => JSON.parse(JSON.stringify(payload)) };
      }
      throw new Error("unexpected " + url);
    }
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(scriptPath, "utf8"), sandbox, { filename: "score_weights.js" });

  const openCalls = [];
  const realOpen = win.ScoreWeights.open;
  let lastOpenPromise = null;
  win.ScoreWeights.open = () => {
    openCalls.push("open");
    lastOpenPromise = realOpen();
    return lastOpenPromise;
  };

  vm.runInContext(fs.readFileSync(shellPath, "utf8"), sandbox, { filename: "shell.js" });

  assert.equal(dom.byId("tab-scores"), null);
  assert.equal(win.DevTools.parseHashTab("#tab=scores"), "data");
  assert.equal(win.DevTools.parseHashTab("tab=scores"), "data");
  assert.equal(win.DevTools.parseHashTab("#tab=data&sub=checks"), "logic");
  assert.equal(win.DevTools.parseHashTab("#tab=data&sub=checks&q=Kokiri"), "logic");

  dom.doc.dispatch("DOMContentLoaded", {});
  assert.equal(win.DevTools.currentTab(), "data");
  assert.equal(dom.doc.body.dataset.tab, "data");
  assert.equal(dom.byId("tab-data").classList.contains("on"), true);
  assert.equal(dom.byId("panel-data").style.display, "flex");
  assert.equal(dom.byId("panel-scores").style.display, "flex");
  assert.equal(dom.byId("dt-table").style.display, "none");
  assert.equal(dom.byId("dt-goalbar").style.display, "none");
  assert.equal(dom.byId("panel-map").style.display, "none");
  assert.equal(loc.hash, "#tab=data&sub=score_manager");
  assert.equal(openCalls.length, 1);
  await lastOpenPromise;
  assert.match(dom.byId("sw-default-pill").allText(), /Default: 0 \/ 0/);

  win.DevTools.switchTab("settings", { push: true });
  assert.equal(loc.hash, "#tab=settings");
  assert.equal(dom.byId("panel-data").style.display, "none");
  assert.equal(dom.byId("panel-scores").style.display, "none");

  win.DevTools.switchTab("map");
  win.DevTools.openScores();
  assert.equal(win.DevTools.currentTab(), "data");
  assert.equal(dom.byId("panel-data").style.display, "flex");
  assert.equal(dom.byId("panel-scores").style.display, "flex");
  assert.deepEqual(historyCalls.at(-1), { op: "push", url: "#tab=data&sub=score_manager" });
  assert.equal(openCalls.length, 2);
  await lastOpenPromise;

  win.DevTools.switchTab("romfs", { sub: "flags" });
  assert.equal(win.DevTools.currentTab(), "romfs");
  assert.equal(dom.byId("panel-scores").style.display, "none");
  loc.hash = "#tab=scores";
  win.dispatch("hashchange", {});
  assert.equal(win.DevTools.currentTab(), "data");
  assert.equal(dom.byId("panel-data").style.display, "flex");
  assert.equal(dom.byId("panel-scores").style.display, "flex");
  assert.equal(loc.hash, "#tab=data&sub=score_manager");
  assert.equal(openCalls.length, 3);
  await lastOpenPromise;

  const logicOpenCalls = [];
  const logicHashCalls = [];
  win.LogicEditor = {
    open(opts) { logicOpenCalls.push(opts); },
    applyHash(p) { logicHashCalls.push(p.toString()); }
  };
  loc.hash = "#tab=data&sub=checks&q=Kokiri";
  win.dispatch("hashchange", {});
  assert.equal(win.DevTools.currentTab(), "logic");
  assert.equal(dom.doc.body.dataset.tab, "logic");
  assert.equal(dom.byId("tab-logic").classList.contains("on"), true);
  assert.equal(dom.byId("panel-logic").style.display, "flex");
  assert.equal(dom.byId("panel-data").style.display, "none");
  assert.equal(dom.byId("panel-scores").style.display, "none");
  assert.equal(loc.hash, "#tab=logic&sub=data_checks&q=Kokiri");
  assert.equal(logicHashCalls.at(-1), "sub=data_checks&q=Kokiri");

  win.DevTools.openData("checks", "Chest");
  assert.equal(win.DevTools.currentTab(), "logic");
  assert.equal(loc.hash, "#tab=logic&sub=data_checks&q=Chest");
  assert.deepEqual(JSON.parse(JSON.stringify(logicOpenCalls.at(-1))), { sub: "data_checks", q: "Chest" });
});

test("panel.js applyAll and applyExtraOnly call ScoreWeights.reload()", async () => {
  const dom = makeDom();
  for (const id of ["game", "versions", "checkq", "mismatch"]) {
    const node = dom.doc.createElement("div");
    node.id = id;
    dom.doc.registerRoot(node);
  }
  const el = (tag, props, ...kids) => {
    const node = dom.doc.createElement(tag);
    Object.assign(node, props || {});
    node.append(...kids);
    return node;
  };
  const reloadCounts = { data: 0, logic: 0, gs: 0, scores: 0 };
  let beginResolve = null;
  let refreshResolve = null;
  const storage = new Map();
  const win = {
    DataStudio: { reload: () => { reloadCounts.data += 1; } },
    LogicEditor: { reload: () => { reloadCounts.logic += 1; } },
    GSStudio: { reload: () => { reloadCounts.gs += 1; } },
    ScoreWeights: { reload: () => { reloadCounts.scores += 1; } },
    mapview: {
      S: { map: { name: "Kokiri" } },
      refreshMapActors: async () => {
        if (refreshResolve) {
          const fn = refreshResolve;
          refreshResolve = null;
          fn();
        }
      }
    }
  };
  const sandbox = {
    console,
    Math,
    Number,
    String,
    Boolean,
    Array,
    Object,
    Set,
    Map,
    JSON,
    Promise,
    Error,
    setTimeout,
    clearTimeout,
    document: dom.doc,
    window: win,
    $: id => dom.byId(id),
    el,
    S: { maps: [], mods: [], rows: [], on: {}, map: null },
    HOSTED: false,
    localStorage: {
      getItem: k => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => { storage.set(k, String(v)); }
    },
    validatePath: async () => ({ ok: true, detail: "Valid" }),
    openGame: async () => {},
    saveExtraPaths: async () => {},
    begin: async () => {
      if (beginResolve) {
        const fn = beginResolve;
        beginResolve = null;
        fn();
      }
    }
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(panelPath, "utf8"), sandbox, { filename: "panel.js" });

  sandbox.showGame({
    open: false,
    game_path: "/romfs",
    update_path: "",
    mod_paths: [],
    data_dir: "/ootrr/data"
  });

  const buttons = dom.byId("game").querySelectorAll("button");
  const applyAllBtn = buttons.find(b => b.textContent === "Open / Apply All");
  const applyExtraBtn = buttons.find(b => b.textContent === "Apply Data Folder Only");
  assert.ok(applyAllBtn);
  assert.ok(applyExtraBtn);

  const allDone = new Promise(resolve => { beginResolve = resolve; });
  applyAllBtn.click();
  await allDone;
  assert.deepEqual(reloadCounts, { data: 1, logic: 1, gs: 1, scores: 1 });

  const extraDone = new Promise(resolve => { refreshResolve = resolve; });
  applyExtraBtn.click();
  await extraDone;
  assert.deepEqual(reloadCounts, { data: 2, logic: 2, gs: 2, scores: 2 });
});

test("failed 422 load disables Save and blocks swSave POST", async () => {
  const posts = [];
  const { sandbox, win, dom } = loadScoreWeights({
    extraGlobals: {
      get: async () => {
        const e = new Error("HTTP 422: corrupt JSON");
        e.status = 422;
        throw e;
      },
      post: async (url, body) => {
        posts.push({ url, body });
        return { ok: true };
      }
    }
  });

  await win.ScoreWeights.open();
  const saveBtn = dom.byId("sw-save-btn");
  assert.equal(win.ScoreWeights.state.loaded, false);
  assert.equal(win.ScoreWeights.state.loadFailed, true);
  assert.equal(saveBtn.disabled, true);

  const saved = await sandbox.swSave();
  assert.equal(saved, null);
  assert.equal(posts.length, 0);
});

test("swReload during in-flight load and in-flight save discards stale responses and reloads new folder", async () => {
  const firstPayload = samplePayload({ weights_path: "/old/setting_heat_entropy.json" });
  const secondPayload = samplePayload({ weights_path: "/new/setting_heat_entropy.json" });
  secondPayload.weights.settings.shuffle_pots.options.all.entropy = 45;
  const thirdPayload = samplePayload({ weights_path: "/third/setting_heat_entropy.json" });
  thirdPayload.weights.settings.shuffle_pots.options.all.entropy = 55;

  let getCount = 0;
  let resolveFirstGet = null;
  let resolveSecondGet = null;
  let resolveThirdGet = null;
  let resolvePost = null;
  const posts = [];

  const { sandbox, win } = loadScoreWeights({
    extraGlobals: {
      get: async () => {
        getCount += 1;
        if (getCount === 1) return new Promise(r => { resolveFirstGet = r; });
        if (getCount === 2) return new Promise(r => { resolveSecondGet = r; });
        return new Promise(r => { resolveThirdGet = r; });
      },
      post: async (url, body) => {
        posts.push({ url, body });
        return new Promise(r => { resolvePost = r; });
      }
    }
  });

  const openP = win.ScoreWeights.open();
  await new Promise(r => setTimeout(r, 0));
  const reloadDuringLoad = win.ScoreWeights.reload();
  assert.equal(win.ScoreWeights.state.reloadQueued, true);
  assert.equal(getCount, 1);

  resolveFirstGet(firstPayload);
  await new Promise(r => setTimeout(r, 0));
  assert.equal(getCount, 2);
  resolveSecondGet(secondPayload);
  await Promise.all([openP, reloadDuringLoad]);

  assert.equal(win.ScoreWeights.state.weightsPath, "/new/setting_heat_entropy.json");
  assert.equal(win.ScoreWeights.state.settings.shuffle_pots.options.all.entropy, 45);
  assert.equal(win.ScoreWeights.state.loaded, true);

  const saveP = sandbox.swSave();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(posts.length, 1);
  await win.ScoreWeights.reload();
  assert.equal(win.ScoreWeights.state.reloadQueued, true);

  resolvePost({ ok: true, weights_path: "/new/setting_heat_entropy.json", version: 1, settings_count: 6, weights: firstPayload.weights });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(getCount, 3);
  resolveThirdGet(thirdPayload);
  await saveP;

  assert.equal(win.ScoreWeights.state.weightsPath, "/third/setting_heat_entropy.json");
  assert.equal(win.ScoreWeights.state.settings.shuffle_pots.options.all.entropy, 55);
  assert.equal(win.ScoreWeights.state.loaded, true);
});

test("editor.js Data Checks subtab renders pure-DOM table, Sources popover, hash routing, and zero unsafe sinks", async () => {
  const editorPath = path.join(pageDir, "editor.js");
  const editorSrc = fs.readFileSync(editorPath, "utf8");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write"]) {
    assert.equal(editorSrc.includes(bad), false, `editor.js must not contain ${bad}`);
  }
  assert.equal(/\beval\s*\(/.test(editorSrc), false, "editor.js must not call eval");
  for (const line of editorSrc.split(/\r?\n/)) {
    assert.equal(/^(?:async\s+)?function\s+/.test(line), false, `editor.js must have no top-level functions: ${line}`);
  }

  const dom = makeDom();
  dom.doc.body.dataset.tab = "map";
  for (const t of ["map", "data", "logic", "actor-mod", "romfs", "settings"]) {
    const b = dom.doc.createElement("button");
    b.id = "tab-" + t;
    dom.doc.registerRoot(b);
    const p = dom.doc.createElement("div");
    p.id = "panel-" + t;
    dom.doc.registerRoot(p);
  }
  const mkNode = (tag, id, props = {}) => {
    const n = dom.doc.createElement(tag);
    if (id) n.id = id;
    Object.assign(n, props);
    return n;
  };
  const logicBar = mkNode("div", "logic-bar");
  const logicSubtabs = mkNode("div", "logic-subtabs");
  for (const [sub, label] of [
    ["edit", "Logic Editor"],
    ["cross", "Cross-Map Hashes"],
    ["drops", "Vanilla Drops"],
    ["deps", "Dependency Tree"],
    ["data_checks", "Data Checks"]
  ]) {
    const b = mkNode("button", "", { textContent: label });
    b.dataset.sub = sub;
    if (sub === "edit") b.className = "on";
    logicSubtabs.append(b);
  }
  const leStatus = mkNode("span", "le-status");
  const logicSrcWrap = mkNode("div", "logic-src-wrap", { hidden: true });
  const logicHelpBtn = mkNode("button", "logic-help-btn", { className: "src-help-btn", type: "button", textContent: "?" });
  const logicHelp = mkNode("div", "logic-help", { className: "src-help-pop", hidden: true });
  logicSrcWrap.append(logicHelpBtn, logicHelp);
  logicBar.append(logicSubtabs, leStatus, logicSrcWrap);

  const leWrap = mkNode("div", "le-wrap");
  const leFilters = mkNode("div", "le-filters");
  leFilters.append(
    mkNode("input", "le-q"), mkNode("select", "le-kind"), mkNode("select", "le-area"),
    mkNode("select", "le-file"), mkNode("select", "le-ver"), mkNode("button", "le-clear")
  );
  const leBatch = mkNode("div", "le-batch");
  leBatch.append(mkNode("span", "le-selcnt"), mkNode("input", "le-pat"), mkNode("input", "le-start"), mkNode("span", "le-preview"));
  const leMain = mkNode("div", "le-main");
  leMain.append(mkNode("div", "le-table"), mkNode("div", "le-drawer"));
  leWrap.append(leFilters, leBatch, leMain);

  const crossWrap = mkNode("div", "cross-wrap");
  const vdWrap = mkNode("div", "vd-wrap");
  const deps = mkNode("div", "deps");
  const dcWrap = mkNode("div", "dc-wrap");
  const dcFilters = mkNode("div", "dc-filters");
  const dcQ = mkNode("input", "dc-q", { type: "search" });
  const dcClear = mkNode("button", "dc-clear", { textContent: "Clear" });
  const dcStatus = mkNode("span", "dc-status");
  dcFilters.append(dcQ, dcClear, dcStatus);
  const dcTable = mkNode("div", "dc-table");
  dcWrap.append(dcFilters, dcTable);
  dom.byId("panel-logic").append(logicBar, leWrap, crossWrap, vdWrap, deps, dcWrap);

  const loc = { hash: "", pathname: "/", search: "" };
  const winListeners = {};
  const openedChecks = [];
  const win = {
    innerWidth: 1280,
    innerHeight: 800,
    location: loc,
    history: {
      pushState(_s, _t, url) { loc.hash = url.startsWith("#") ? url : ""; },
      replaceState(_s, _t, url) { loc.hash = url.startsWith("#") ? url : ""; }
    },
    addEventListener(type, fn) { (winListeners[type] = winListeners[type] || []).push(fn); },
    dispatch(type, ev) { for (const fn of winListeners[type] || []) fn(ev); }
  };
  let searchGets = 0;
  let catalogGets = 0;
  const sandbox = {
    console,
    Math,
    Number,
    String,
    Boolean,
    Array,
    Object,
    Set,
    Map,
    JSON,
    Promise,
    Error,
    URLSearchParams,
    Event: function Event(type) { this.type = type; },
    setTimeout,
    clearTimeout,
    document: dom.doc,
    window: win,
    location: loc,
    history: win.history,
    openCheck: name => openedChecks.push(name),
    globalThis: null,
    fetch: async url => {
      if (url === "/api/search") {
        searchGets += 1;
        return {
          ok: true,
          status: 200,
          json: async () => ({
            checks: [
              { n: "KF Mido's House Top Left Chest", area: "Kokiri Forest", maps: ["Kokiri_Mido"], h: ["111"] },
              { n: "KF Kokiri Sword Chest", area: "Kokiri Forest", maps: ["Kokiri"], h: ["222"] },
              { n: "Deku Tree GS Compass Room", area: "Deku Tree", maps: ["Deku"], h: ["333"] }
            ]
          })
        };
      }
      if (url === "/api/editor/catalog") {
        catalogGets += 1;
        return {
          ok: true,
          status: 200,
          json: async () => ({
            files: ["locations.json"],
            rows: [
              { file: "locations.json", idx: 0, name: "KF Kokiri Sword Chest", area: "Kokiri Forest", kind: "chest", status: "verified", verified: true, region: "KF", rule: "True", hashes: ["222"] },
              { file: "locations.json", idx: 1, name: "Deku Tree GS Compass Room", area: "Deku Tree", kind: "gs", status: "likely", verified: false, region: "Deku", rule: "True", hashes: ["333"] }
            ]
          })
        };
      }
      throw new Error("unexpected " + url);
    }
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(editorSrc, sandbox, { filename: "editor.js" });
  vm.runInContext(fs.readFileSync(shellPath, "utf8"), sandbox, { filename: "shell.js" });
  dom.doc.dispatch("DOMContentLoaded", {});

  loc.hash = "#tab=data&sub=checks&q=Mido";
  win.dispatch("hashchange", {});
  await new Promise(r => setTimeout(r, 0));

  assert.equal(win.DevTools.currentTab(), "logic");
  assert.equal(loc.hash, "#tab=logic&sub=data_checks&q=Mido");
  assert.equal(dcWrap.style.display, "flex");
  assert.notEqual(leStatus.style.display, "none");
  assert.equal(leStatus.textContent, "");
  assert.equal(logicSrcWrap.hidden, false);
  assert.equal(dcQ.value, "Mido");
  assert.equal(dcStatus.textContent, "1 check");
  assert.equal(searchGets, 1);

  const grid = dcTable.querySelector("table.dt-grid");
  assert.ok(grid);
  const headers = grid.querySelectorAll("thead th").map(th => th.textContent);
  assert.deepEqual(headers, ["Check", "Area", "Maps", "Open in"]);
  const rows1 = grid.querySelectorAll("tbody tr");
  assert.equal(rows1.length, 1);
  assert.match(rows1[0].allText(), /KF Mido's House Top Left Chest/);

  dcClear.click();
  assert.equal(dcQ.value, "");
  assert.equal(dcStatus.textContent, "3 checks");
  assert.equal(dcTable.querySelectorAll("tbody tr").length, 3);
  assert.equal(win.LogicEditor.getHashParams(), "sub=data_checks");

  assert.equal(logicHelp.hidden, true);
  logicHelpBtn.click();
  assert.equal(logicHelp.hidden, false);
  assert.equal(logicHelpBtn.classList.contains("on"), true);
  assert.equal(logicHelp.querySelector("h4").textContent, "Sources");
  assert.match(logicHelp.allText(), /Reads from:.*logic\/World\/\*\.json.*logic\/\*\.json/);
  assert.match(logicHelp.allText(), /Writes to:.*Read-only/);

  dom.doc.dispatch("click", { target: dcTable });
  assert.equal(logicHelp.hidden, true);
  assert.equal(logicHelpBtn.classList.contains("on"), false);

  logicHelpBtn.click();
  assert.equal(logicHelp.hidden, false);
  dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(logicHelp.hidden, true);

  await win.DevTools.openLogic({ sub: "data_checks", filter: "Sword" });
  assert.equal(dcStatus.textContent, "1 check");
  assert.equal(win.LogicEditor.getHashParams(), "sub=data_checks&q=Sword");

  logicHelpBtn.click();
  assert.equal(logicHelp.hidden, false);

  const rowBtns = dcTable.querySelectorAll("tbody tr")[0].querySelectorAll("button");
  const mapBtn = rowBtns.find(b => b.textContent === "Map");
  const logicBtn = rowBtns.find(b => b.textContent === "Logic");
  assert.ok(mapBtn && logicBtn);

  mapBtn.click();
  assert.equal(win.DevTools.currentTab(), "map");
  assert.deepEqual(openedChecks, ["KF Kokiri Sword Chest"]);

  win.DevTools.switchTab("logic", { skipOpen: true });
  logicBtn.click();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(logicHelp.hidden, true);
  assert.equal(logicSrcWrap.hidden, true);
  assert.equal(dcWrap.style.display, "none");
  assert.equal(leWrap.style.display, "flex");
  assert.equal(dom.byId("le-q").value, "KF Kokiri Sword Chest");
  assert.equal(catalogGets, 1);
  assert.equal(dom.byId("le-table").querySelectorAll("tbody tr").length, 1);
  assert.equal(loc.hash, "#tab=logic&q=KF+Kokiri+Sword+Chest");
});

test("packview.js kindsLink uses DevTools.openData('kinds', id) with window.top and postMessage fallback", async () => {
  const pvPath = path.join(pageDir, "graph", "packview.js");
  const pvSrc = fs.readFileSync(pvPath, "utf8");
  assert.equal(pvSrc.includes("KINDS_PAGE"), false, "packview.js must remove KINDS_PAGE");
  assert.equal(pvSrc.includes("enemy-kinds"), false, "packview.js must not reference enemy-kinds");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write"]) {
    assert.equal(pvSrc.includes(bad), false, `packview.js must not contain ${bad}`);
  }
  assert.equal(/\beval\s*\(/.test(pvSrc), false, "packview.js must not call eval");

  const runPackCard = async ({ parentObj, topObj, framedVal = true }) => {
    const dom = makeDom();
    const origCreate = dom.doc.createElement.bind(dom.doc);
    dom.doc.createElement = tag => {
      const e = origCreate(tag);
      e.appendChild = c => { e.append(c); return c; };
      const origDispatch = e.dispatch.bind(e);
      e.dispatch = (type, ev) => {
        const res = origDispatch(type, ev);
        if (type === "click" && typeof e.onclick === "function") e.onclick(res);
        return res;
      };
      return e;
    };
    dom.doc.body.classList = { add() {}, remove() {} };
    const pvbar = dom.doc.createElement("div");
    pvbar.id = "pvbar";
    const svg = dom.doc.createElement("svg");
    svg.id = "svg";
    dom.doc.registerRoot(pvbar);
    dom.doc.registerRoot(svg);

    const win = {
      parent: parentObj,
      top: topObj,
      location: { pathname: "/graph/logic-graphs.html", hash: "" }
    };
    const sandbox = {
      console,
      Math,
      Object,
      Array,
      String,
      Number,
      Boolean,
      Promise,
      encodeURIComponent,
      document: dom.doc,
      window: win,
      globalThis: null
    };
    sandbox.globalThis = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(pvSrc, sandbox, { filename: "packview.js" });

    const h = (tag, attrs, ...kids) => {
      const e = dom.doc.createElement(tag);
      for (const [k, v] of Object.entries(attrs || {})) {
        if (k === "text") e.textContent = v;
        else e.setAttribute(k, v);
      }
      for (const c of kids) if (c !== null && c !== undefined) e.append(c);
      return e;
    };
    const pv = sandbox.PackView.attach({
      $: id => dom.byId(id),
      h,
      NG: { show() {}, select() {} },
      getJson: async () => ({
        kind: { kind: "Enemy_Keese", title: "Keese", in_build: false, members: [] },
        mod: ""
      }),
      S: () => ({ g: "kind:Enemy_Keese", h: "", d: "", n: "" }),
      save() {},
      framed: () => framedVal,
      post() {},
      hint() {},
      note() {},
      side() {},
      hasKind: () => false,
      pickKind() {},
      openGraph() {}
    });
    await pv.open("Enemy_Keese", () => true);
    const box = dom.doc.createElement("div");
    pv.card(box);
    return { box };
  };

  const openDataCalls = [];
  const winSelf1 = { DevTools: { openData: (sub, id) => openDataCalls.push({ sub, id }) } };
  const res1 = await runPackCard({ parentObj: winSelf1, topObj: winSelf1 });
  const btn = res1.box.querySelector("button");
  assert.ok(btn);
  btn.click();
  assert.deepEqual(openDataCalls, [{ sub: "kinds", id: "Enemy_Keese" }]);

  const posted = [];
  const topLoc = { hash: "" };
  const parentFallback = { postMessage: (msg, origin) => posted.push({ msg, origin }) };
  const topFallback = { location: topLoc };
  const res2 = await runPackCard({ parentObj: parentFallback, topObj: topFallback, framedVal: true });
  const link = res2.box.querySelector("a");
  assert.ok(link);
  assert.equal(link.getAttribute("href"), "../#tab=data&sub=kinds&q=Enemy_Keese");
  link.click();
  assert.equal(posted.length, 1);
  assert.equal(posted[0].origin, "*");
  assert.equal(posted[0].msg.tab, "data");
  assert.equal(posted[0].msg.sub, "kinds");
  assert.equal(posted[0].msg.q, "Enemy_Keese");
  assert.equal(posted[0].msg.hash, "#tab=data&sub=kinds&q=Enemy_Keese");
  assert.equal(topLoc.hash, "#tab=data&sub=kinds&q=Enemy_Keese");
});
