import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const modPath = path.resolve(here, "..", "editor_modes.js");

function makeDom() {
  const els = new Map();
  const mk = (id, value = "") => {
    const handlers = {};
    const classes = new Set();
    const attrs = {};
    const node = {
      id,
      value,
      className: "",
      style: { display: "none" },
      classList: {
        toggle(name, force) {
          if (force) classes.add(name);
          else classes.delete(name);
          node.className = Array.from(classes).join(" ");
        },
        contains(name) {
          return classes.has(name);
        },
      },
      setAttribute(k, v) {
        attrs[k] = String(v);
      },
      getAttribute(k) {
        return attrs[k];
      },
      addEventListener(ev, fn) {
        (handlers[ev] = handlers[ev] || []).push(fn);
      },
      dispatch(ev) {
        for (const fn of handlers[ev] || []) fn({ target: node });
      },
    };
    els.set(id, node);
    return node;
  };
  mk("edmode-wrap");
  mk("edmode-btn");
  mk("edmode-select", "bbox");
  return {
    els,
    document: {
      getElementById: id => els.get(id) || null,
    },
  };
}

function loadEditorModes(extra = {}) {
  const code = fs.readFileSync(modPath, "utf8");
  const dom = makeDom();
  const win = { LONGSHOT_MOD: true, ...(extra.window || {}) };
  const timers = [];
  const cleared = [];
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
    Error,
    Promise,
    HOSTED: false,
    S: { map: { name: "KokiriForest_Child" } },
    document: dom.document,
    window: win,
    setInterval(fn, ms) {
      const id = timers.length + 1;
      timers.push({ id, fn, ms });
      return id;
    },
    clearInterval(id) {
      cleared.push(id);
    },
    ...extra,
  };
  sandbox.window = win;
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "editor_modes.js" });
  return { ctx: sandbox, dom, timers, cleared, api: win.EditorModes };
}

test("editor_modes.js has zero unsafe DOM sinks and zero comments", () => {
  const src = fs.readFileSync(modPath, "utf8");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "eval(", "//", "/*"]) {
    assert.ok(!src.includes(bad), "forbidden token in editor_modes.js: " + bad);
  }
});

test("safety invariant: never POSTs while OFF and sends clear then off on toggle-off and map change", async () => {
  const calls = [];
  const { api, dom, cleared } = loadEditorModes({
    post: async (url, body) => {
      calls.push({ url, body: JSON.parse(JSON.stringify(body)) });
      return { ok: true };
    },
  });

  assert.equal(api.isOn(), false);
  assert.equal(api.getMode(), "bbox");
  assert.equal(dom.els.get("edmode-wrap").style.display, "none");
  const noAdapterRes = await api.toggle(true);
  assert.equal(noAdapterRes.ok, false);
  assert.equal(api.isOn(), false);

  await api.syncNow();
  await api.clear();
  await api.setMode("static");
  await api.onMapChange("ForestTemple");
  await api.toggle(false);
  await api.pollOnce();
  assert.equal(calls.length, 0);
  assert.equal(api.getMode(), "static");
  assert.equal(dom.els.get("edmode-select").value, "static");

  api.register("gs", {
    getSpots: () => [{ id: "gs-1", kind: "gs", actor: "Enemy_Skulltula_Gold", pos: [1, 2, 3], rot: [0, 90, 0] }],
    onGameEvent: () => {},
  });
  assert.equal(dom.els.get("edmode-wrap").style.display, "inline-flex");
  await api.toggle(true);
  assert.equal(api.isOn(), true);
  assert.equal(dom.els.get("edmode-btn").classList.contains("on"), true);
  assert.deepEqual(calls.map(c => c.body.op), ["on", "set"]);
  assert.equal(calls[1].body.resetEvents, true);

  calls.length = 0;
  await api.toggle(false);
  assert.equal(api.isOn(), false);
  assert.equal(dom.els.get("edmode-btn").classList.contains("on"), false);
  assert.deepEqual(calls.map(c => c.body.op), ["clear", "off"]);
  assert.ok(cleared.length >= 1);

  calls.length = 0;
  await api.toggle(true);
  calls.length = 0;
  await api.onMapChange("HyruleField_Child");
  assert.equal(api.isOn(), false);
  assert.deepEqual(calls.map(c => c.body.op), ["clear", "off"]);
});

