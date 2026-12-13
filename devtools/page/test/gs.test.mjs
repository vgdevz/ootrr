import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const gsPath = path.join(pageDir, "gs.js");
const silverPath = path.join(pageDir, "silver.js");
const panelPath = path.join(pageDir, "panel.js");
const logicWinPath = path.join(pageDir, "logic-win.js");

function makeDom() {
  const byId = new Map();
  const makeClassList = owner => ({
    toggle(cls, force) {
      const set = new Set(String(owner.className || "").split(/\s+/).filter(Boolean));
      const next = force === undefined ? !set.has(cls) : !!force;
      if (next) set.add(cls); else set.delete(cls);
      owner.className = Array.from(set).join(" ");
    },
    contains(cls) {
      return String(owner.className || "").split(/\s+/).filter(Boolean).includes(cls);
    }
  });
  const mkEl = (tag, props, ...kids) => {
    const listeners = {};
    const node = {
      tagName: tag.toUpperCase(),
      children: [],
      dataset: {},
      style: {},
      className: "",
      textContent: "",
      value: "",
      scrollTop: 0,
      listeners,
      addEventListener(type, fn) {
        (listeners[type] = listeners[type] || []).push(fn);
      },
      removeEventListener(type, fn) {
        if (!listeners[type]) return;
        listeners[type] = listeners[type].filter(f => f !== fn);
      },
      dispatch(type, ev) {
        for (const fn of listeners[type] || []) fn(ev || { target: node, currentTarget: node, preventDefault() {}, stopPropagation() {} });
      },
      click() {
        node.dispatch("click");
      },
      append(...args) {
        for (const a of args) {
          if (a !== null && a !== undefined) {
            if (typeof a === "object") a.parent = node;
            node.children.push(a);
          }
        }
      },
      replaceChildren(...args) {
        node.children = [];
        node.append(...args);
      },
      replaceWith(other) {
        if (!node.parent) return;
        const idx = node.parent.children.indexOf(node);
        if (idx >= 0) node.parent.children.splice(idx, 1, other);
        if (other && typeof other === "object") other.parent = node.parent;
      },
      contains(other) {
        if (other === node) return true;
        return node.children.some(c => c && typeof c === "object" && typeof c.contains === "function" && c.contains(other));
      },
      querySelector(sel) {
        return node.querySelectorAll(sel)[0] || null;
      },
      querySelectorAll(sel) {
        const out = [];
        const walk = cur => {
          for (const ch of cur.children || []) {
            if (!ch || typeof ch !== "object") continue;
            if (matchesSel(ch, sel)) out.push(ch);
            walk(ch);
          }
        };
        walk(node);
        return out;
      },
      scrollIntoView() {},
      blur() {},
      focus() {},
      setSelectionRange() {},
      ...(props || {})
    };
    node.classList = makeClassList(node);
    if (props && props.id) byId.set(props.id, node);
    node.append(...kids);
    return node;
  };
  const matchesSel = (node, sel) => {
    if (sel.startsWith(".")) {
      const cls = sel.slice(1).split("[")[0];
      const hasCls = String(node.className || "").split(/\s+/).includes(cls);
      if (!hasCls) return false;
      if (sel.includes("[data-id]")) return node.dataset && node.dataset.id !== undefined;
      return true;
    }
    if (sel === "[data-gsf]") return node.dataset && node.dataset.gsf !== undefined;
    return node.tagName === sel.toUpperCase();
  };
  const ensureId = id => {
    if (!byId.has(id)) {
      const tag = id.endsWith("-btn") ? "button" : "div";
      mkEl(tag, { id });
    }
    return byId.get(id);
  };
  const doc = {
    body: { dataset: { tab: "map" } },
    activeElement: null,
    listeners: {},
    addEventListener(type, fn) { (doc.listeners[type] = doc.listeners[type] || []).push(fn); },
    createElement(tag) { return mkEl(tag); },
    getElementById(id) { return byId.get(id) || null; }
  };
  return { byId, mkEl, ensureId, doc };
}

