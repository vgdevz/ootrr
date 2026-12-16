import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const read = name => fs.readFileSync(path.join(pageDir, name), "utf8");
const plain = v => JSON.parse(JSON.stringify(v));

function makeDom() {
  const ids = new Map();
  const docListeners = {};
  const mkEl = (tag, id) => {
    const listeners = {};
    const node = {
      tagName: String(tag).toUpperCase(),
      children: [],
      parentNode: null,
      style: {},
      dataset: {},
      attributes: {},
      className: "",
      textContent: "",
      value: "",
      title: "",
      hidden: false,
      disabled: false,
      checked: false,
      setAttribute(k, v) {
        node.attributes[k] = String(v);
        if (k === "id") { node.id = String(v); ids.set(node.id, node); }
      },
      addEventListener(type, fn) {
        (listeners[type] = listeners[type] || []).push(fn);
      },
      dispatch(type, ev) {
        const e = Object.assign({ target: node, stopPropagation() {}, preventDefault() {} }, ev || {});
        return (listeners[type] || []).map(fn => fn(e));
      },
      click() {
        return Promise.all(node.dispatch("click"));
      },
      append(...kids) {
        for (const k of kids) {
          if (k === null || k === undefined) continue;
          if (typeof k === "object") k.parentNode = node;
          node.children.push(k);
        }
      },
      replaceChildren(...kids) {
        node.children = [];
        node.append(...kids);
      }
    };
    node.classList = {
      toggle(cls, on) {
        const set = new Set(node.className.split(/\s+/).filter(Boolean));
        if (on) set.add(cls); else set.delete(cls);
        node.className = [...set].join(" ");
      },
      contains(cls) { return node.className.split(/\s+/).includes(cls); }
    };
    if (id) { node.id = id; ids.set(id, node); }
    return node;
  };
  const doc = {
    createElement: tag => mkEl(tag),
    createTextNode: text => ({ nodeType: 3, textContent: String(text), children: [] }),
    getElementById: id => ids.get(id) || null,
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    dispatch(type, ev) { for (const fn of docListeners[type] || []) fn(ev || {}); }
  };
  return { doc, mkEl, byId: id => doc.getElementById(id) };
}

function textOf(node) {
  if (!node || typeof node !== "object") return "";
  return String(node.textContent || "") + (node.children || []).map(textOf).join("");
}

function walk(node, out) {
  for (const c of (node && node.children) || []) {
    out.push(c);
    walk(c, out);
  }
  return out;
}

function tier(actor, scale, tuned) {
  return { actor, scale, hp_mult: scale, damage_mult: 1, speed_mult: 1, turn_speed_mult: 1, attack_interval_mult: 1, sight_mult: 1, overrides: { color_frame: null, hp: null, damage: null, pins: {} }, hand_tuned: !!tuned };
}

function sizesDoc() {
  return {
    found: true,
    path: "data/enemy_sizes.json",
    weights: { XS: 10, S: 20, M: 40, L: 20, XL: 10 },
    kinds: [
      { kind: "Enemy_Stalfos", name: "Stalfos", body_size: 1.8, hand_tuned: false, tiers: { XS: tier("Enemy_C_XS_Stalfos", 0.4), S: tier("Enemy_C_S_Stalfos", 0.632), L: tier("Enemy_C_L_Stalfos", 1.581), XL: tier("Enemy_C_XL_Stalfos", 2.5) } },
      { kind: "Enemy_Dodongo", name: "Dodongo", body_size: 3.2, hand_tuned: false, tiers: { XS: tier("Enemy_C_XS_Dodongo", 0.4), S: tier("Enemy_C_S_Dodongo", 0.632), L: tier("Enemy_C_L_Dodongo", 1.581), XL: tier("Enemy_C_XL_Dodongo", 2.5) } },
      { kind: "Enemy_Keese", name: "Keese", body_size: 0.5, hand_tuned: true, tiers: { L: tier("Enemy_C_L_Keese", 1.7, true), XL: tier("Enemy_C_XL_Keese", 2.5) } },
      { kind: "Enemy_Mystery", name: null, body_size: null, hand_tuned: false, tiers: { L: tier("Enemy_C_L_Mystery", 1.2), XL: tier("Enemy_C_XL_Mystery", 1.5) } }
    ]
  };
}