test("hidden and unavailable when HOSTED or LONGSHOT_MOD is false", async () => {
  const calls = [];
  const hosted = loadEditorModes({
    HOSTED: true,
    post: async (url, body) => {
      calls.push({ url, body });
      return { ok: true };
    },
  });
  assert.equal(hosted.dom.els.get("edmode-wrap").style.display, "none");
  assert.equal(hosted.dom.els.get("edmode-btn").style.display, "none");
  const r1 = await hosted.api.toggle(true);
  assert.equal(r1.ok, false);
  assert.equal(hosted.api.isOn(), false);
  assert.equal(calls.length, 0);

  const noMod = loadEditorModes({
    window: { LONGSHOT_MOD: false },
    post: async (url, body) => {
      calls.push({ url, body });
      return { ok: true };
    },
  });
  assert.equal(noMod.dom.els.get("edmode-wrap").style.display, "none");
  const r2 = await noMod.api.toggle(true);
  assert.equal(r2.ok, false);
  assert.equal(noMod.api.isOn(), false);
  assert.equal(calls.length, 0);
});

test("mode switching bbox/static/actor includes companions payload", async () => {
  const calls = [];
  const { api } = loadEditorModes({
    post: async (url, body) => {
      calls.push({ url, body: JSON.parse(JSON.stringify(body)) });
      return { ok: true };
    },
  });

  api.register("gs", {
    getSpots: () => [
      {
        id: "kf-crate-1",
        kind: "gs",
        actor: "Enemy_Skulltula_Gold",
        pos: [10, 2.5, -4],
        rot: [0, 180, 0],
        companions: [
          { actor: "Obj_BrokenBox_A_01", pos: [10, 2, -4], rot: [0, 0, 0] },
          { actor: "Obj_Tree_A_01", pos: [12, 0, -4], rot: [0, 45, 0] },
          { actor: "Obj_BrokenRock_A_01", pos: [8, 0, -4], rot: [0, 0, 0] },
          { actor: "Obj_BrokenRock_A_02", pos: [6, 0, -4], rot: [0, 90, 0] },
        ],
      },
    ],
    onGameEvent: () => {},
  });

  await api.toggle(true);
  await api.setMode("static");
  await api.setMode("actor");

  const setCalls = calls.filter(c => c.body.op === "set");
  assert.deepEqual(setCalls.map(c => c.body.mode), ["bbox", "static", "actor"]);
  assert.equal(setCalls[0].body.resetEvents, true);
  assert.equal(setCalls[1].body.resetEvents, undefined);
  assert.equal(setCalls[2].body.resetEvents, undefined);
  const last = setCalls[2].body;
  assert.equal(last.map, "KokiriForest_Child");
  assert.equal(last.spots.length, 1);
  assert.equal(last.spots[0].actor, "Enemy_Skulltula_Gold");
  assert.deepEqual(
    last.spots[0].companions.map(c => c.actor),
    ["Obj_BrokenBox_A_01", "Obj_Tree_A_01", "Obj_BrokenRock_A_01", "Obj_BrokenRock_A_02"]
  );
});

test("serialized Map->Game sync coalesces concurrent updates (newest wins)", async () => {
  let inFlight = 0;
  let maxInFlight = 0;
  let version = 1;
  let deferSet = false;
  const sent = [];
  const resolvers = [];

  const { api } = loadEditorModes({
    post: async (_url, body) => {
      if (body.op === "on" || !deferSet) return { ok: true };
      inFlight += 1;
      if (inFlight > maxInFlight) maxInFlight = inFlight;
      sent.push(JSON.parse(JSON.stringify(body)));
      return new Promise(resolve => {
        resolvers.push(() => {
          inFlight -= 1;
          resolve({ ok: true });
        });
      });
    },
  });

  api.register("enemies", {
    getSpots: () => [{ id: "e-" + version, kind: "enemies", actor: "Enemy_Keese", pos: [version, 0, 0], rot: [0, 0, 0] }],
    onGameEvent: () => {},
  });

  await api.toggle(true);
  deferSet = true;
  sent.length = 0;
  inFlight = 0;
  maxInFlight = 0;

  version = 2;
  const p1 = api.syncNow();
  version = 3;
  const p2 = api.syncNow();
  version = 4;
  const p3 = api.syncNow();

  assert.equal(maxInFlight, 1);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].spots[0].id, "e-2");

  resolvers.shift()();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(maxInFlight, 1);
  assert.equal(sent.length, 2);
  assert.equal(sent[1].spots[0].id, "e-4");

  resolvers.shift()();
  await Promise.all([p1, p2, p3]);
  assert.equal(maxInFlight, 1);
  assert.equal(sent.length, 2);
});