function loadScripts(files, extra) {
  const dom = makeDom();
  const winListeners = {};
  const win = {
    addEventListener(type, fn) { (winListeners[type] = winListeners[type] || []).push(fn); }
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
    Date,
    Error,
    Promise,
    URLSearchParams,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    document: dom.doc,
    window: win,
    $: id => dom.byId.get(id) || null,
    el: dom.mkEl,
    touch: () => {},
    toast: () => {},
    eye: () => [0, 0, 10],
    two: p => p.map(v => v.toFixed(1)).join(", "),
    copy: () => {},
    changed: () => {},
    modeShow: () => {},
    S: { map: null, t: [0, 0, 0], d: 50, mode: "orbit", look: {} },
    get: async url => {
      const r = await sandbox.fetch(url);
      if (!r.ok) throw new Error(String(r.status));
      return r.json();
    },
    post: async (url, body) => {
      const r = await sandbox.fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
      if (!r.ok) throw new Error(String(r.status));
      return r.json();
    },
    ...(extra || {})
  };
  if (extra && extra.preSetup) extra.preSetup(dom, sandbox);
  vm.createContext(sandbox);
  for (const filePath of files) {
    const code = fs.readFileSync(filePath, "utf8");
    vm.runInContext(code, sandbox, { filename: path.basename(filePath) });
  }
  for (const name of ["GS", "SV", "LW", "gsSpot", "gsSig", "gsCheckOf"]) {
    const val = vm.runInContext(`typeof ${name} !== "undefined" ? ${name} : undefined`, sandbox);
    if (val !== undefined) sandbox[name] = val;
  }
  return { ctx: sandbox, dom, win };
}

function baseState() {
  return {
    game: true,
    version: "v1",
    migrated: false,
    notes: [],
    paths: { positions_path: "data/gs_positions.json", classes_path: "data/gs_classes.json" },
    areas: [
      { area: "KF", quota: 3, vanilla_count: 3, regions: ["Kokiri Forest"] },
      { area: "Deku Tree", quota: 4, vanilla_count: 4, regions: ["Deku Tree Lobby", "Deku Tree Basement Back Room"] }
    ],
    classes: [
      { hash: "100", name: "KF GS Know It All House", area: "KF", region: "Kokiri Forest" }
    ],
    positions: { format: 2, note: "test", pool: [], excluded_vanilla: [] }
  };
}

function baseMapData(over) {
  return {
    map: "KokiriForest_Child",
    area: "KF",
    default_file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs",
    files: ["Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs"],
    regions: ["Kokiri Forest"],
    room_regions: { null: ["Kokiri Forest", "KF Midos House"] },
    all_regions: ["Kokiri Forest", "KF Midos House", "Deku Tree Lobby", "Deku Tree Slingshot Room"],
    region_points: [
      { region: "Kokiri Forest", pos: [0, 0, 0], room: null },
      { region: "KF Midos House", pos: [30, 0, 0], room: null }
    ],
    skulltulas: [{ hash: "100", name: "KF GS Know It All House", area: "KF", region: "Kokiri Forest", pos: [0, 0, 0] }],
    containers: [],
    ...(over || {})
  };
}