function makeGame(opts) {
  const o = opts || {};
  const g = {
    sizes: o.sizes === undefined ? sizesDoc() : o.sizes,
    live: o.live || { live: true, pid: 4242, map: "HyruleField", pos: [10, 2, 20], yaw: 0, warp: { ok: true, why: "" } },
    known: new Set(o.known || ["Enemy_Stalfos", "Enemy_Keese", "Enemy_Dodongo", "Enemy_C_XL_Stalfos"]),
    actors: [{ id: "7.1", name: "Enemy_Stalfos", pos: [10, 2, 24] }],
    calls: [],
    saves: [],
    sets: [],
    next: 100,
    jobs: 0,
    inFlight: 0,
    maxInFlight: 0,
    gate: null,
    busyOnce: 0
  };
  const ok = doc => ({ ok: true, status: 200, json: async () => doc });
  const bad = (status, error) => ({ ok: false, status, json: async () => ({ error }) });
  g.fetch = async (url, init) => {
    const body = init && init.body ? JSON.parse(init.body) : undefined;
    g.calls.push({ url, body });
    if (url === "/api/enemies/sizes" && !body) return ok(JSON.parse(JSON.stringify(g.sizes)));
    if (url === "/api/enemies/sizes") {
      if (g.saveGate) await g.saveGate;
      g.saves.push(body);
      const row = g.sizes.kinds.find(k => k.kind === body.kind);
      if (!row) return bad(404, body.kind + " has no entry in enemy_sizes.json");
      for (const [t, v] of Object.entries(body.tiers)) {
        const stem = body.kind.replace(/^Enemy_/, "");
        row.tiers[t] = Object.assign(row.tiers[t] || tier("Enemy_C_" + t + "_" + stem, v.scale), { scale: v.scale, hand_tuned: true });
      }
      row.hand_tuned = true;
      return ok({ ok: true, path: g.sizes.path, kind: JSON.parse(JSON.stringify(row)) });
    }
    if (url === "/api/live?probe=1") return ok(g.live);
    if (url === "/api/game/spawn") {
      if (g.spawnGate) await g.spawnGate;
      g.jobs += 1;
      if (g.known.has(body.kind)) {
        g.next += 1;
        g.actors.push({ id: g.next + ".1", name: body.kind, pos: body.at || [10, 2, 24] });
      }
      return ok({ id: g.jobs, kind: body.kind });
    }
    if (url.startsWith("/api/warp?id=")) return ok({ id: Number(url.split("=")[1]), state: "done", ok: true, meaning: "spawned: the game took the spawn command", line: "" });
    if (url === "/api/recolor/game") {
      if (body.op === "nearby") return ok({ ok: true, actors: g.actors.slice(), total: g.actors.length });
      if (body.op === "freeze") return ok({ ok: true });
      if (body.op === "set") {
        g.inFlight += 1;
        g.maxInFlight = Math.max(g.maxInFlight, g.inFlight);
        try {
          if (g.gate) await g.gate;
          if (g.busyOnce > 0) {
            g.busyOnce -= 1;
            return bad(409, "a recolor command is already running");
          }
          g.sets.push({ key: body.key, param: body.param, value: body.value });
          return ok({ ok: true, updated: 1 });
        } finally {
          g.inFlight -= 1;
        }
      }
    }
    throw new Error("unexpected " + url);
  };
  return g;
}

function loadScale(game, winExtra) {
  const dom = makeDom();
  dom.mkEl("div", "sc-panel");
  const switched = [];
  const win = Object.assign({
    LONGSHOT_MOD: true,
    DevTools: {
      switchTab(tab, opts) { switched.push([tab, opts || null]); },
      currentTab: () => "actor_mod",
      currentSub: () => "scale",
      syncHash() {}
    }
  }, winExtra || {});
  const ctx = { console, URLSearchParams, setTimeout, clearTimeout, document: dom.doc, window: win, fetch: game ? game.fetch : async () => { throw new Error("no fetch"); } };
  vm.createContext(ctx);
  vm.runInContext(read("scale.js"), ctx, { filename: "scale.js" });
  vm.runInContext("SZ.pollMs = 0; SZ.retryMs = 0;", ctx);
  const state = () => vm.runInContext("SZ", ctx);
  const editorBtn = label => walk(dom.byId("sc-editor"), []).find(n => n.tagName === "BUTTON" && n.textContent === label);
  const setInput = (id, value, type) => {
    const n = dom.byId(id);
    n.value = String(value);
    return n.dispatch(type || "input");
  };
  return { ctx, dom, win, switched, state, editorBtn, setInput, studio: win.ScaleStudio };
}

const gameCalls = g => g.calls.filter(c => c.url !== "/api/enemies/sizes" && c.url !== "/api/live?probe=1" && !c.url.startsWith("/api/warp"));

test("scale.js is pure DOM with no innerHTML, eval, or comments, and is wired into the page", () => {
  const src = read("scale.js");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "eval(", "new Function", "//", "/*", "<!--"]) {
    assert.equal(src.includes(bad), false, "scale.js must not contain " + bad);
  }
  const html = read("index.html");
  assert.equal(html.includes("<!--"), false);
  assert.ok(html.indexOf('<script src="recolor.js">') < html.indexOf('<script src="scale.js">'));
  assert.ok(html.indexOf('<script src="scale.js">') < html.indexOf('<script src="shell.js">'));
  assert.ok(html.includes('<div id="sc-panel"></div>'));
  assert.ok(html.includes('<button id="tab-actor-mod">Actor Modifier</button>'));
  const bar = html.slice(html.indexOf('id="actor-mod-bar"'), html.indexOf('id="sc-panel"'));
  for (const id of ["rc-dot", "rc-conn", "rc-pid-select", "rc-control-btn"]) assert.ok(bar.includes('id="' + id + '"'), id + " is shared in the Actor Modifier bar");
  assert.equal(read("panel.js").split("window.ScaleStudio.reload()").length - 1, 2);
  assert.equal(read("start.js").includes("tab-actor-mod"), false);
  assert.ok(read("shell.js").includes("window.ScaleStudio.open()"));
  assert.ok(fs.readFileSync(path.resolve(pageDir, "..", "src", "page.rs"), "utf8").includes('include_str!("../page/scale.js")'));
});

