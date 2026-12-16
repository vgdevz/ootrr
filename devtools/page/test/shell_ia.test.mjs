import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const read = name => fs.readFileSync(path.join(pageDir, name), "utf8");

function makeDom() {
  const ids = new Map();
  const docListeners = {};
  const mkEl = (tag, id) => {
    const listeners = {};
    const node = {
      tagName: String(tag).toUpperCase(),
      children: [],
      parent: null,
      style: {},
      dataset: {},
      attributes: {},
      className: "",
      textContent: "",
      value: "",
      title: "",
      hidden: false,
      listeners,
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
        return node.dispatch("click");
      },
      append(...kids) {
        for (const k of kids) {
          if (k === null || k === undefined) continue;
          if (typeof k === "object") k.parent = node;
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
      add(cls) { node.classList.toggle(cls, true); },
      remove(cls) { node.classList.toggle(cls, false); },
      contains(cls) { return node.className.split(/\s+/).includes(cls); }
    };
    if (id) { node.id = id; ids.set(id, node); }
    return node;
  };
  const descendants = (root, tag, out) => {
    for (const c of root.children) {
      if (!c || typeof c !== "object" || !c.tagName) continue;
      if (c.tagName === tag) out.push(c);
      descendants(c, tag, out);
    }
    return out;
  };
  const doc = {
    body: { dataset: { tab: "map" } },
    createElement: tag => mkEl(tag),
    createTextNode: text => ({ nodeType: 3, textContent: String(text) }),
    getElementById: id => ids.get(id) || null,
    querySelectorAll(sel) {
      const m = /^#([\w-]+) (\w+)$/.exec(sel);
      const root = m ? ids.get(m[1]) : null;
      return root ? descendants(root, m[2].toUpperCase(), []) : [];
    },
    addEventListener(type, fn) {
      (docListeners[type] = docListeners[type] || []).push(fn);
    },
    dispatch(type, ev) {
      for (const fn of docListeners[type] || []) fn(ev || {});
    }
  };
  return { doc, mkEl, byId: id => doc.getElementById(id) };
}

function textOf(node) {
  if (typeof node === "string") return node;
  if (!node || typeof node !== "object") return "";
  if (node.nodeType === 3) return node.textContent;
  if (node.children && node.children.length) return node.children.map(textOf).join("");
  return node.textContent || "";
}

function subBar(dom, id, subs) {
  const bar = dom.mkEl("div", id);
  for (const s of subs) {
    const b = dom.mkEl("button");
    b.dataset.sub = s;
    bar.append(b);
  }
  return bar;
}

function loadShell(startHash, winExtra) {
  const dom = makeDom();
  for (const t of ["map", "data", "logic", "actor-mod", "romfs", "settings"]) {
    dom.mkEl("button", "tab-" + t);
    dom.mkEl("div", "panel-" + t);
  }
  for (const id of ["panel-graph", "panel-groups", "panel-flags", "panel-recolor", "sc-panel", "panel-scores", "dt-table", "dt-goalbar"]) dom.mkEl("div", id);
  const romfsBar = subBar(dom, "romfs-subtabs", ["graph", "groups", "flags"]);
  const actorBar = subBar(dom, "actor-mod-subtabs", ["color", "scale"]);
  const bridge = { groups: [], kinds: [], openGroup(k) { bridge.groups.push(k); }, openKind(k) { bridge.kinds.push(k); } };
  const frame = dom.mkEl("iframe", "graph-frame");
  frame.contentWindow = { GraphBridge: bridge, location: { pathname: "/graph/logic-graphs.html" }, postMessage() {} };
  const calls = [];
  const studio = (name, params) => ({
    open(arg) { calls.push([name, "open", arg === undefined ? null : arg]); },
    applyHash(p) { calls.push([name, "applyHash", p.toString()]); },
    getHashParams: () => params.value
  });
  const params = { groups: { value: "" }, flags: { value: "" }, color: { value: "" }, data: { value: "" } };
  const winListeners = {};
  const loc = { hash: startHash || "", pathname: "/", search: "" };
  const pushes = [];
  const history = {
    pushState(_s, _t, url) { loc.hash = url.startsWith("#") ? url : ""; pushes.push(url); },
    replaceState(_s, _t, url) { loc.hash = url.startsWith("#") ? url : ""; }
  };
  const win = Object.assign({
    innerWidth: 1280,
    location: loc,
    history,
    LONGSHOT_MOD: true,
    GroupsStudio: studio("groups", params.groups),
    FlagsStudio: studio("flags", params.flags),
    RecolorStudio: studio("color", params.color),
    DataStudio: studio("data", params.data),
    addEventListener(type, fn) { (winListeners[type] = winListeners[type] || []).push(fn); },
    dispatchEvent() {},
    dispatch(type, ev) { for (const fn of winListeners[type] || []) fn(ev || {}); }
  }, winExtra || {});
  const sandbox = { document: dom.doc, window: win, location: loc, history, URLSearchParams, setTimeout, Event: function Event(type) { this.type = type; } };
  vm.createContext(sandbox);
  vm.runInContext(read("shell.js"), sandbox, { filename: "shell.js" });
  dom.doc.dispatch("DOMContentLoaded");
  const go = hash => { loc.hash = hash; win.dispatch("hashchange"); };
  const shown = id => dom.byId(id).style.display === "flex";
  const subOn = (bar, sub) => bar.children.find(b => b.dataset.sub === sub).classList.contains("on");
  return { dom, win, loc, calls, params, pushes, frame, bridge, go, shown, romfsBar, actorBar, subOn, dt: win.DevTools };
}

test("index.html lays out Map, Data, Logic, Actor Modifier, RomFS, Settings with their sub-tabs", () => {
  const html = read("index.html");
  const tabs = html.slice(html.indexOf('<div id="tabs">'), html.indexOf('<div id="panel-map">'));
  const tabIds = [...tabs.matchAll(/<button id="tab-([a-z-]+)"[^>]*>([^<]+)</g)].map(m => [m[1], m[2]]);
  assert.deepEqual(tabIds, [["map", "Map"], ["data", "Data"], ["logic", "Logic"], ["actor-mod", "Actor Modifier"], ["romfs", "RomFS"], ["settings", "Settings"]]);
  const subs = id => {
    const m = new RegExp('<div id="' + id + '"[^>]*>(.*?)</div>').exec(html);
    assert.ok(m, id + " exists");
    return [...m[1].matchAll(/data-sub="([a-z_]+)">([^<]+)</g)].map(x => [x[1], x[2]]);
  };
  assert.deepEqual(subs("dt-subtabs"), [["kinds", "Enemy Kinds"], ["placements", "Enemy Placements"], ["gates", "Gates"], ["enemy_rando_difficulty", "Enemy Rando Difficulty"], ["score_manager", "Score Manager"]]);
  assert.deepEqual(subs("romfs-subtabs"), [["graph", "Graph"], ["groups", "AiGroups"], ["flags", "Flags"]]);
  assert.deepEqual(subs("actor-mod-subtabs"), [["color", "Color"], ["scale", "Scale"]]);
  const order = ['id="panel-romfs"', 'id="panel-graph"', 'id="graph-frame"', 'id="panel-groups"', 'id="rg-table"', 'id="panel-flags"', 'id="fl-table"', 'id="panel-actor-mod"', 'id="sc-panel"', 'id="panel-recolor"', 'id="rc-params-grid"', 'id="panel-settings"'];
  const at = order.map(s => html.indexOf(s));
  assert.equal(at.includes(-1), false, "every RomFS and Actor Modifier container exists");
  assert.deepEqual(at, [...at].sort((a, b) => a - b), "containers nest in the expected order");
  for (const gone of ['id="tab-graph"', 'id="tab-flags"', 'id="tab-recolor"', "UI Manager", 'data-sub="ui_manager"']) {
    assert.equal(html.includes(gone), false, gone + " is gone");
  }
  assert.ok(html.includes('<script src="groups.js"></script>'));
});

test("shell.js, groups.js and index.html stay pure DOM with zero comments", () => {
  for (const name of ["shell.js", "groups.js", "index.html"]) {
    const src = read(name);
    for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "<!--"]) {
      assert.equal(src.includes(bad), false, name + " must not contain " + bad);
    }
    assert.equal(/\beval\s*\(/.test(src), false, name + " must not call eval");
  }
  for (const name of ["shell.js", "groups.js"]) {
    assert.equal(read(name).includes("//"), false, name + " must not contain line comments");
    assert.equal(read(name).includes("/*"), false, name + " must not contain block comments");
  }
  const style = /<style>([\s\S]*?)<\/style>/.exec(read("index.html"));
  assert.ok(style, "index.html has a style block");
  assert.equal(style[1].includes("/*"), false, "index.html CSS must not contain block comments");
});