test("gsClose closes GS cleanly and GS, Silver, and Enemy buttons switch mutually without ReferenceError", () => {
  let touches = 0;
  const { ctx, dom } = loadScripts([gsPath, silverPath], {
    touch: () => { touches++; },
    S: { map: { name: "KokiriForest_Child" }, t: [0, 0, 0], d: 50, mode: "orbit", look: {} },
    EM: { open: false, hover: null },
    fetch: async url => {
      if (url.startsWith("/api/gs/state")) return { ok: true, status: 200, json: async () => baseState() };
      if (url.startsWith("/api/gs/map")) return { ok: true, status: 200, json: async () => baseMapData() };
      if (url.startsWith("/api/silver-rooms")) return { ok: true, status: 200, json: async () => ({ version: "v1", silver_rooms: {}, revs: {}, next_id: 1 }) };
      if (url.startsWith("/api/silver/targets")) return { ok: true, status: 200, json: async () => ({ map: "KokiriForest_Child", gates: {}, chests: [], game_open: false }) };
      return { ok: true, status: 200, json: async () => ({ ok: true }) };
    },
    preSetup: d => {
      for (const id of ["gs-btn", "gs-panel", "gs-badge", "sv-btn", "sv-panel", "sv-badge", "em-btn", "em-panel"]) d.ensureId(id);
    }
  });
  const emBtn = dom.byId.get("em-btn");
  emBtn.addEventListener("click", () => {
    if (!ctx.EM.open) ctx.gsClose();
    ctx.EM.open = !ctx.EM.open;
  });

  ctx.GS.open = true;
  ctx.GS.mode = "wall";
  ctx.GS.repick = true;
  ctx.gsClose();
  assert.equal(ctx.GS.open, false);
  assert.equal(ctx.GS.mode, "off");
  assert.equal(ctx.GS.repick, false);
  assert.equal(dom.byId.get("gs-panel").className, "");
  assert.equal(dom.byId.get("gs-btn").classList.contains("on"), false);

  const tBefore = touches;
  ctx.gsClose();
  assert.equal(touches, tBefore);

  dom.byId.get("gs-btn").click();
  assert.equal(ctx.GS.open, true);

  dom.byId.get("sv-btn").click();
  assert.equal(ctx.GS.open, false);
  assert.equal(ctx.SV.open, true);

  dom.byId.get("gs-btn").click();
  assert.equal(ctx.SV.open, false);
  assert.equal(ctx.GS.open, true);

  dom.byId.get("em-btn").click();
  assert.equal(ctx.GS.open, false);
  assert.equal(ctx.EM.open, true);

  dom.byId.get("gs-btn").click();
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.GS.open, true);
});