test("szSortKinds orders by vanilla body_size both ways, by name, and by hand-tuned; szFilterKinds searches and filters", () => {
  const { ctx } = loadScale(null);
  const kinds = sizesDoc().kinds;
  const order = sort => plain(ctx.szSortKinds(kinds, sort)).map(k => k.kind);
  assert.deepEqual(order("size_asc"), ["Enemy_Keese", "Enemy_Stalfos", "Enemy_Dodongo", "Enemy_Mystery"]);
  assert.deepEqual(order("size_desc"), ["Enemy_Dodongo", "Enemy_Stalfos", "Enemy_Keese", "Enemy_Mystery"]);
  assert.deepEqual(order("name"), ["Enemy_Dodongo", "Enemy_Mystery", "Enemy_Keese", "Enemy_Stalfos"]);
  assert.deepEqual(order("tuned"), ["Enemy_Keese", "Enemy_Dodongo", "Enemy_Mystery", "Enemy_Stalfos"]);
  assert.equal(kinds[0].kind, "Enemy_Stalfos");
  const names = (q, tuned) => plain(ctx.szFilterKinds(kinds, q, tuned)).map(k => k.kind);
  assert.deepEqual(names("stal", false), ["Enemy_Stalfos"]);
  assert.deepEqual(names("enemy_c_xl_keese", false), ["Enemy_Keese"]);
  assert.deepEqual(names("", true), ["Enemy_Keese"]);
  assert.deepEqual(names("dodongo", true), []);
});

test("the six stat multipliers match gen_enemy_sizes.py exponents and 3-decimal rounding", () => {
  const { ctx } = loadScale(null);
  const want = {
    0.4: [0.4, 0.577, 1.51, 1.51, 0.662, 0.76],
    0.632: [0.632, 0.759, 1.229, 1.229, 0.813, 0.871],
    1.581: [1.581, 1.316, 0.814, 0.814, 1.229, 1.147],
    2.5: [2.5, 1.733, 0.662, 0.662, 1.51, 1.316],
    0.05: [0.05, 0.166, 3.85, 3.85, 0.26, 0.407],
    20: [20, 6.034, 0.26, 0.26, 3.85, 2.456],
    0.999: [0.999, 0.999, 1, 1, 1, 1],
    1.001: [1.001, 1.001, 1, 1, 1, 1],
    3.137: [3.137, 1.986, 0.598, 0.598, 1.673, 1.409]
  };
  const keys = ["hp_mult", "damage_mult", "speed_mult", "turn_speed_mult", "attack_interval_mult", "sight_mult"];
  for (const [scale, row] of Object.entries(want)) {
    const got = plain(ctx.szStatMults(Number(scale)));
    assert.deepEqual(Object.keys(got), keys);
    assert.deepEqual(keys.map(k => got[k]), row, "scale " + scale);
  }
  assert.equal(ctx.szR3(0.0625), 0.062);
  assert.equal(ctx.szR3(0.1875), 0.188);
  assert.equal(Object.is(ctx.szR3(-0.0001), 0), true);
});

test("Auto S/L computes the square roots of XS and XL to 3 decimals, and the button applies them", async () => {
  const g = makeGame();
  const s = loadScale(g);
  assert.deepEqual(plain(s.ctx.szAutoMid(0.4, 2.5)), { S: 0.632, L: 1.581 });
  assert.deepEqual(plain(s.ctx.szAutoMid(0.123, 7.777)), { S: 0.351, L: 2.789 });
  assert.deepEqual(plain(s.ctx.szAutoMid(null, 2.5)), { S: null, L: 1.581 });
  assert.deepEqual(plain(s.ctx.szAutoMid(0.9999, 1.0001)), { S: 0.999, L: 1.001 });

  await s.studio.open({ kind: "Enemy_Stalfos" });
  s.setInput("sc-sl-XS", 0.25);
  s.setInput("sc-num-XL", 4, "change");
  await s.editorBtn("Auto S/L from XS/XL").click();
  const edit = plain(s.state().edit);
  assert.deepEqual([edit.XS.scale, edit.S.scale, edit.L.scale, edit.XL.scale], [0.25, 0.5, 2, 4]);
  assert.equal(s.dom.byId("sc-num-S").value, "0.5");
  assert.equal(s.dom.byId("sc-sl-L").value, "2");
  assert.equal(s.dom.byId("sc-dirty").textContent, "unsaved: XS, S, L, XL");
  const readout = textOf(s.dom.byId("sc-readout"));
  assert.ok(readout.includes("Damage (damage_mult)") && readout.includes("Sight (sight_mult)"));
  const cells = plain(s.ctx.szStatMults(0.25));
  const sm = walk(s.dom.byId("sc-readout"), []).filter(n => n.tagName === "TR").map(tr => tr.children.map(c => c.textContent));
  assert.deepEqual(sm[0], ["Multiplier", "XS", "S", "M", "L", "XL"]);
  assert.deepEqual(sm.find(r => r[0].startsWith("HP")).slice(1), ["0.25", "0.5", "1", "2", "4"]);
  assert.deepEqual(sm.find(r => r[0].startsWith("Speed")).slice(1, 4), [String(cells.speed_mult), String(s.ctx.szStatMults(0.5).speed_mult), "1"]);
  assert.deepEqual(sm.find(r => r[0] === "Body size").slice(1), ["0.45 m", "0.90 m", "1.80 m", "3.60 m", "7.20 m"]);
});