test("parseHashTab maps new and legacy hashes onto the six top-level tabs", () => {
  const { dt } = loadShell("");
  const cases = {
    "#tab=romfs": "romfs", "#tab=romfs&sub=flags": "romfs", "#tab=graph&g=x": "romfs", "#tab=flags&q=x": "romfs",
    "#tab=data&sub=groups": "romfs", "#g=x": "romfs", "#logic-graphs?g=x": "romfs", "#enemy-tables?sub=groups": "romfs",
    "#tab=data": "data", "#tab=scores": "data", "#tab=data&sub=ui_manager": "data", "#tab=data&sub=score_manager": "data",
    "#tab=actor_mod": "actor_mod", "#tab=actor_mod&sub=scale": "actor_mod", "#tab=recolor&kind=Enemy_Beamos": "actor_mod",
    "#tab=logic": "logic", "#tab=settings": "settings", "#tab=map": "map", "": "map"
  };
  for (const [hash, tab] of Object.entries(cases)) assert.equal(dt.parseHashTab(hash), tab, hash);
});

test("RomFS routes graph, groups and flags sub-tabs and defaults to graph", () => {
  const s = loadShell("#tab=romfs");
  assert.equal(s.dt.currentTab(), "romfs");
  assert.equal(s.dt.currentSub(), "graph");
  assert.equal(s.dom.doc.body.dataset.tab, "romfs");
  assert.equal(s.dom.byId("tab-romfs").classList.contains("on"), true);
  assert.equal(s.shown("panel-romfs") && s.shown("panel-graph"), true);
  assert.equal(s.shown("panel-groups") || s.shown("panel-flags") || s.shown("panel-map"), false);
  assert.equal(s.subOn(s.romfsBar, "graph"), true);
  assert.equal(s.frame.src, "/graph/logic-graphs.html");

  s.go("#tab=romfs&sub=groups&scope=enemies&q=Deku");
  assert.equal(s.dt.currentSub(), "groups");
  assert.equal(s.shown("panel-groups"), true);
  assert.equal(s.shown("panel-graph") || s.shown("panel-flags"), false);
  assert.equal(s.subOn(s.romfsBar, "groups") && !s.subOn(s.romfsBar, "graph"), true);
  assert.deepEqual(s.calls.at(-1), ["groups", "applyHash", "tab=romfs&sub=groups&scope=enemies&q=Deku"]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups&scope=enemies&q=Deku");

  s.go("#tab=romfs&sub=flags&q=Boss");
  assert.equal(s.dt.currentSub(), "flags");
  assert.equal(s.shown("panel-flags"), true);
  assert.equal(s.shown("panel-graph") || s.shown("panel-groups"), false);
  assert.deepEqual(s.calls.at(-1), ["flags", "applyHash", "tab=romfs&sub=flags&q=Boss"]);

  s.go("#tab=romfs&sub=graph&g=abc");
  assert.equal(s.dt.currentSub(), "graph");
  assert.equal(s.shown("panel-graph"), true);

  s.go("#tab=romfs&sub=bogus");
  assert.equal(s.dt.currentSub(), "graph");

  s.win.dispatch("message", { source: s.frame.contentWindow, data: { t: "ootrr-table", v: 1, op: "state", s: "g=abc&n=2", push: false } });
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph&g=abc&n=2");
});

test("RomFS and Actor Modifier tab and sub-tab clicks push explicit sub hashes", () => {
  const s = loadShell("");
  s.dom.byId("tab-romfs").click();
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph");
  s.params.groups.value = "scope=gates";
  s.romfsBar.children[1].click();
  assert.deepEqual(s.calls.at(-1), ["groups", "open", null]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups&scope=gates");
  s.params.flags.value = "q=Boss";
  s.romfsBar.children[2].click();
  assert.deepEqual(s.calls.at(-1), ["flags", "open", null]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=flags&q=Boss");
  s.dom.byId("tab-data").click();
  s.dom.byId("tab-romfs").click();
  assert.equal(s.dt.currentSub(), "flags", "RomFS remembers its last sub-tab");

  s.dom.byId("tab-actor-mod").click();
  assert.equal(s.dt.currentTab(), "actor_mod");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color");
  assert.deepEqual(s.calls.at(-1), ["color", "open", null]);
  assert.equal(s.shown("panel-actor-mod") && s.shown("panel-recolor"), true);
  assert.equal(s.shown("sc-panel") || s.shown("panel-romfs"), false);
  s.actorBar.children[1].click();
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=scale");
  assert.equal(s.shown("sc-panel"), true);
  assert.equal(s.shown("panel-recolor"), false);
  assert.equal(s.subOn(s.actorBar, "scale") && !s.subOn(s.actorBar, "color"), true);
  assert.deepEqual(s.pushes.slice(-2), ["#tab=actor_mod&sub=color", "#tab=actor_mod&sub=scale"]);
});

test("Actor Modifier routes color and scale, defaults to color, and stays open without LONGSHOT_MOD", () => {
  const scaleCalls = [];
  const s = loadShell("#tab=actor_mod");
  assert.equal(s.dt.currentTab(), "actor_mod");
  assert.equal(s.dt.currentSub(), "color");
  assert.equal(s.dom.byId("tab-actor-mod").classList.contains("on"), true);
  assert.deepEqual(s.calls.at(-1), ["color", "applyHash", "tab=actor_mod"]);

  s.go("#tab=actor_mod&sub=scale");
  assert.equal(s.dt.currentSub(), "scale");
  assert.equal(s.shown("sc-panel"), true);
  assert.equal(s.shown("panel-recolor"), false);

  s.go("#tab=actor_mod&sub=color&kind=Enemy_Beamos");
  assert.equal(s.dt.currentSub(), "color");
  assert.deepEqual(s.calls.at(-1), ["color", "applyHash", "tab=actor_mod&sub=color&kind=Enemy_Beamos"]);

  s.dt.switchTab("map");
  s.params.color.value = "kind=Enemy_Keese";
  s.dt.openRecolor("Enemy_Keese");
  assert.deepEqual(JSON.parse(JSON.stringify(s.calls.at(-1))), ["color", "open", { kind: "Enemy_Keese" }]);
  s.dt.syncHash(false);
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color&kind=Enemy_Keese");
  s.dt.openActorMod("scale");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=scale");

  const off = loadShell("", { LONGSHOT_MOD: false, ScaleStudio: { open(arg) { scaleCalls.push(arg === undefined ? null : arg); }, getHashParams: () => "kind=Enemy_Keese" } });
  off.dt.switchTab("actor_mod");
  assert.equal(off.dt.currentTab(), "actor_mod");
  assert.equal(off.shown("panel-actor-mod"), true);
  off.dt.openActorMod("scale");
  assert.equal(off.dt.currentTab() + "/" + off.dt.currentSub(), "actor_mod/scale");
  assert.equal(off.shown("sc-panel"), true);
  assert.equal(off.loc.hash, "#tab=actor_mod&sub=scale&kind=Enemy_Keese");
  off.dt.openScale("Enemy_Keese");
  assert.deepEqual(JSON.parse(JSON.stringify(scaleCalls)), [null, { kind: "Enemy_Keese" }]);
  off.dt.openRecolor("Enemy_Keese");
  assert.equal(off.dt.currentTab() + "/" + off.dt.currentSub(), "actor_mod/color");
});

test("every legacy hash redirects to its new tab and sub-tab", () => {
  const s = loadShell("#tab=graph&g=abc&n=2");
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph&g=abc&n=2");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/graph");

  s.go("#tab=graph");
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph");

  s.go("#tab=flags&q=Boss&flag=IsDead");
  assert.equal(s.loc.hash, "#tab=romfs&sub=flags&q=Boss&flag=IsDead");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/flags");
  assert.equal(s.shown("panel-flags"), true);
  assert.deepEqual(s.calls.at(-1), ["flags", "applyHash", "tab=flags&q=Boss&flag=IsDead"]);

  s.go("#tab=flags");
  assert.equal(s.loc.hash, "#tab=romfs&sub=flags");

  s.go("#tab=data&sub=groups&scope=gates&q=Deku");
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups&scope=gates&q=Deku");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/groups");
  assert.equal(s.shown("panel-groups"), true);
  assert.equal(s.shown("panel-data"), false);
  assert.deepEqual(s.calls.at(-1), ["groups", "applyHash", "tab=data&sub=groups&scope=gates&q=Deku"]);

  s.go("#tab=data&sub=groups");
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups");

  s.go("#tab=scores");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.equal(s.dt.currentTab(), "data");
  assert.equal(s.dt.currentSub(), "");
  assert.equal(s.shown("panel-data"), true);
  assert.equal(s.shown("panel-romfs"), false);
  assert.deepEqual(s.calls.at(-1), ["data", "applyHash", "sub=score_manager"]);

  s.go("#tab=map");
  s.go("#tab=data&sub=ui_manager");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.equal(s.dt.currentTab(), "data");
  assert.deepEqual(s.calls.at(-1), ["data", "applyHash", "sub=score_manager"]);

  s.go("#tab=recolor&kind=Enemy_Beamos");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color&kind=Enemy_Beamos");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "actor_mod/color");
  assert.equal(s.shown("panel-recolor"), true);
  assert.deepEqual(s.calls.at(-1), ["color", "applyHash", "tab=recolor&kind=Enemy_Beamos"]);

  s.go("#tab=recolor");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color");

  for (const [legacy, want] of [["graph", "romfs/graph"], ["flags", "romfs/flags"], ["recolor", "actor_mod/color"]]) {
    s.dt.switchTab("map");
    s.dt.switchTab(legacy);
    assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), want, "switchTab(" + legacy + ")");
  }
});