test("Game->Map events poll dispatches to registered adapters across all 4 kinds", async () => {
  const received = { enemies: [], gates: [], gs: [], silver: [] };
  const eventCalls = [];
  const { api } = loadEditorModes({
    post: async (_url, body) => {
      if (body.op === "events") {
        eventCalls.push(body.since);
        if (body.since === 0) {
          return {
            ok: true,
            events: [
              { seq: 1, kind: "enemies", id: "e1", pos: [1, 2, 3], rot: [0, 10, 0] },
              { seq: 2, kind: "gates", id: "g1", pos: [4, 5, 6], rot: [0, 20, 0] },
              { seq: 3, kind: "gs", id: "gs1", pos: [7, 8, 9], rot: [0, 30, 0] },
              { seq: 4, kind: "silver", id: "sr1", pos: [10, 11, 12], rot: [0, 40, 0] },
              { seq: 5, id: "active-fallback", pos: [13, 14, 15], rot: [0, 50, 0] },
            ],
          };
        }
        return { ok: true, events: [] };
      }
      return { ok: true };
    },
  });

  for (const kind of ["enemies", "gates", "gs", "silver"]) {
    api.register(kind, {
      getSpots: () => [],
      onGameEvent: ev => received[kind].push(ev),
    });
  }
  await api.setActiveKind("gs");
  assert.equal(api.getActiveKind(), "gs");

  await api.toggle(true);
  await api.pollOnce();
  await api.pollOnce();

  assert.deepEqual(eventCalls, [0, 6]);
  assert.equal(received.enemies.length, 1);
  assert.equal(received.gates.length, 1);
  assert.equal(received.gs.length, 2);
  assert.equal(received.silver.length, 1);
  assert.equal(received.gs[1].id, "active-fallback");
});

test("toggle(true) sends best-effort clear and off when initial sync fails after on", async () => {
  const ops = [];
  const { api, dom } = loadEditorModes({
    post: async (_url, body) => {
      ops.push(body.op);
      if (body.op === "set") throw new Error("sync boom");
      return { ok: true };
    },
  });

  api.register("gs", {
    getSpots: () => [{ id: "gs-1", kind: "gs", actor: "Enemy_Skulltula_Gold", pos: [1, 2, 3], rot: [0, 0, 0] }],
    onGameEvent: () => {},
  });

  await assert.rejects(() => api.toggle(true), /sync boom/);
  assert.equal(api.isOn(), false);
  assert.equal(dom.els.get("edmode-btn").classList.contains("on"), false);
  assert.deepEqual(ops, ["on", "set", "clear", "off"]);
});

test("toggle(false) during in-flight toggle(true) waits and sends on, set, clear, off in order", async () => {
  const ops = [];
  let releaseOn = null;
  const { api } = loadEditorModes({
    post: async (_url, body) => {
      ops.push(body.op);
      if (body.op === "on") {
        return new Promise(resolve => {
          releaseOn = () => resolve({ ok: true });
        });
      }
      return { ok: true };
    },
  });

  api.register("gs", {
    getSpots: () => [{ id: "gs-1", kind: "gs", actor: "Enemy_Skulltula_Gold", pos: [1, 2, 3], rot: [0, 0, 0] }],
    onGameEvent: () => {},
  });

  const pOn = api.toggle(true);
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(ops, ["on"]);

  const pOff = api.toggle(false);
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(ops, ["on"]);

  releaseOn();
  await Promise.all([pOn, pOff]);
  assert.deepEqual(ops, ["on", "set", "clear", "off"]);
  assert.equal(api.isOn(), false);
});