test("found === false shows a banner whose button opens Settings", async () => {
  const g = makeGame({ sizes: { found: false, path: "work/data/enemy_sizes.json", weights: null, kinds: [] } });
  const s = loadScale(g);
  await s.studio.open();
  const banner = s.dom.byId("sc-banner");
  assert.equal(banner.hidden, false);
  assert.ok(textOf(banner).includes("enemy_sizes.json was not found at work/data/enemy_sizes.json"));
  const btn = s.dom.byId("sc-open-settings");
  assert.equal(btn.textContent, "Open Settings (Data path)");
  await btn.click();
  assert.deepEqual(plain(s.switched), [["settings", { push: true }]]);

  const none = loadScale(makeGame({ sizes: { found: false, path: null, weights: null, kinds: [] } }));
  await none.studio.open();
  assert.ok(textOf(none.dom.byId("sc-banner")).includes("No Data path is set"));

  g.sizes = sizesDoc();
  await s.studio.reload();
  assert.equal(s.dom.byId("sc-banner").hidden, true);
  assert.equal(s.state().kind, "Enemy_Keese");
});

test("the picker lists name, body size, tier summary and hand-tuned pill, and search, toggle and sort drive it", async () => {
  const s = loadScale(makeGame());
  await s.studio.open();
  const items = () => s.dom.byId("sc-list").children.filter(n => n.dataset && n.dataset.kind);
  assert.deepEqual(items().map(n => n.dataset.kind), ["Enemy_Keese", "Enemy_Stalfos", "Enemy_Dodongo", "Enemy_Mystery"]);
  const keese = textOf(items()[0]);
  assert.ok(keese.includes("Keese") && keese.includes("0.50 m") && keese.includes("hand-tuned") && keese.includes("L 1.7 · XL 2.5"));
  const stalfos = textOf(items()[1]);
  assert.ok(stalfos.includes("1.80 m") && stalfos.includes("XS 0.4 · S 0.632 · L 1.581 · XL 2.5") && !stalfos.includes("hand-tuned"));
  assert.ok(textOf(items()[3]).includes("Enemy_Mystery") && textOf(items()[3]).includes("no body size"));
  assert.equal(s.dom.byId("sc-count").textContent, "4 of 4 enemies");
  assert.equal(items()[0].classList.contains("on"), true);

  s.setInput("sc-sort", "size_desc", "change");
  assert.deepEqual(items().map(n => n.dataset.kind), ["Enemy_Dodongo", "Enemy_Stalfos", "Enemy_Keese", "Enemy_Mystery"]);
  s.setInput("sc-q", "st");
  assert.deepEqual(items().map(n => n.dataset.kind), ["Enemy_Stalfos", "Enemy_Mystery"]);
  s.setInput("sc-q", "");
  s.dom.byId("sc-tuned").checked = true;
  s.dom.byId("sc-tuned").dispatch("change");
  assert.deepEqual(items().map(n => n.dataset.kind), ["Enemy_Keese"]);
  assert.equal(s.dom.byId("sc-count").textContent, "1 of 4 enemies");

  s.dom.byId("sc-tuned").checked = false;
  s.dom.byId("sc-tuned").dispatch("change");
  await items()[1].click();
  assert.equal(s.state().kind, "Enemy_Stalfos");
  assert.equal(s.studio.getHashParams(), "kind=Enemy_Stalfos");
  assert.ok(textOf(s.dom.byId("sc-editor")).includes("vanilla size 1.80 m"));
});