test("DevTools.openGraph, openGraphKind, openFlag, openRomfs, openData and openScores land on the new tabs", () => {
  const s = loadShell("");
  s.dt.openGraph("map:Deku:1", {});
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/graph");
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph");
  assert.equal(s.shown("panel-romfs") && s.shown("panel-graph"), true);
  assert.equal(s.frame.src, "/graph/logic-graphs.html");
  s.frame.dispatch("load");
  assert.deepEqual(s.bridge.groups, ["map:Deku:1"]);

  s.dt.switchTab("map");
  s.dt.openGraphKind("Enemy_Keese");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/graph");
  assert.deepEqual(s.bridge.kinds, ["Enemy_Keese"]);

  s.dt.openFlag("IsDead");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/flags");
  assert.deepEqual(s.calls.at(-1), ["flags", "open", "IsDead"]);

  s.dt.openGraph("map:Forest:2", {});
  assert.equal(s.dt.currentSub(), "graph", "openGraph leaves the Flags sub-tab");
  assert.deepEqual(s.bridge.groups, ["map:Deku:1", "map:Forest:2"]);

  s.dt.openData("groups", "Deku");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/groups");
  assert.deepEqual(s.calls.at(-1), ["groups", "open", "Deku"]);
  s.dt.openRomfs("groups", "Forest");
  assert.deepEqual(s.calls.at(-1), ["groups", "open", "Forest"]);
  s.dt.openRomfs("flags", "Boss");
  assert.deepEqual(s.calls.at(-1), ["flags", "open", "Boss"]);

  s.dt.openData("ui_manager");
  assert.equal(s.dt.currentTab(), "data");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.deepEqual(s.calls.at(-1), ["data", "open", "score_manager"]);
  s.dt.switchTab("map");
  s.dt.openScores();
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.deepEqual(s.calls.at(-1), ["data", "open", "score_manager"]);
  s.dt.switchTab("map");
  s.dt.switchTab("scores");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
});