test("GSStudio.reload resets state, reloads when open, and refreshes badge when closed", async () => {
  let stateCalls = 0;
  let stateVersion = "v1";
  let poolItems = [];
  const { ctx, dom } = loadScripts([gsPath], {
    S: { map: { name: "KokiriForest_Child" }, t: [0, 0, 0], d: 50, mode: "orbit", look: {} },
    fetch: async url => {
      if (url.startsWith("/api/gs/state")) {
        stateCalls++;
        const st = baseState();
        st.version = stateVersion;
        st.positions.pool = poolItems;
        return { ok: true, status: 200, json: async () => st };
      }
      if (url.startsWith("/api/gs/map")) return { ok: true, status: 200, json: async () => baseMapData() };
      return { ok: true, status: 200, json: async () => ({ ok: true }) };
    },
    preSetup: d => {
      for (const id of ["gs-btn", "gs-panel", "gs-badge"]) d.ensureId(id);
    }
  });

  ctx.GS.open = false;
  ctx.GS.st = baseState();
  ctx.GS.work = { format: 2, note: "n", pool: [{ id: "kf-1", area: "KF", file: "f", region: "Kokiri Forest", to: [0, 0, 0] }], excluded_vanilla: [] };
  ctx.GS.base = "{}";
  ctx.GS.autoRegions.add("kf-1");
  ctx.gsBadge();
  assert.equal(dom.byId.get("gs-badge").textContent, "+1*");

  await ctx.window.GSStudio.reload();
  assert.equal(stateCalls, 0);
  assert.equal(ctx.GS.st, null);
  assert.equal(ctx.GS.work, null);
  assert.equal(ctx.GS.autoRegions.size, 0);
  assert.equal(dom.byId.get("gs-badge").textContent, "");

  ctx.GS.open = true;
  stateVersion = "v2";
  poolItems = [{ id: "kf-9", area: "KF", label: "Reloaded", file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs", region: "Kokiri Forest", to: [1, 2, 3] }];
  await ctx.window.GSStudio.reload();
  assert.equal(stateCalls, 1);
  assert.equal(ctx.GS.version, "v2");
  assert.equal(ctx.GS.work.pool.length, 1);
  assert.equal(ctx.GS.work.pool[0].id, "kf-9");
  assert.equal(dom.byId.get("gs-badge").textContent, "+1");
});

test("gsNearRegion prefers closest 3D region_points and falls back to skulltulas then area", () => {
  const { ctx } = loadScripts([gsPath]);
  ctx.GS.st = baseState();
  ctx.GS.mapData = baseMapData({
    region_points: [
      { region: "Kokiri Forest", pos: [10, 0, 0], room: null },
      { region: "KF Midos House", pos: [10, 12, 0], room: null }
    ]
  });
  assert.equal(ctx.gsNearRegion("KF", [10, 11, 0]), "KF Midos House");

  ctx.GS.mapData.region_points = [];
  ctx.GS.mapData.skulltulas = [
    { area: "KF", region: "KF Skulltula Spot", pos: [50, 0, 0] }
  ];
  assert.equal(ctx.gsNearRegion("KF", [48, 0, 0]), "KF Skulltula Spot");

  ctx.GS.mapData.skulltulas = [];
  assert.equal(ctx.gsNearRegion("KF", [0, 0, 0]), "Kokiri Forest");
});

test("gsPlace and gsCheck auto-fill 1-to-1 and 1-to-many, omit empty ask.region, and preserve manual/disk regions", async () => {
  const checkBodies = [];
  let nextReply = {
    ok: true,
    warnings: [],
    errors: [],
    room: 2,
    inferred_region: "Deku Tree Slingshot Room",
    room_regions: ["Deku Tree Slingshot Room"],
    inference_kind: "unique_room",
    all_regions: ["Deku Tree Lobby", "Deku Tree Slingshot Room", "Deku Tree Compass Room"]
  };
  const lwTargets = [];
  const { ctx, dom } = loadScripts([gsPath], {
    S: { map: { name: "InsideTheDekuTree" }, t: [0, 0, 0], d: 50, mode: "orbit", look: {} },
    lwSelect: t => { lwTargets.push(t); },
    fetch: async (url, opts) => {
      if (url === "/api/gs/check-spot") {
        checkBodies.push(JSON.parse(opts.body));
        return { ok: true, status: 200, json: async () => nextReply };
      }
      return { ok: true, status: 200, json: async () => ({ ok: true }) };
    },
    preSetup: d => {
      for (const id of ["gs-btn", "gs-panel", "gs-badge"]) d.ensureId(id);
    }
  });

  ctx.GS.open = true;
  ctx.GS.st = baseState();
  ctx.GS.work = {
    format: 2,
    note: "test",
    pool: [
      { id: "deku-saved", area: "Deku Tree", label: "Saved", file: "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs", region: "Deku Tree Basement Back Room", to: [5, 0, 0] },
      { id: "deku-empty", area: "Deku Tree", label: "Empty", file: "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs", region: "", to: [6, 0, 0] }
    ],
    excluded_vanilla: []
  };
  ctx.GS.mapData = baseMapData({
    map: "InsideTheDekuTree",
    area: "Deku Tree",
    default_file: "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs",
    files: ["Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs"],
    regions: ["Deku Tree Lobby", "Deku Tree Basement Back Room"],
    room_regions: { "0": ["Deku Tree Lobby", "Deku Tree Compass Room"], "2": ["Deku Tree Slingshot Room"] },
    all_regions: ["Deku Tree Lobby", "Deku Tree Slingshot Room", "Deku Tree Compass Room", "Deku Tree Basement Back Room"],
    region_points: [{ region: "Deku Tree Lobby", pos: [0, 0, 0], room: 0 }],
    skulltulas: []
  });

  await ctx.gsCheck("deku-empty");
  assert.equal("region" in checkBodies[0].spot, false);
  assert.equal("room" in checkBodies[0].spot, false);
  assert.equal(ctx.gsSpot("deku-empty").region, "Deku Tree Slingshot Room");

  await ctx.gsCheck("deku-saved");
  assert.equal(ctx.gsSpot("deku-saved").region, "Deku Tree Basement Back Room");

  ctx.GS.mode = "ground";
  ctx.gsPlace({ at: [1, 2, 3], normal: [0, 1, 0] });
  const placed = ctx.gsSpot(ctx.GS.sel);
  assert.equal(placed.region, "Deku Tree Lobby");
  assert.equal(ctx.GS.autoRegions.has(placed.id), true);

  await new Promise(r => setTimeout(r, 0));
  assert.equal(placed.region, "Deku Tree Slingshot Room");
  assert.equal(ctx.GS.autoRegions.has(placed.id), false);
  assert.equal(ctx.gsCheckOf(placed).sig, ctx.gsSig(placed));
  assert.deepEqual(Array.from(lwTargets[lwTargets.length - 1].room_regions), ["Deku Tree Slingshot Room"]);

  nextReply = {
    ok: true,
    warnings: [],
    errors: [],
    room: 0,
    inferred_region: "Deku Tree Compass Room",
    room_regions: ["Deku Tree Lobby", "Deku Tree Compass Room"],
    inference_kind: "nearest_check",
    all_regions: ["Deku Tree Lobby", "Deku Tree Slingshot Room", "Deku Tree Compass Room", "Deku Tree Basement Back Room"]
  };
  ctx.gsPlace({ at: [10, 0, 0], normal: [0, 1, 0] });
  const multi = ctx.gsSpot(ctx.GS.sel);
  await new Promise(r => setTimeout(r, 0));
  assert.equal(multi.region, "Deku Tree Compass Room");
  assert.equal(ctx.GS.autoRegions.has(multi.id), false);

  const panel = dom.byId.get("gs-panel");
  const regSel = panel.querySelectorAll("select").find(s => s.dataset.gsf === `${multi.id}:region`);
  assert.ok(regSel);
  regSel.value = "Deku Tree Lobby";
  regSel.dispatch("change");
  assert.equal(multi.region, "Deku Tree Lobby");
  assert.equal(ctx.GS.autoRegions.has(multi.id), false);

  await ctx.gsCheck(multi.id);
  assert.equal(multi.region, "Deku Tree Lobby");

  nextReply = {
    ok: true,
    warnings: [],
    errors: [],
    room: 0,
    inferred_region: "Deku Tree Compass Room",
    room_regions: ["Deku Tree Lobby", "Deku Tree Compass Room"],
    inference_kind: "nearest_check",
    all_regions: ["Deku Tree Lobby", "Deku Tree Slingshot Room", "Deku Tree Compass Room", "Deku Tree Basement Back Room"]
  };
  ctx.GS.sel = placed.id;
  ctx.GS.repick = true;
  ctx.GS.mode = "ground";
  ctx.gsPlace({ at: [15, 0, 0], normal: [0, 1, 0] });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(placed.region, "Deku Tree Compass Room");

  nextReply = {
    ok: true,
    warnings: [],
    errors: [],
    room: 2,
    inferred_region: "Deku Tree Slingshot Room",
    room_regions: ["Deku Tree Slingshot Room"],
    inference_kind: "unique_room",
    all_regions: ["Deku Tree Lobby", "Deku Tree Slingshot Room", "Deku Tree Compass Room", "Deku Tree Basement Back Room"]
  };
  ctx.GS.sel = multi.id;
  ctx.GS.repick = true;
  ctx.GS.mode = "ground";
  ctx.gsPlace({ at: [25, 0, 0], normal: [0, 1, 0] });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(multi.region, "Deku Tree Lobby");
});

test("gsSpotCard renders optgroups, preserves custom region, skips warn for valid World region, and shows hints", () => {
  const { ctx } = loadScripts([gsPath], {
    S: { map: { name: "KokiriForest_Child" }, t: [0, 0, 0], d: 50, mode: "orbit", look: {} }
  });
  ctx.GS.open = true;
  ctx.GS.st = baseState();
  ctx.GS.mapData = baseMapData();

  const validNonGs = {
    id: "kf-mido",
    area: "KF",
    label: "Mido Spot",
    file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs",
    region: "KF Midos House",
    to: [30, 0, 0]
  };
  ctx.GS.work = { format: 2, note: "n", pool: [validNonGs], excluded_vanilla: [] };
  ctx.GS.sel = validNonGs.id;
  ctx.GS.checks[validNonGs.id] = {
    sig: ctx.gsSig(validNonGs),
    res: {
      ok: true,
      warnings: [],
      errors: [],
      room: null,
      room_regions: ["Kokiri Forest", "KF Midos House"],
      all_regions: ["Kokiri Forest", "KF Midos House", "Deku Tree Lobby"]
    }
  };
  const card = ctx.gsSpotCard(validNonGs);
  assert.equal(card.querySelectorAll(".warn").length, 0);
  const regSel = card.querySelectorAll("select").find(s => s.dataset.gsf === "kf-mido:region");
  const groups = regSel.querySelectorAll("optgroup");
  assert.deepEqual(groups.map(g => g.label), ["This room", "Area (KF)", "All World regions"]);
  assert.equal(regSel.value, "KF Midos House");
  assert.ok(card.querySelectorAll(".soft").some(x => x.textContent === "2 regions in room — override if needed"));

  const customSpot = {
    id: "kf-custom",
    area: "KF",
    label: "Custom",
    file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs",
    region: "Made Up Region",
    to: [0, 0, 0]
  };
  ctx.GS.work.pool.push(customSpot);
  ctx.GS.sel = customSpot.id;
  const customCard = ctx.gsSpotCard(customSpot);
  assert.equal(customCard.querySelectorAll(".warn").length, 1);
  const customSel = customCard.querySelectorAll("select").find(s => s.dataset.gsf === "kf-custom:region");
  assert.equal(customSel.value, "Made Up Region");
  assert.equal(customSel.children[0].value, "Made Up Region");

  const emptySpot = {
    id: "kf-none",
    area: "KF",
    label: "No Region",
    file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs",
    region: "",
    to: [0, 0, 0]
  };
  ctx.GS.work.pool.push(emptySpot);
  ctx.GS.sel = emptySpot.id;
  const emptyCard = ctx.gsSpotCard(emptySpot);
  assert.ok(emptyCard.querySelectorAll(".warn").some(x => x.textContent === "Pick a World region before saving"));
});

test("gsSave rejects missing or whitespace region before POST and clears autoRegions on success", async () => {
  const posts = [];
  const toasts = [];
  const { ctx } = loadScripts([gsPath], {
    toast: msg => { toasts.push(msg); },
    S: { map: { name: "KokiriForest_Child" }, t: [0, 0, 0], d: 50, mode: "orbit", look: {} },
    fetch: async (url, opts) => {
      posts.push({ url, body: JSON.parse(opts.body) });
      const b = JSON.parse(opts.body);
      return { ok: true, status: 200, json: async () => ({ ok: true, saved_path: "data/gs_positions.json", version: "v2", warnings: [], positions: { format: 2, note: b.note, pool: b.pool, excluded_vanilla: b.excluded_vanilla } }) };
    },
    preSetup: d => {
      for (const id of ["gs-btn", "gs-panel", "gs-badge"]) d.ensureId(id);
    }
  });
  ctx.GS.open = true;
  ctx.GS.st = baseState();
  ctx.GS.mapData = baseMapData();
  ctx.GS.version = "v1";
  ctx.GS.work = {
    format: 2,
    note: "n",
    pool: [
      { id: "kf-ok", area: "KF", label: "OK", file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs", region: "Kokiri Forest", to: [0, 0, 0] },
      { id: "kf-blank", area: "KF", label: "Blank Spot", file: "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs", region: "   ", to: [1, 0, 0] }
    ],
    excluded_vanilla: []
  };
  ctx.GS.autoRegions.add("kf-ok");
  ctx.GS.sel = "kf-ok";

  await ctx.gsSave();
  assert.equal(posts.length, 0);
  assert.equal(ctx.GS.sel, "kf-blank");
  assert.equal(ctx.GS.said.bad, true);
  assert.match(ctx.GS.said.text, /Blank Spot/);
  assert.match(toasts[0], /Blank Spot/);

  ctx.GS.work.pool[1].region = "KF Midos House";
  await ctx.gsSave();
  assert.equal(posts.length, 1);
  assert.equal(ctx.GS.autoRegions.size, 0);
});

test("panel.js applyAll and applyExtraOnly invoke window.GSStudio.reload()", async () => {
  let gsReloads = 0;
  let dataReloads = 0;
  let logicReloads = 0;
  let begins = 0;
  const storage = new Map();
  const { ctx, dom } = loadScripts([panelPath], {
    HOSTED: false,
    localStorage: {
      getItem: k => storage.get(k) || "",
      setItem: (k, v) => storage.set(k, v)
    },
    openGame: async () => ({ ok: true }),
    saveExtraPaths: async () => ({ ok: true }),
    validatePath: async () => ({ ok: true, detail: "Valid" }),
    begin: async () => { begins++; },
    preSetup: (d, sb) => {
      for (const id of ["game", "versions", "checkq", "mismatch"]) d.ensureId(id);
      sb.window.DataStudio = { reload: () => { dataReloads++; } };
      sb.window.LogicEditor = { reload: () => { logicReloads++; } };
      sb.window.GSStudio = { reload: () => { gsReloads++; } };
    }
  });

  ctx.showGame({ game_path: "romfs", data_dir: "data" });
  const buttons = dom.byId.get("game").querySelectorAll("button");
  const applyAllBtn = buttons.find(b => b.textContent === "Open / Apply All");
  const applyExtraBtn = buttons.find(b => b.textContent === "Apply Data Folder Only");
  assert.ok(applyAllBtn);
  assert.ok(applyExtraBtn);

  applyAllBtn.click();
  await new Promise(r => setTimeout(r, 10));
  assert.equal(gsReloads, 1);
  assert.equal(dataReloads, 1);
  assert.equal(logicReloads, 1);
  assert.equal(begins, 1);

  applyExtraBtn.click();
  await new Promise(r => setTimeout(r, 10));
  assert.equal(gsReloads, 2);
  assert.equal(dataReloads, 2);
  assert.equal(logicReloads, 2);
});

test("logic-win.js lwRegionSelect prepends Room candidates optgroup from LW.t or LW.want before World optgroups", async () => {
  const { ctx } = loadScripts([logicWinPath], {
    fetch: async url => {
      if (url.startsWith("/api/logic-win/target")) {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            kind: "gs_pool",
            id: "deku-1",
            region: "Deku Tree Compass Room",
            world_file: "World/Dungeons/Deku Tree.json",
            rule: "True",
            found: false,
            regions: [
              { region: "Deku Tree Lobby", file: "Dungeons/Deku Tree.json" },
              { region: "Deku Tree Compass Room", file: "Dungeons/Deku Tree.json" },
              { region: "Kokiri Forest", file: "Overworld/Kokiri Forest.json" }
            ]
          })
        };
      }
      return { ok: true, status: 200, json: async () => ({}) };
    },
    preSetup: d => {
      for (const id of ["lw-btn", "logic-win"]) d.ensureId(id);
    }
  });

  ctx.LW.t = {
    region: "Deku Tree Compass Room",
    room_regions: ["Deku Tree Lobby", "Deku Tree Compass Room"],
    regions: [
      { region: "Deku Tree Lobby", file: "Dungeons/Deku Tree.json" },
      { region: "Deku Tree Compass Room", file: "Dungeons/Deku Tree.json" },
      { region: "Kokiri Forest", file: "Overworld/Kokiri Forest.json" }
    ]
  };
  ctx.LW.region = "Deku Tree Compass Room";
  const sel1 = ctx.lwRegionSelect();
  const groups1 = sel1.querySelectorAll("optgroup");
  assert.deepEqual(groups1.map(g => g.label), ["Room candidates", "Dungeons/Deku Tree", "Overworld/Kokiri Forest"]);
  assert.deepEqual(groups1[0].children.map(o => o.value), ["Deku Tree Lobby", "Deku Tree Compass Room"]);

  ctx.LW.t = {
    region: "Kokiri Forest",
    regions: [
      { region: "Kokiri Forest", file: "Overworld/Kokiri Forest.json" }
    ]
  };
  ctx.LW.want = { kind: "gs_pool", id: "kf-1", room_regions: ["Kokiri Forest", "KF Midos House"] };
  ctx.LW.region = "Kokiri Forest";
  const sel2 = ctx.lwRegionSelect();
  const groups2 = sel2.querySelectorAll("optgroup");
  assert.deepEqual(groups2.map(g => g.label), ["Room candidates", "Overworld/Kokiri Forest"]);
  assert.deepEqual(groups2[0].children.map(o => o.value), ["Kokiri Forest", "KF Midos House"]);

  ctx.LW.t = null;
  ctx.LW.want = null;
  ctx.lwOpenFor({ kind: "gs_pool", id: "deku-1", label: "Deku Spot", region: "Deku Tree Compass Room", room_regions: ["Deku Tree Lobby", "Deku Tree Compass Room"] });
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(Array.from(ctx.LW.t.room_regions), ["Deku Tree Lobby", "Deku Tree Compass Room"]);
});