test("Visual preview spawns the base actor through /api/game/spawn and scales it through /api/recolor/game", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.open({ kind: "Enemy_Stalfos" });
  s.setInput("sc-sl-XL", 3);
  await s.editorBtn("Spawn XL").click();
  const calls = gameCalls(g);
  assert.deepEqual(calls.map(c => c.url + ":" + (c.body.op || "spawn")), [
    "/api/recolor/game:nearby",
    "/api/game/spawn:spawn",
    "/api/recolor/game:nearby",
    "/api/recolor/game:freeze",
    "/api/recolor/game:set"
  ]);
  assert.equal(calls[1].body.kind, "Enemy_Stalfos");
  assert.deepEqual(calls[1].body.at, [10, 2, 25.7]);
  assert.deepEqual(calls[3].body, { op: "freeze", key: "101.1", on: true });
  assert.deepEqual(calls[4].body, { op: "set", key: "101.1", param: "scale", value: 3 });
  assert.deepEqual(plain(s.state().spawned), { XL: ["101.1"] });
  assert.ok(g.calls.some(c => c.url === "/api/warp?id=1"));
  assert.equal(s.dom.byId("sc-status").className, "rc-msg ok");
  assert.ok(s.dom.byId("sc-spawned").textContent.includes("XL [101.1]"));

  g.calls.length = 0;
  s.dom.byId("sc-freeze").checked = false;
  s.dom.byId("sc-freeze").dispatch("change");
  await s.editorBtn("Spawn M").click();
  assert.deepEqual(gameCalls(g).map(c => c.body.op || "spawn"), ["nearby", "spawn", "nearby"]);
  assert.deepEqual(plain(s.state().spawned), { XL: ["101.1"], M: ["102.1"] });

  g.known.delete("Enemy_Stalfos");
  await s.editorBtn("Spawn S").click();
  assert.equal(s.dom.byId("sc-status").className, "rc-msg bad");
  assert.ok(s.dom.byId("sc-status").textContent.includes("Enemy_Stalfos did not appear"));
});

test("Spawn Lineup places XS to XL side by side in front of Link and slider drags update them through a serialized, coalescing queue", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.open({ kind: "Enemy_Stalfos" });
  await s.editorBtn("Spawn Lineup (XS–XL)").click();
  const spawns = g.calls.filter(c => c.url === "/api/game/spawn").map(c => c.body);
  assert.deepEqual(spawns.map(b => b.kind), Array(5).fill("Enemy_Stalfos"));
  const xs = spawns.map(b => b.at[0]);
  for (let i = 1; i < xs.length; i++) assert.ok(xs[i] > xs[i - 1] + 1, "lineup spots step sideways with a gap");
  assert.ok(Math.abs(xs[0] + xs[4] - 2 * 10 - (0.4 - 2.5) * 1.8 / 2) < 0.01);
  assert.deepEqual(spawns.map(b => b.at[1]), [2, 2, 2, 2, 2]);
  assert.deepEqual(spawns.map(b => b.at[2]), Array(5).fill(spawns[0].at[2]));
  assert.ok(spawns[0].at[2] >= 24, "lineup is ahead of Link along +z at yaw 0");
  assert.deepEqual(plain(s.state().spawned), { XS: ["101.1"], S: ["102.1"], M: ["103.1"], L: ["104.1"], XL: ["105.1"] });
  assert.deepEqual(g.sets, [
    { key: "101.1", param: "scale", value: 0.4 },
    { key: "102.1", param: "scale", value: 0.632 },
    { key: "104.1", param: "scale", value: 1.581 },
    { key: "105.1", param: "scale", value: 2.5 }
  ]);
  assert.equal(g.calls.filter(c => c.body && c.body.op === "freeze").length, 5);

  const turned = plain(s.ctx.szLineupSpots([0, 0, 0], 90, [1, 1, 1]));
  assert.deepEqual(turned.map(p => p[0]), [4, 4, 4]);
  assert.deepEqual(turned.map(p => p[2]), [2, 0, -2]);
  assert.equal(s.ctx.szLineupSpots(null, 0, [1]), null);

  g.sets.length = 0;
  g.maxInFlight = 0;
  g.busyOnce = 1;
  let release = null;
  g.gate = new Promise(r => { release = r; });
  s.setInput("sc-sl-XL", 2.1);
  s.setInput("sc-sl-XL", 2.2);
  s.setInput("sc-sl-XL", 2.3);
  s.setInput("sc-num-XS", 0.5);
  s.setInput("sc-sl-XL", 2.4);
  await new Promise(r => setTimeout(r, 5));
  assert.equal(g.inFlight, 1);
  assert.deepEqual(g.sets, []);
  g.gate = null;
  release();
  await s.ctx.szFlush();
  await s.ctx.szFlush();
  assert.equal(g.maxInFlight, 1);
  assert.deepEqual(g.sets, [
    { key: "105.1", param: "scale", value: 2.4 },
    { key: "101.1", param: "scale", value: 0.5 }
  ]);
  assert.deepEqual(plain(s.state().pending), {});

  await s.dom.byId("sc-list").children.find(n => n.dataset.kind === "Enemy_Keese").click();
  assert.deepEqual(plain(s.state().spawned), {});
});