function loadGroups() {
  const dom = makeDom();
  const ui = {};
  for (const [key, tag] of [["q", "input"], ["map", "select"], ["clear", "button"], ["status", "span"], ["sources", "span"], ["help-btn", "button"], ["help", "div"], ["chips", "div"], ["table", "div"]]) {
    ui[key] = dom.mkEl(tag, "rg-" + key);
  }
  const state = { tab: "romfs", sub: "groups", syncs: [], graphs: [], fetches: 0 };
  const win = {
    DevTools: {
      currentTab: () => state.tab,
      currentSub: () => state.sub,
      syncHash: push => state.syncs.push(!!push),
      openGraph: key => state.graphs.push(key)
    }
  };
  const payload = {
    sources: { mod: "testmod" },
    groups: [
      { map: "Deku", stem: "Room1Logic", enemies: "Deku Baba", actors: 4, in_gates: true, has_enemies: true, graph_key: "map:Deku:1" },
      { map: "Forest", stem: "EmptyGroup", enemies: "", actors: 2, in_gates: false, has_enemies: false, graph_key: "map:Forest:2" }
    ]
  };
  const sandbox = {
    document: dom.doc,
    window: win,
    URLSearchParams,
    fetch: async url => {
      assert.equal(url, "/api/tables/summary");
      state.fetches++;
      return { ok: true, status: 200, json: async () => payload };
    }
  };
  vm.createContext(sandbox);
  vm.runInContext(read("groups.js"), sandbox, { filename: "groups.js" });
  dom.doc.dispatch("DOMContentLoaded");
  return { dom, ui, state, studio: win.GroupsStudio };
}