test("gsHeader toggles #gs-help via pure DOM with Sources block and Rules wording", () => {
  const gsSrc = fs.readFileSync(gsPath, "utf8");
  assert.doesNotMatch(gsSrc, /\b(innerHTML|outerHTML|insertAdjacentHTML|eval)\b/);
  assert.doesNotMatch(gsSrc, /document\s*\.\s*write\b/);

  const textOf = node => {
    if (typeof node === "string") return node;
    if (!node || typeof node !== "object") return "";
    return (node.textContent || "") + (node.children || []).map(textOf).join("");
  };

  const { ctx, dom } = loadScripts([gsPath], {
    S: { map: { name: "KokiriForest_Child" }, t: [0, 0, 0], d: 50, mode: "orbit", look: {} },
    preSetup: d => {
      for (const id of ["gs-btn", "gs-panel", "gs-badge"]) d.ensureId(id);
    }
  });
  const panel = dom.byId.get("gs-panel");
  ctx.GS.open = true;
  ctx.GS.st = baseState();
  ctx.GS.work = { format: 2, note: "n", pool: [], excluded_vanilla: [] };
  ctx.GS.mapData = baseMapData();
  ctx.gsShow();

  let helpBtn = dom.byId.get("gs-help-btn");
  assert.ok(helpBtn);
  assert.equal(helpBtn.textContent, "?");
  assert.equal(helpBtn.className, "gs-help-btn");
  assert.equal(
    helpBtn.title,
    "Reads from: RomFS, gs_classes.json, gs_positions.json, logic/World/*.json; Writes to: gs_positions.json"
  );
  assert.equal(panel.querySelectorAll("div").some(n => n.id === "gs-help"), false);

  helpBtn.click();
  assert.equal(ctx.GS.helpOpen, true);
  helpBtn = dom.byId.get("gs-help-btn");
  assert.equal(helpBtn.textContent, "? Hide");
  assert.equal(helpBtn.classList.contains("on"), true);

  const helpBox = panel.querySelectorAll("div").find(n => n.id === "gs-help");
  assert.ok(helpBox);
  assert.equal(helpBox.className, "gs-help");
  assert.equal("innerHTML" in helpBox, false);

  const headings = helpBox.querySelectorAll("h4").map(h => h.textContent);
  assert.deepEqual(headings, [
    "Sources",
    "How the pool works",
    "This panel is the open map",
    "Drop spots fast",
    "Logic lives in the Rules window",
    "Remove and test",
    "Map markers",
    "Shortcuts"
  ]);
  const firstList = helpBox.children[1];
  assert.equal(firstList.tagName, "UL");
  assert.deepEqual(firstList.children.map(textOf), [
    "Reads from: RomFS, gs_classes.json, gs_positions.json, logic/World/*.json",
    "Writes to: gs_positions.json"
  ]);
  const fullText = textOf(helpBox);
  assert.match(fullText, /Rules button in the ribbon/);
  assert.doesNotMatch(fullText, /Logic button in the ribbon/);

  helpBtn.click();
  assert.equal(ctx.GS.helpOpen, false);
  helpBtn = dom.byId.get("gs-help-btn");
  assert.equal(helpBtn.textContent, "?");
  assert.equal(helpBtn.classList.contains("on"), false);
  assert.equal(panel.querySelectorAll("div").some(n => n.id === "gs-help"), false);
});