test("Playtest hitbox spawns the cloned tier actor, and says so inline when the loaded mod lacks it or the tier is unsaved", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.open({ kind: "Enemy_Stalfos" });
  s.setInput("sc-sl-XL", 3);
  await s.editorBtn("Spawn XL clone").click();
  const calls = gameCalls(g);
  assert.deepEqual(calls.map(c => c.body.op || "spawn"), ["nearby", "spawn", "nearby"]);
  assert.equal(calls[1].url, "/api/game/spawn");
  assert.equal(calls[1].body.kind, "Enemy_C_XL_Stalfos");
  assert.equal(g.sets.length, 0);
  const note = s.dom.byId("sc-notice");
  assert.equal(note.className, "sz-notice ok");
  assert.equal(note.hidden, false);
  assert.ok(note.textContent.includes("Spawned Enemy_C_XL_Stalfos [101.1]") && note.textContent.includes("saved scale 2.5"));
  assert.ok(note.textContent.includes("The slider is at 3"));

  await s.editorBtn("Spawn S clone").click();
  assert.equal(note.className, "sz-notice bad");
  assert.ok(note.textContent.includes("Enemy_C_S_Stalfos did not spawn"));
  assert.ok(note.textContent.includes("The loaded game or mod does not have this cloned actor"));
  assert.ok(note.textContent.includes("feature-random-enemy-sizes"));

  await s.dom.byId("sc-list").children.find(n => n.dataset.kind === "Enemy_Keese").click();
  g.calls.length = 0;
  await s.editorBtn("Spawn XS clone").click();
  assert.equal(gameCalls(g).length, 0);
  assert.ok(s.dom.byId("sc-notice").textContent.includes("XS is not saved for Keese yet"));
});

test("Save posts only the changed tiers to /api/enemies/sizes, reports status, and supports adding omitted XS/S", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.open({ kind: "Enemy_Stalfos" });
  assert.equal(s.dom.byId("sc-save").disabled, true);
  await s.dom.byId("sc-save").click();
  assert.equal(g.saves.length, 0);
  assert.equal(s.dom.byId("sc-status").textContent, "no scale changes to save");

  s.setInput("sc-sl-XS", 0.3);
  s.setInput("sc-num-L", 1.75, "change");
  assert.equal(s.dom.byId("sc-save").disabled, false);
  await s.dom.byId("sc-save").click();
  assert.deepEqual(g.saves, [{ kind: "Enemy_Stalfos", tiers: { XS: { scale: 0.3 }, L: { scale: 1.75 } } }]);
  const post = g.calls.find(c => c.url === "/api/enemies/sizes" && c.body);
  assert.ok(post);
  const st = s.dom.byId("sc-status");
  assert.equal(st.className, "rc-msg ok");
  assert.ok(st.textContent.includes("saved XS, L for Stalfos as hand-tuned in data/enemy_sizes.json"));
  assert.equal(s.dom.byId("sc-dirty").textContent, "no unsaved changes");
  assert.ok(textOf(s.dom.byId("sc-list")).includes("XS 0.3 · S 0.632 · L 1.75 · XL 2.5"));
  assert.equal(plain(s.state().doc.kinds.find(k => k.kind === "Enemy_Stalfos")).hand_tuned, true);

  await s.dom.byId("sc-list").children.find(n => n.dataset.kind === "Enemy_Keese").click();
  assert.equal(s.dom.byId("sc-on-XS").checked, false);
  assert.equal(s.dom.byId("sc-on-XS").disabled, false);
  assert.equal(s.dom.byId("sc-sl-XS").disabled, true);
  assert.equal(s.dom.byId("sc-on-L").disabled, true);
  assert.equal(s.dom.byId("sc-sl-XS").attributes.min, "0.05");
  assert.equal(s.dom.byId("sc-num-XL").attributes.max, "20");
  const hp = () => walk(s.dom.byId("sc-readout"), []).filter(n => n.tagName === "TR").map(tr => tr.children.map(c => c.textContent)).find(r => r[0].startsWith("HP"));
  assert.deepEqual(hp().slice(1), ["—", "—", "1", "1.7", "2.5"]);
  s.dom.byId("sc-on-XS").checked = true;
  s.dom.byId("sc-on-XS").dispatch("change");
  s.setInput("sc-num-XS", 0.64, "change");
  s.dom.byId("sc-on-S").checked = true;
  s.dom.byId("sc-on-S").dispatch("change");
  assert.deepEqual(hp().slice(1, 3), ["0.64", "0.8"]);
  s.setInput("sc-num-XS", 1.4, "change");
  assert.equal(s.state().edit.XS.scale, 0.999);
  s.setInput("sc-num-XS", 0.64, "change");
  await s.dom.byId("sc-save").click();
  assert.deepEqual(g.saves[1], { kind: "Enemy_Keese", tiers: { XS: { scale: 0.64 }, S: { scale: 0.8 } } });
  assert.equal(s.dom.byId("sc-on-XS").disabled, true);

  g.fetch = null;
  const failing = makeGame();
  const f = loadScale({ fetch: async (url, init) => (url === "/api/enemies/sizes" && init && init.body ? { ok: false, status: 400, json: async () => ({ error: "XL scale must be above 1.0" }) } : failing.fetch(url, init)) });
  await f.studio.open({ kind: "Enemy_Stalfos" });
  f.setInput("sc-sl-XL", 3);
  await f.dom.byId("sc-save").click();
  assert.equal(f.dom.byId("sc-status").className, "rc-msg bad");
  assert.ok(f.dom.byId("sc-status").textContent.includes("XL scale must be above 1.0"));
  assert.equal(f.dom.byId("sc-dirty").textContent, "unsaved: XL");
});