test("groups.js renders the AiGroups table in the RomFS pane with scope, search, sort and hash state", async () => {
  const g = loadGroups();
  await Promise.all([g.studio.open(), g.studio.open()]);
  assert.equal(g.state.fetches, 1, "concurrent opens share one fetch");
  assert.equal(g.ui.status.textContent, "2 AiGroups");
  assert.match(textOf(g.ui.chips), /All \(2\).*Has Enemies \(1\).*In Gates \(1\)/);
  assert.match(textOf(g.ui.table), /Map.*Logic Module.*Enemies.*Actors.*In Gates.*Open in.*Room1Logic.*EmptyGroup/);
  assert.match(textOf(g.ui.sources), /romfs live.*mod: testmod/);
  assert.equal(g.studio.getHashParams(), "");

  await g.studio.applyHash(new URLSearchParams("tab=romfs&sub=groups&scope=enemies"));
  assert.equal(g.ui.status.textContent, "1 AiGroup");
  assert.equal(g.studio.getHashParams(), "scope=enemies");
  await g.studio.applyHash(new URLSearchParams("scope=in_gates&sort=actors&asc=0"));
  assert.equal(g.studio.getHashParams(), "scope=gates&sort=actors&asc=0");
  await g.studio.applyHash(new URLSearchParams("goal=bogus"));
  assert.equal(g.ui.status.textContent, "2 AiGroups");

  await g.studio.open("forest");
  assert.equal(g.ui.q.value, "forest");
  assert.equal(g.ui.status.textContent, "1 AiGroup");
  assert.equal(g.studio.getHashParams(), "q=forest");
  assert.doesNotMatch(textOf(g.ui.table), /Room1Logic/);

  g.ui.clear.click();
  assert.equal(g.ui.status.textContent, "2 AiGroups");
  const chips = g.ui.chips.children.filter(c => c.tagName === "BUTTON");
  chips[2].click();
  assert.equal(g.ui.status.textContent, "1 AiGroup");
  assert.equal(g.studio.getHashParams(), "scope=gates");
  assert.equal(g.state.syncs.at(-1), true);

  const firstRow = g.ui.table.children[0].children[1].children[0];
  const acts = firstRow.children.at(-1).children[0];
  assert.equal(acts.children[0].textContent, "Graph");
  acts.children[0].click();
  assert.deepEqual(g.state.graphs, ["map:Deku:1"]);

  g.ui["help-btn"].click();
  assert.equal(g.ui.help.hidden, false);
  assert.match(textOf(g.ui.help), /Reads from:.*AiGroups.*gates\.json.*Writes to: Read-only/);
  g.dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(g.ui.help.hidden, true);

  await g.studio.reload();
  assert.equal(g.state.fetches, 2);
  g.state.sub = "flags";
  const syncsBefore = g.state.syncs.length;
  await g.studio.reload();
  await g.studio.open();
  assert.equal(g.state.fetches, 3, "an inactive reload defers the fetch to the next open");
  assert.equal(g.state.syncs.length, syncsBefore, "hash sync stays off while another sub-tab is active");
});