test("a slider edit made while Save is in flight survives, and Save is disabled until the request ends", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.open({ kind: "Enemy_Stalfos" });
  s.setInput("sc-sl-XS", 0.3);
  let release = null;
  g.saveGate = new Promise(r => { release = r; });
  const saving = s.dom.byId("sc-save").click();
  await new Promise(r => setTimeout(r, 5));
  assert.equal(s.state().saving, true);
  assert.equal(s.dom.byId("sc-save").disabled, true);
  s.setInput("sc-sl-XL", 3);
  assert.equal(s.dom.byId("sc-save").disabled, true);
  await s.dom.byId("sc-save").click();
  assert.equal(g.calls.filter(c => c.url === "/api/enemies/sizes" && c.body).length, 1);
  g.saveGate = null;
  release();
  await saving;
  assert.deepEqual(g.saves, [{ kind: "Enemy_Stalfos", tiers: { XS: { scale: 0.3 } } }]);
  assert.equal(s.state().saving, false);
  assert.equal(s.state().edit.XS.scale, 0.3);
  assert.equal(s.state().edit.XL.scale, 3);
  assert.equal(s.dom.byId("sc-sl-XL").value, "3");
  assert.equal(s.dom.byId("sc-dirty").textContent, "unsaved: XL");
  assert.equal(s.dom.byId("sc-save").disabled, false);
  assert.equal(s.dom.byId("sc-status").className, "rc-msg ok");
  await s.dom.byId("sc-save").click();
  assert.deepEqual(g.saves[1], { kind: "Enemy_Stalfos", tiers: { XL: { scale: 3 } } });
  assert.equal(s.dom.byId("sc-dirty").textContent, "no unsaved changes");

  s.setInput("sc-sl-L", 1.9);
  g.saveGate = new Promise(r => { release = r; });
  const again = s.dom.byId("sc-save").click();
  await new Promise(r => setTimeout(r, 5));
  await s.dom.byId("sc-list").children.find(n => n.dataset.kind === "Enemy_Keese").click();
  await s.dom.byId("sc-list").children.find(n => n.dataset.kind === "Enemy_Stalfos").click();
  s.setInput("sc-sl-XS", 0.2);
  g.saveGate = null;
  release();
  await again;
  assert.equal(s.state().edit.L.scale, 1.9);
  assert.equal(s.state().edit.XS.scale, 0.2);
  assert.equal(s.dom.byId("sc-dirty").textContent, "unsaved: XS");

  const failing = makeGame();
  const f = loadScale({ fetch: async (url, init) => (url === "/api/enemies/sizes" && init && init.body ? { ok: false, status: 500, json: async () => ({ error: "disk full" }) } : failing.fetch(url, init)) });
  await f.studio.open({ kind: "Enemy_Stalfos" });
  f.setInput("sc-sl-XL", 3);
  await f.dom.byId("sc-save").click();
  assert.equal(f.state().saving, false);
  assert.equal(f.dom.byId("sc-save").disabled, false);
});

test("switching enemy during a lineup spawn stops the run and keeps the old enemy's actors out of the new enemy's sliders", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.open({ kind: "Enemy_Stalfos" });
  let release = null;
  g.spawnGate = new Promise(r => { release = r; });
  const run = s.editorBtn("Spawn Lineup (XS–XL)").click();
  await new Promise(r => setTimeout(r, 5));
  assert.equal(s.state().busy, true);
  await s.dom.byId("sc-list").children.find(n => n.dataset.kind === "Enemy_Dodongo").click();
  g.spawnGate = null;
  release();
  await run;
  assert.equal(s.state().kind, "Enemy_Dodongo");
  assert.equal(s.state().busy, false);
  assert.equal(g.calls.filter(c => c.url === "/api/game/spawn").length, 1);
  assert.deepEqual(plain(s.state().spawned), {});
  assert.deepEqual(plain(s.state().pending), {});
  assert.equal(g.calls.filter(c => c.body && c.body.op === "freeze").length, 0);
  assert.equal(s.dom.byId("sc-status").className, "rc-msg bad");
  assert.ok(s.dom.byId("sc-status").textContent.includes("stopped spawning Enemy_Stalfos"));
  assert.ok(s.dom.byId("sc-spawned").textContent.includes("No preview spawned yet"));
  s.setInput("sc-sl-XL", 3);
  s.setInput("sc-sl-XS", 0.3);
  await s.ctx.szFlush();
  assert.deepEqual(g.sets, []);

  await s.editorBtn("Spawn XL").click();
  assert.deepEqual(plain(s.state().spawned), { XL: ["102.1"] });
  assert.deepEqual(g.sets, [{ key: "102.1", param: "scale", value: 3 }]);
});

test("picking another enemy with unsaved slider edits says which tiers were discarded", async () => {
  const s = loadScale(makeGame());
  await s.studio.open({ kind: "Enemy_Stalfos" });
  const pick = kind => s.dom.byId("sc-list").children.find(n => n.dataset.kind === kind).click();
  s.setInput("sc-sl-XS", 0.3);
  s.setInput("sc-num-L", 1.75, "change");
  await pick("Enemy_Keese");
  assert.equal(s.dom.byId("sc-status").textContent, "discarded unsaved XS, L for Stalfos");
  assert.equal(s.dom.byId("sc-status").className, "rc-msg");
  await pick("Enemy_Stalfos");
  assert.equal(s.dom.byId("sc-status").textContent, "discarded unsaved XS, L for Stalfos");
  assert.equal(s.dom.byId("sc-dirty").textContent, "no unsaved changes");
  s.setInput("sc-sl-XL", 3);
  await pick("Enemy_Stalfos");
  assert.equal(s.state().edit.XL.scale, 2.5);
  assert.equal(s.dom.byId("sc-status").textContent, "discarded unsaved XL for Stalfos");
});

test("the scale queue clears its runner even when it starts with nothing pending", async () => {
  const s = loadScale(makeGame());
  await s.studio.open({ kind: "Enemy_Stalfos" });
  await s.ctx.szFlush();
  assert.equal(s.state().flushRun, null);
  await s.editorBtn("Spawn XL").click();
  assert.equal(s.state().flushRun, null);
  assert.deepEqual(plain(s.state().pending), {});
});

test("without Longshot the Scale tab still browses, edits and saves, and spawn actions are disabled with a reason", async () => {
  const g = makeGame();
  const s = loadScale(g, { LONGSHOT_MOD: false });
  await s.studio.open({ kind: "Enemy_Stalfos" });
  assert.equal(g.calls.some(c => c.url.startsWith("/api/live")), false);
  for (const label of ["Spawn XS", "Spawn M", "Spawn Lineup (XS–XL)", "Spawn XL clone"]) {
    const b = s.editorBtn(label);
    assert.equal(b.disabled, true, label);
    assert.ok(b.title.includes("Longshot is not connected"), label);
  }
  assert.ok(textOf(s.dom.byId("sc-editor")).includes("Longshot is not connected, so spawning in a running game is off."));
  assert.equal(await s.ctx.szSpawnLineup(), false);
  assert.equal(gameCalls(g).length, 0);
  s.setInput("sc-sl-XL", 3.2);
  await s.dom.byId("sc-save").click();
  assert.deepEqual(g.saves, [{ kind: "Enemy_Stalfos", tiers: { XL: { scale: 3.2 } } }]);

  const noGame = makeGame({ live: { live: false, why: "no running game is connected" } });
  const n = loadScale(noGame);
  await n.studio.open({ kind: "Enemy_Stalfos" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(n.editorBtn("Spawn L").disabled, true);
  assert.equal(n.editorBtn("Spawn L").title, "no running game is connected");
  n.studio.setLive({ live: true, pid: 1, pos: [0, 0, 0], yaw: 0, warp: { ok: true } });
  assert.equal(n.editorBtn("Spawn L").disabled, false);
  n.studio.setLive({ live: true, pid: 1, warp: { ok: false, why: "not user's own" } });
  assert.ok(n.editorBtn("Spawn L clone").title.includes("Use the Control button above"));
});

test("the ? Sources popover documents the data file, both endpoints and both spawn modes", async () => {
  const s = loadScale(makeGame());
  await s.studio.open();
  const btn = s.dom.byId("sc-help-btn");
  const pop = s.dom.byId("sc-help");
  assert.equal(btn.textContent, "?");
  assert.equal(pop.hidden, true);
  btn.dispatch("click");
  assert.equal(pop.hidden, false);
  const text = textOf(pop);
  for (const want of ["<Data path>/enemy_sizes.json", "GET /api/enemies/sizes", "POST /api/enemies/sizes", "Visual preview", "Playtest hitbox", "/api/game/spawn", "/api/recolor/game", "Enemy_C_<Tier>_<Stem>"]) {
    assert.ok(text.includes(want), want);
  }
  s.dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(pop.hidden, true);
  btn.dispatch("click");
  s.dom.doc.dispatch("click", { target: s.dom.byId("sc-list") });
  assert.equal(pop.hidden, true);
});

test("ScaleStudio.reload refetches after a Data path change and applyHash selects the kind", async () => {
  const g = makeGame();
  const s = loadScale(g);
  await s.studio.reload();
  assert.equal(g.calls.length, 0);
  await s.studio.applyHash(new URLSearchParams("tab=actor_mod&sub=scale&kind=Enemy_Dodongo"));
  assert.equal(s.state().kind, "Enemy_Dodongo");
  assert.deepEqual(plain(s.ctx.szParseHash("kind=--bad!")), { kind: "" });
  g.sizes.kinds = g.sizes.kinds.filter(k => k.kind !== "Enemy_Dodongo");
  g.sizes.path = "other/enemy_sizes.json";
  await s.studio.reload();
  assert.equal(g.calls.filter(c => c.url === "/api/enemies/sizes").length, 2);
  assert.equal(s.dom.byId("sc-count").textContent, "3 of 3 enemies");
  assert.equal(s.state().kind, "Enemy_Keese");
  assert.ok(s.dom.byId("sc-status").textContent.includes("other/enemy_sizes.json"));
});
