import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const silverPath = path.resolve(here, "..", "silver.js");

function loadSilver(extra) {
  const code = fs.readFileSync(silverPath, "utf8");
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
    BigInt,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    ...(extra || {})
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "silver.js" });
  sandbox.SV = vm.runInContext("SV", sandbox);
  sandbox.svAnyDirty = vm.runInContext("svAnyDirty", sandbox);
  return sandbox;
}

function baseRec(over) {
  return {
    map: "KokiriForest_Child",
    room: null,
    label: "Test Room",
    target: { kind: "chest", chest_hash: "16757992849254467386" },
    spots: [
      [0, 0, 0],
      [10, 0, 0],
      [20, 0, 0],
      [30, 0, 0]
    ],
    timed: false,
    seconds: 60,
    switch: null,
    shuffle: false,
    enabled: true,
    notes: {},
    ...(over || {})
  };
}

test("svApply appends spot on L when fewer than 5 spots without mutating input", () => {
  const ctx = loadSilver();
  const rec = baseRec();
  const res = ctx.svApply(rec, { seq: 1, button: "L", pos: [40.1234, 5.5, -12.25], yaw: 1.2, map: "KokiriForest_Child" });
  assert.equal(res.changed, true);
  assert.equal(res.warn, "");
  assert.equal(res.spotIndex, 4);
  assert.equal(rec.spots.length, 4);
  assert.equal(res.rec.spots.length, 5);
  assert.deepEqual(Array.from(res.rec.spots[4]), [40.123, 5.5, -12.25]);
});

test("svApply replaces nearest spot on L when 5 spots exist using 3D distance incl y and lowest index on tie", () => {
  const ctx = loadSilver();
  const rec = baseRec({
    spots: [
      [0, 20, 0],
      [2, 0, 0],
      [20, 0, 0],
      [30, 0, 0],
      [40, 0, 0]
    ]
  });
  const res = ctx.svApply(rec, { seq: 2, button: "L", pos: [0, 0, 0], map: "KokiriForest_Child" });
  assert.equal(res.changed, true);
  assert.equal(res.spotIndex, 1);
  assert.deepEqual(Array.from(res.rec.spots[0]), [0, 20, 0]);
  assert.deepEqual(Array.from(res.rec.spots[1]), [0, 0, 0]);

  const tieRec = baseRec({
    spots: [
      [0, 0, 0],
      [10, 0, 0],
      [20, 0, 0],
      [30, 0, 0],
      [40, 0, 0]
    ]
  });
  const tieRes = ctx.svApply(tieRec, { seq: 3, button: "L", pos: [5, 0, 0], map: "KokiriForest_Child" });
  assert.equal(tieRes.changed, true);
  assert.equal(tieRes.spotIndex, 0);
  assert.deepEqual(Array.from(tieRes.rec.spots[0]), [5, 0, 0]);
  assert.deepEqual(Array.from(tieRes.rec.spots[1]), [10, 0, 0]);
});

test("svApply handles R bumper switch placement according to timed flag", () => {
  const ctx = loadSilver();
  const untimed = baseRec({ timed: false, switch: null });
  const r1 = ctx.svApply(untimed, { seq: 4, button: "R", pos: [1, 2, 3], yaw: 90, map: "KokiriForest_Child" });
  assert.equal(r1.changed, false);
  assert.equal(r1.warn, "turn on Timed first");
  assert.equal(r1.rec.switch, null);

  const timed = baseRec({ timed: true, switch: null });
  const r2 = ctx.svApply(timed, { seq: 5, button: "R", pos: [1.5, 2.25, 3.75], yaw: -45.125, map: "KokiriForest_Child" });
  assert.equal(r2.changed, true);
  assert.equal(r2.warn, "");
  assert.deepEqual(Array.from(r2.rec.switch.pos), [1.5, 2.25, 3.75]);
  assert.equal(r2.rec.switch.yaw, -0.78758);

  const r180 = ctx.svApply(timed, { seq: 6, button: "R", pos: [1, 2, 3], yaw: 180, map: "KokiriForest_Child" });
  assert.equal(r180.changed, true);
  assert.ok(Math.abs(r180.rec.switch.yaw - Math.PI) < 1e-6);

  const r45 = ctx.svApply(timed, { seq: 7, button: "R", pos: [1, 2, 3], yaw: -45.1, map: "KokiriForest_Child" });
  assert.equal(r45.changed, true);
  assert.equal(Math.round(r45.rec.switch.yaw * 1000) / 1000, -0.787);

  const r3 = ctx.svApply(timed, { seq: 8, button: "R", pos: [4, 5, 6], yaw: null, map: "KokiriForest_Child" });
  assert.equal(r3.changed, true);
  assert.deepEqual(JSON.parse(JSON.stringify(r3.rec.switch)), { pos: [4, 5, 6], yaw: 0 });
});

test("svGameSetPayload converts switch.yaw from radians to degrees and honors resetEvents", () => {
  const ctx = loadSilver();
  const piPayload = ctx.svGameSetPayload(baseRec({
    timed: true,
    switch: { pos: [1, 2, 3], yaw: Math.PI }
  }), false);
  assert.equal(piPayload.op, "set");
  assert.deepEqual(JSON.parse(JSON.stringify(piPayload.switch)), { pos: [1, 2, 3], yaw: 180 });
  assert.equal("reset_events" in piPayload, false);

  const negPayload = ctx.svGameSetPayload(baseRec({
    timed: true,
    switch: { pos: [1, 2, 3], yaw: -0.787143 }
  }), true);
  assert.deepEqual(JSON.parse(JSON.stringify(negPayload.switch)), { pos: [1, 2, 3], yaw: -45.1 });
  assert.equal(negPayload.reset_events, true);

  const zeroPayload = ctx.svGameSetPayload(baseRec({
    timed: true,
    switch: { pos: [1, 2, 3], yaw: -0 }
  }), false);
  assert.equal(Object.is(zeroPayload.switch.yaw, 0), true);

  const untimedPayload = ctx.svGameSetPayload(baseRec({
    timed: false,
    switch: { pos: [1, 2, 3], yaw: 1.5 }
  }), false);
  assert.equal(untimedPayload.switch, null);
});

test("svApply ignores pos null and wrong map family while allowing matching age variant", () => {
  const ctx = loadSilver();
  const rec = baseRec();
  const rNull = ctx.svApply(rec, { seq: 7, button: "L", pos: null, why: "no player state", map: "KokiriForest_Child" });
  assert.equal(rNull.changed, false);
  assert.match(rNull.warn, /no player state/);
  assert.equal(rNull.rec.spots.length, 4);

  const rWrong = ctx.svApply(rec, { seq: 8, button: "L", pos: [1, 2, 3], map: "ForestTemple" });
  assert.equal(rWrong.changed, false);
  assert.match(rWrong.warn, /ForestTemple/);
  assert.equal(rWrong.rec.spots.length, 4);

  const rSibling = ctx.svApply(rec, { seq: 9, button: "L", pos: [1, 2, 3], map: "KokiriForest_Adult" });
  assert.equal(rSibling.changed, true);
  assert.equal(rSibling.rec.spots.length, 5);
});

test("svSavePayload builds create and update payloads for POST /api/silver-rooms", () => {
  const ctx = loadSilver();
  const spots = [[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12], [13, 14, 15]];
  const createPayload = ctx.svSavePayload({
    isNew: true,
    version: "v0",
    key: "KokiriForest_Child/sword_chest",
    rec: baseRec({
      spots,
      timed: false,
      switch: { pos: [9, 9, 9], yaw: 12 },
      shuffle: true,
      enabled: true
    })
  });
  assert.equal(createPayload.op, "create");
  assert.equal(createPayload.version, "v0");
  assert.equal(createPayload.key, "KokiriForest_Child/sword_chest");
  assert.equal("rev" in createPayload, false);
  assert.equal(createPayload.record.map, "KokiriForest_Child");
  assert.equal(createPayload.record.target.chest_hash, "16757992849254467386");
  assert.equal(createPayload.record.switch, null);
  assert.equal(createPayload.record.spots.length, 5);
  assert.equal(createPayload.record.seconds, 60);
  assert.equal(createPayload.record.shuffle, true);
  assert.equal(createPayload.record.enabled, true);

  const updatePayload = ctx.svSavePayload({
    isNew: false,
    version: "v1",
    rev: "r1",
    key: "BottomOfTheWell/beamos_door",
    rec: baseRec({
      id: 2,
      map: "BottomOfTheWell",
      room: 6,
      label: "Bottom of the Well Beamos Room",
      target: { kind: "gate", gate_id: "BottomOfTheWell/Door_Beamos", shutter_hash: "7911116756657126665", lock: "LockMinusZ" },
      spots,
      timed: true,
      seconds: 45,
      switch: { pos: [28.6, 100, -36.1], yaw: 0 },
      shuffle: false,
      enabled: true,
      notes: { note: "kept" }
    })
  });
  assert.equal(updatePayload.op, "update");
  assert.equal(updatePayload.version, "v1");
  assert.equal(updatePayload.rev, "r1");
  assert.equal(updatePayload.key, "BottomOfTheWell/beamos_door");
  assert.equal("id" in updatePayload.record, false);
  assert.equal("map" in updatePayload.record, false);
  assert.equal(updatePayload.record.room, 6);
  assert.equal(updatePayload.record.target.kind, "gate");
  assert.equal(updatePayload.record.target.shutter_hash, "7911116756657126665");
  assert.deepEqual(JSON.parse(JSON.stringify(updatePayload.record.switch)), { pos: [28.6, 100, -36.1], yaw: 0 });
  assert.deepEqual(JSON.parse(JSON.stringify(updatePayload.record.notes)), { note: "kept" });
});

test("svRoomFromGate, svRoomFromChest, and svFormatErr follow schema defaults and error formatting", () => {
  const ctx = loadSilver();
  const existing = {
    "KokiriForest_Child/gate_06": { label: "  Deku Path  " }
  };
  const gDraft = ctx.svRoomFromGate("KokiriForest_Child", "extra/gate_06", { room: null, barrier: { name: "Deku Path" } }, existing);
  assert.equal(gDraft.key, "KokiriForest_Child/gate_06_2");
  assert.equal(gDraft.rec.label, "Deku Path 2");
  assert.equal(gDraft.rec.timed, false);
  assert.equal(gDraft.rec.seconds, 60);
  assert.equal(gDraft.rec.shuffle, false);
  assert.equal(gDraft.rec.enabled, true);
  assert.deepEqual(JSON.parse(JSON.stringify(gDraft.rec.spots)), []);
  assert.deepEqual(JSON.parse(JSON.stringify(gDraft.rec.target)), { kind: "gate", gate_id: "extra/gate_06" });

  const cDraft = ctx.svRoomFromChest("KokiriForest_Child", { hash: "16757992849254467386", gyaml: "Obj_TBox_A_01", room: 3 }, existing, "");
  assert.match(cDraft.key, /^KokiriForest_Child\/[A-Za-z0-9_]+$/);
  assert.equal(cDraft.rec.room, 3);
  assert.equal(cDraft.rec.target.kind, "chest");
  assert.equal(cDraft.rec.target.chest_hash, "16757992849254467386");

  const err422 = ctx.svFormatErr(422, { error: "silver rooms file is invalid: bad syntax" });
  assert.equal(err422, "silver rooms file is invalid: bad syntax");
  const err409 = ctx.svFormatErr(409, { error: "silver room changed on disk" });
  assert.match(err409, /Reload/i);
});

test("svSyncGame serializes overlapping wireframe updates so newest state wins", async () => {
  const sent = [];
  let releaseFirst = null;
  const ctx = loadSilver({
    $: () => null,
    touch: () => {},
    document: { body: { dataset: { tab: "map" } } },
    fetch: async (_url, opts) => {
      const body = JSON.parse(opts.body);
      sent.push(body);
      if (sent.length === 1) {
        await new Promise(resolve => { releaseFirst = resolve; });
      }
      return { ok: true, status: 200, async json() { return { ok: true }; } };
    }
  });
  ctx.SV.editing = true;
  ctx.SV.rec = baseRec({ spots: [[1, 0, 0]] });
  const p1 = ctx.svSyncGame();
  ctx.SV.rec.spots[0] = [12.5, 0, 0];
  const p2 = ctx.svSyncGame();
  assert.equal(sent.length, 1);
  assert.deepEqual(JSON.parse(JSON.stringify(sent[0].spots)), [[1, 0, 0]]);
  releaseFirst();
  await Promise.all([p1, p2]);
  assert.equal(sent.length, 2);
  assert.deepEqual(JSON.parse(JSON.stringify(sent[1].spots)), [[12.5, 0, 0]]);
});

test("svPoll survives transient warp-busy 409 and svOnMapChange/svClose clean up and preserve drafts", async () => {
  const calls = [];
  const ctx = loadSilver({
    $: () => null,
    touch: () => {},
    toast: () => {},
    document: { body: { dataset: { tab: "map" } } },
    S: { map: { name: "KokiriForest_Child" } },
    fetch: async (url, opts) => {
      if (url.startsWith("/api/silver-rooms")) {
        return { ok: true, status: 200, async json() { return { version: "v1", silver_rooms: {}, revs: {}, next_id: 1 }; } };
      }
      if (url.startsWith("/api/silver/targets")) {
        return { ok: true, status: 200, async json() { return { map: "KokiriForest_Child", gates: {}, chests: [], game_open: false }; } };
      }
      const body = JSON.parse(opts.body);
      calls.push(body);
      if (body.op === "events") {
        return { ok: false, status: 409, async json() { return { error: "a warp is already running" }; } };
      }
      return { ok: true, status: 200, async json() { return { ok: true }; } };
    }
  });
  ctx.SV.open = true;
  ctx.SV.mapName = "KokiriForest_Child";
  ctx.SV.editing = true;
  ctx.SV.isNew = true;
  ctx.SV.key = "KokiriForest_Child/draft_1";
  ctx.SV.rec = baseRec({ spots: [[5, 6, 7]] });
  ctx.SV.base = "";
  await ctx.svPoll();
  assert.equal(ctx.SV.editing, true);
  assert.match(ctx.SV.said.text, /waiting for game/i);
  if (ctx.SV.timer) ctx.clearTimeout(ctx.SV.timer);

  ctx.svOnMapChange("");
  assert.equal(ctx.SV.editing, false);
  assert.equal(calls.some(c => c.op === "off"), true);
  assert.equal(ctx.SV.rec, null);
  assert.equal(ctx.svAnyDirty(), true);

  await ctx.svLoad(false);
  assert.equal(ctx.SV.key, "KokiriForest_Child/draft_1");
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.SV.rec.spots)), [[5, 6, 7]]);
  assert.match(ctx.SV.said.text, /Restored unsaved draft/);

  ctx.SV.editing = true;
  const offBefore = calls.filter(c => c.op === "off").length;
  ctx.svClose();
  assert.equal(ctx.SV.open, false);
  assert.equal(ctx.SV.editing, false);
  assert.equal(calls.filter(c => c.op === "off").length, offBefore + 1);
});

test("svSelectRoom, svNewFromGate, and svNewFromChest serialize live sync, reset events, and surface errors", async () => {
  const sent = [];
  let releaseFirst = null;
  let nextReply = { ok: true, next: 9, lost: 2 };
  let nextStatus = 200;
  const ctx = loadSilver({
    $: () => null,
    touch: () => {},
    document: { body: { dataset: { tab: "map" } } },
    S: { map: { name: "KokiriForest_Child" } },
    fetch: async (_url, opts) => {
      const body = JSON.parse(opts.body);
      sent.push(body);
      if (sent.length === 1) {
        await new Promise(resolve => { releaseFirst = resolve; });
      }
      return { ok: nextStatus >= 200 && nextStatus < 300, status: nextStatus, async json() { return nextReply; } };
    }
  });
  ctx.SV.editing = true;
  ctx.SV.rooms = {
    "KokiriForest_Child/room_a": baseRec({ label: "Room A", spots: [[1, 0, 0]] }),
    "KokiriForest_Child/room_b": baseRec({ label: "Room B", spots: [[9, 8, 7]], timed: true, switch: { pos: [2, 3, 4], yaw: Math.PI } })
  };
  ctx.SV.revs = { "KokiriForest_Child/room_a": "ra", "KokiriForest_Child/room_b": "rb" };
  ctx.SV.rec = baseRec({ spots: [[1, 0, 0]] });

  const p1 = ctx.svSyncGame();
  const pSelect = ctx.svSelectRoom("KokiriForest_Child/room_b", false);
  assert.equal(sent.length, 1);
  releaseFirst();
  await Promise.all([p1, pSelect]);
  assert.equal(sent.length, 2);
  assert.equal(sent[1].reset_events, true);
  assert.deepEqual(JSON.parse(JSON.stringify(sent[1].spots)), [[9, 8, 7]]);
  assert.deepEqual(JSON.parse(JSON.stringify(sent[1].switch)), { pos: [2, 3, 4], yaw: 180 });
  assert.equal(ctx.SV.since, 8);
  assert.equal(ctx.SV.lastLost, 2);

  nextReply = { ok: true, next: 4, lost: 1 };
  await ctx.svNewFromGate("extra/gate_01", { room: 2, barrier: { name: "Forest Gate" } });
  assert.equal(sent.length, 3);
  assert.equal(sent[2].reset_events, true);
  assert.equal(ctx.SV.since, 3);
  assert.equal(ctx.SV.lastLost, 1);

  nextStatus = 502;
  nextReply = { error: "silver command failed" };
  await ctx.svNewFromChest({ hash: "16757992849254467386", gyaml: "Obj_TBox_A_01", room: 3 });
  assert.equal(sent.length, 4);
  assert.equal(sent[3].reset_events, true);
  assert.equal(ctx.SV.said.bad, true);
  assert.match(ctx.SV.said.text, /Wireframe sync failed: silver command failed/);
  assert.equal(ctx.SV.editing, true);

  nextStatus = 409;
  nextReply = { error: "a warp is already running" };
  await ctx.svSelectRoom("KokiriForest_Child/room_a", false);
  assert.equal(ctx.SV.said.bad, false);
  assert.match(ctx.SV.said.text, /waiting to sync wireframe/);
  assert.equal(ctx.SV.editing, true);

  nextStatus = 409;
  nextReply = { error: "the game is in ForestTemple" };
  await ctx.svNewFromGate("extra/gate_01", { room: 2, barrier: { name: "Forest Gate" } });
  assert.equal(ctx.SV.said.bad, true);
  assert.match(ctx.SV.said.text, /Wireframe sync failed:/);
  assert.equal(ctx.SV.editing, false);
});

test("svInspector renders yaw (rad) label for switch yaw input", () => {
  const texts = [];
  const mkEl = (tag, props, ...kids) => {
    const node = {
      tagName: tag.toUpperCase(),
      dataset: {},
      style: {},
      classList: { toggle: () => {} },
      addEventListener: () => {},
      append: (...args) => {
        for (const a of args) {
          if (a && typeof a === "object" && typeof a.textContent === "string") texts.push(a.textContent);
        }
      },
      ...(props || {})
    };
    if (typeof node.textContent === "string") texts.push(node.textContent);
    for (const k of kids) {
      if (k && typeof k === "object" && typeof k.textContent === "string") texts.push(k.textContent);
    }
    return node;
  };
  const ctx = loadSilver({
    $: () => null,
    el: mkEl,
    touch: () => {}
  });
  ctx.SV.rec = baseRec({ timed: true, switch: { pos: [1, 2, 3], yaw: -0.787 } });
  const box = mkEl("div", {});
  ctx.svInspector(box);
  assert.equal(texts.includes("yaw (rad)"), true);
});

test("svBadge returns empty string before map load and room count once loaded", () => {
  const badge = {
    textContent: "old",
    className: "",
    classList: {
      toggle(cls, force) {
        const set = new Set(String(badge.className || "").split(/\s+/).filter(Boolean));
        const next = force === undefined ? !set.has(cls) : !!force;
        if (next) set.add(cls); else set.delete(cls);
        badge.className = Array.from(set).join(" ");
      }
    }
  };
  const ctx = loadSilver({
    $: id => (id === "sv-badge" ? badge : null)
  });

  ctx.SV.mapName = "";
  ctx.SV.rooms = {};
  ctx.SV.editing = false;
  ctx.svBadge();
  assert.equal(badge.textContent, "");
  assert.equal(badge.className, "");

  ctx.SV.mapName = "KokiriForest_Child";
  ctx.SV.rooms = {
    "KokiriForest_Child/a": baseRec(),
    "KokiriForest_Child/b": baseRec()
  };
  ctx.svBadge();
  assert.equal(badge.textContent, "2");

  ctx.SV.editing = true;
  ctx.svBadge();
  assert.equal(badge.textContent, "EDIT");
  assert.equal(badge.className, "live");
});

test("svHeader toggles #sv-help with Sources Reads/Writes text", () => {
  const byId = new Map();
  const mkNode = (tag, props, ...kids) => {
    const listeners = {};
    let ownText = "";
    const node = {
      tagName: String(tag).toUpperCase(),
      id: "",
      className: "",
      title: "",
      type: "",
      value: "",
      scrollTop: 0,
      children: [],
      dataset: {},
      style: {},
      classList: {
        toggle(cls, force) {
          const set = new Set(String(node.className || "").split(/\s+/).filter(Boolean));
          const next = force === undefined ? !set.has(cls) : !!force;
          if (next) set.add(cls); else set.delete(cls);
          node.className = Array.from(set).join(" ");
        }
      },
      addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
      click() { for (const fn of listeners.click || []) fn({ target: node }); },
      contains() { return false; },
      append(...args) {
        for (const a of args) {
          if (a !== null && a !== undefined && a !== false) node.children.push(a);
        }
      },
      replaceChildren(...args) {
        for (const c of node.children) removeIds(c);
        node.children = [];
        ownText = "";
        node.append(...args);
      }
    };
    const removeIds = cur => {
      if (!cur || typeof cur !== "object") return;
      if (cur.id && byId.get(cur.id) === cur) byId.delete(cur.id);
      for (const ch of cur.children || []) removeIds(ch);
    };
    Object.defineProperty(node, "textContent", {
      enumerable: true,
      get() {
        return node.children.length
          ? ownText + node.children.map(c => (typeof c === "string" ? c : c.textContent || "")).join("")
          : ownText;
      },
      set(v) {
        for (const c of node.children) removeIds(c);
        node.children = [];
        ownText = v === null || v === undefined ? "" : String(v);
      }
    });
    if (props) Object.assign(node, props);
    if (node.id) byId.set(node.id, node);
    if (kids.length) node.append(...kids);
    return node;
  };
  mkNode("button", { id: "sv-btn" });
  mkNode("span", { id: "sv-badge" });
  const panel = mkNode("div", { id: "sv-panel" });

  const ctx = loadSilver({
    $: id => byId.get(id) || null,
    el: mkNode,
    document: { activeElement: null, body: { dataset: { tab: "map" } } }
  });

  ctx.SV.open = true;
  ctx.SV.mapName = "";
  ctx.svShow();

  let helpBtn = byId.get("sv-help-btn");
  assert.ok(helpBtn);
  assert.equal(helpBtn.textContent, "?");
  assert.equal(helpBtn.className, "gs-help-btn");
  assert.equal(
    helpBtn.title,
    "Reads from: RomFS, <longshot_mod>/data/{silver_rupee_rooms,gates}.json (+ live Longshot via ls4ctl.py); Writes to: <longshot_mod>/data/{silver_rupee_rooms,gates}.json"
  );
  assert.equal(byId.get("sv-help"), undefined);

  helpBtn.click();
  assert.equal(ctx.SV.helpOpen, true);
  helpBtn = byId.get("sv-help-btn");
  const helpBox = byId.get("sv-help");
  assert.ok(helpBox);
  assert.equal(helpBox.className, "gs-help");
  assert.equal(helpBtn.className.split(/\s+/).includes("on"), true);
  assert.equal(helpBox.children[0].tagName, "H4");
  assert.equal(helpBox.children[0].textContent, "Sources");
  assert.match(helpBox.textContent, /Reads from: RomFS, <longshot_mod>\/data\/\{silver_rupee_rooms,gates\}\.json \(\+ live Longshot via ls4ctl\.py\)/);
  assert.match(helpBox.textContent, /Writes to: <longshot_mod>\/data\/\{silver_rupee_rooms,gates\}\.json/);

  helpBtn.click();
  assert.equal(ctx.SV.helpOpen, false);
  helpBtn = byId.get("sv-help-btn");
  assert.equal(helpBtn.className, "gs-help-btn");
  assert.equal(byId.get("sv-help"), undefined);
  assert.equal(panel.children.some(c => c && c.id === "sv-help"), false);
});

function createStudioDom() {
  const winListeners = new Map();
  const docListeners = new Map();
  let root = null;
  let activeEl = null;

  function addReg(reg, type, fn, cap) {
    if (!reg.has(type)) reg.set(type, []);
    reg.get(type).push({ fn, cap: !!cap });
  }

  function fireReg(reg, ev) {
    for (const item of (reg.get(ev.type) || []).slice()) {
      if (ev._stopImm) break;
      item.fn(ev);
    }
  }

  function makeEvent(init) {
    const ev = {
      type: "",
      button: 0,
      clientX: 0,
      clientY: 0,
      shiftKey: false,
      ctrlKey: false,
      metaKey: false,
      altKey: false,
      key: "",
      pointerId: 1,
      repeat: false,
      defaultPrevented: false,
      _stop: false,
      _stopImm: false,
      preventDefault() { ev.defaultPrevented = true; },
      stopPropagation() { ev._stop = true; },
      stopImmediatePropagation() { ev._stopImm = true; ev._stop = true; },
      ...(init || {}),
    };
    return ev;
  }

  function mkEl(tag, props, ...kids) {
    const listeners = [];
    const styleObj = {};
    let text = "";
    const node = {
      tagName: String(tag).toUpperCase(),
      id: "",
      className: "",
      value: "",
      checked: false,
      disabled: false,
      hidden: false,
      open: false,
      title: "",
      type: "",
      placeholder: "",
      size: 0,
      width: 800,
      height: 600,
      scrollTop: 0,
      parentNode: null,
      children: [],
      dataset: {},
      attrs: {},
      classList: {
        toggle(cls, force) {
          const set = new Set(String(node.className || "").split(/\s+/).filter(Boolean));
          const next = force === undefined ? !set.has(cls) : !!force;
          if (next) set.add(cls); else set.delete(cls);
          node.className = Array.from(set).join(" ");
        },
        add(...cs) { for (const c of cs) node.classList.toggle(c, true); },
        remove(...cs) { for (const c of cs) node.classList.toggle(c, false); },
        contains(c) { return String(node.className || "").split(/\s+/).includes(c); },
      },
      setAttribute(k, v) { node.attrs[k] = String(v); },
      getAttribute(k) { return node.attrs[k]; },
      setPointerCapture() {},
      focus() { activeEl = node; },
      blur() { if (activeEl === node) activeEl = root; },
      getBoundingClientRect() { return { left: 0, top: 0, width: node.width || 800, height: node.height || 600 }; },
      addEventListener(type, fn, cap) { listeners.push({ type, fn, cap: !!cap }); },
      dispatchEvent(init) {
        const ev = makeEvent({ target: node, ...(init || {}) });
        for (const l of listeners.slice()) {
          if (l.type === ev.type && l.cap) {
            l.fn(ev);
            if (ev._stopImm) return !ev.defaultPrevented;
          }
        }
        if (!ev._stop) {
          for (const l of listeners.slice()) {
            if (l.type === ev.type && !l.cap) {
              l.fn(ev);
              if (ev._stopImm) return !ev.defaultPrevented;
            }
          }
        }
        return !ev.defaultPrevented;
      },
      click() { node.dispatchEvent({ type: "click" }); },
      contains(other) {
        let cur = other;
        while (cur) {
          if (cur === node) return true;
          cur = cur.parentNode;
        }
        return false;
      },
      querySelectorAll(sel) {
        const out = [];
        const walk = cur => {
          for (const ch of cur.children || []) {
            if (sel === "[data-svf]" && ch.dataset && "svf" in ch.dataset) out.push(ch);
            else if (sel.startsWith(".") && ch.classList && ch.classList.contains(sel.slice(1))) out.push(ch);
            else if (sel.startsWith("#") && ch.id === sel.slice(1)) out.push(ch);
            walk(ch);
          }
        };
        walk(node);
        return out;
      },
      remove() {
        if (!node.parentNode) return;
        const prev = node.parentNode.children;
        const idx = prev.indexOf(node);
        if (idx >= 0) prev.splice(idx, 1);
        node.parentNode = null;
      },
      append(...args) {
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          if (child.parentNode) {
            const prev = child.parentNode.children;
            const idx = prev.indexOf(child);
            if (idx >= 0) prev.splice(idx, 1);
          }
          child.parentNode = node;
          node.children.push(child);
        }
      },
      replaceChildren(...args) {
        for (const c of node.children) c.parentNode = null;
        node.children = [];
        text = "";
        node.append(...args);
      },
      before(...args) {
        const p = node.parentNode;
        if (!p) return;
        const idx = p.children.indexOf(node);
        if (idx < 0) return;
        const add = [];
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          if (child.parentNode) {
            const prev = child.parentNode.children;
            const prevIdx = prev.indexOf(child);
            if (prevIdx >= 0) prev.splice(prevIdx, 1);
          }
          child.parentNode = p;
          add.push(child);
        }
        p.children.splice(idx, 0, ...add);
      },
    };
    Object.defineProperty(node, "isConnected", {
      enumerable: true,
      get() {
        let cur = node;
        while (cur) {
          if (cur === root) return true;
          cur = cur.parentNode;
        }
        return false;
      },
    });
    Object.defineProperty(node, "style", {
      enumerable: true,
      get() { return styleObj; },
      set(v) {
        if (typeof v === "string") {
          styleObj.cssText = v;
          for (const part of v.split(";")) {
            const idx = part.indexOf(":");
            if (idx < 0) continue;
            const k = part.slice(0, idx).trim().replace(/-([a-z])/g, (_, c) => c.toUpperCase());
            const val = part.slice(idx + 1).trim();
            if (k) styleObj[k] = val;
          }
        } else if (v && typeof v === "object") Object.assign(styleObj, v);
      },
    });
    Object.defineProperty(node, "textContent", {
      enumerable: true,
      get() {
        if (node.children.length) return text + node.children.map(c => c.textContent).join("");
        return text;
      },
      set(v) {
        for (const c of node.children) c.parentNode = null;
        node.children = [];
        text = v === null || v === undefined ? "" : String(v);
      },
    });
    if (props) Object.assign(node, props);
    if (kids.length) node.append(...kids);
    return node;
  }

  root = mkEl("body", { dataset: { tab: "map" } });
  const gl = mkEl("canvas", { id: "gl", width: 800, height: 600 });
  const emBtn = mkEl("button", { id: "em-btn" });
  const emPanel = mkEl("div", { id: "em-panel" },
    mkEl("div", { id: "em-place" }),
    mkEl("div", { id: "em-pal" }),
    mkEl("div", { id: "em-origins" }),
    mkEl("div", { id: "em-marks" }),
    mkEl("div", { id: "em-info" }),
    mkEl("select", { id: "em-fill" }),
    mkEl("span", { id: "em-fill-note" }),
    mkEl("button", { id: "em-export-btn" }),
    mkEl("pre", { id: "em-export-out" }),
    mkEl("span", { id: "em-export-state" }),
  );
  const gsBtn = mkEl("button", { id: "gs-btn" });
  const svBtn = mkEl("button", { id: "sv-btn" });
  const svBadge = mkEl("span", { id: "sv-badge" });
  const svPanel = mkEl("div", { id: "sv-panel" });
  root.append(gl, emBtn, emPanel, gsBtn, svBtn, svBadge, svPanel);

  function findById(node, id) {
    if (node.id === id) return node;
    for (const c of node.children) {
      const hit = findById(c, id);
      if (hit) return hit;
    }
    return null;
  }

  const document = {
    body: root,
    get activeElement() { return activeEl; },
    createElement: tag => mkEl(tag),
    getElementById: id => findById(root, id),
    addEventListener: (type, fn, cap) => addReg(docListeners, type, fn, cap),
    dispatchEvent: init => {
      const ev = makeEvent({ target: root, ...(init || {}) });
      fireReg(docListeners, ev);
      return !ev.defaultPrevented;
    },
  };

  const windowObj = {
    addEventListener: (type, fn, cap) => addReg(winListeners, type, fn, cap),
    dispatchEvent: init => {
      const ev = makeEvent({ target: root, ...(init || {}) });
      fireReg(winListeners, ev);
      return !ev.defaultPrevented;
    },
  };

  return {
    windowObj,
    document,
    $: id => document.getElementById(id),
    el: (tag, props, ...kids) => {
      const e = Object.assign(document.createElement(tag), props || {});
      e.append(...kids);
      return e;
    },
  };
}

function loadSilverStudio(mockFetch) {
  const dom = createStudioDom();
  const pageDir = path.resolve(here, "..");
  const frameObj = { w: 800, h: 600, e: [0, 50, 0], f: [0, -1, 0], r: [1, 0, 0], u: [0, 0, 1], ax: 5, k: 5 };
  const add = (a, b, k) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
  const project = (F, p) => {
    const dz = F.e[1] - p[1];
    if (dz <= 0.1) return null;
    return [(p[0] / dz * F.ax + 1) * F.w / 2, (1 - p[2] / dz * F.k) * F.h / 2];
  };
  const pickGround = (x, y) => {
    const dx = (x / frameObj.w * 2 - 1) / frameObj.ax;
    const dy = (1 - y / frameObj.h * 2) / frameObj.k;
    return [dx * frameObj.e[1], 0, dy * frameObj.e[1]];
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
    BigInt,
    Error,
    DataView,
    Uint8Array,
    TextDecoder,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    requestAnimationFrame: () => 1,
    cancelAnimationFrame: () => {},
    devicePixelRatio: 1,
    window: dom.windowObj,
    document: dom.document,
    $: dom.$,
    el: dom.el,
    S: {
      map: { name: "KokiriForest_Child" },
      maps: [
        { name: "KokiriForest_Child", age: "child" },
        { name: "LostWoods", age: "child" },
      ],
      look: { boxes: false },
      rows: [],
    },
    drag: null,
    add,
    frame: () => frameObj,
    project,
    pickGround,
    pickHit: (x, y) => ({ at: pickGround(x, y), normal: [0, 1, 0] }),
    rightv: () => [1, 0, 0],
    fwd: () => [0, 0, 1],
    inCut: () => true,
    isEnemy: () => false,
    touch: () => {},
    rebuild: () => {},
    gsClose: () => {},
    cpButtons: () => {},
    toast: () => {},
    fetch: mockFetch,
  };

  vm.createContext(sandbox);
  for (const f of ["api.js", "enemies.js", "gate-edit.js", "undo.js", "move.js", "silver.js"]) {
    const code = fs.readFileSync(path.join(pageDir, f), "utf8");
    vm.runInContext(code, sandbox, { filename: f });
  }
  vm.runInContext("this.EM = EM; this.GED = GED; this.SV = SV; this.UNDO = UNDO; this.MV = MV;", sandbox);
  return sandbox;
}

async function flushAsync() {
  for (let i = 0; i < 12; i++) await Promise.resolve();
}

test("silver mode mounts shared Gate Editor in #sv-panel, creates SR room from gate, and unmounts cleanly", async () => {
  const mapGates = {
    KokiriForest_Child: {
      rows: [
        {
          id: "extra/gate_01",
          name: "Custom Gate 1",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          zone: { center: [2, 0, 2], half: [1, 1], height: 8, yaw: 0 },
          held: true,
          spot: [2, 0, -2],
          watches: [],
          opens: { locations: ["KF Deku Babas"] },
        },
        {
          id: "KokiriForest/Gate_Vanilla",
          name: "Mido Exit",
          walls: [[[6, 0, 0], [8, 0, 0]]],
          zone: null,
          held: null,
          spot: null,
          watches: [],
          opens: { exits: ["LostWoods"] },
        },
      ],
      raw: {
        "extra/gate_01": {
          map: "KokiriForest",
          room: 0,
          watches: [],
          opens: { locations: ["KF Deku Babas"] },
          barrier: {
            name: "Custom Gate 1",
            map: "KokiriForest_Child",
            walls: [[[0, 0, 0], [4, 0, 0]]],
            held: true,
            spot: [2, 0, -2],
            zone: { center: [2, 0, 2], half: [1, 1], height: 8, yaw: 0 },
          },
        },
        "KokiriForest/Gate_Vanilla": {
          map: "KokiriForest",
          room: 4,
          watches: [],
          opens: { exits: ["LostWoods"] },
        },
      },
      targets: {
        "extra/gate_01": { room: 0, barrier: { name: "Custom Gate 1" }, opens: { locations: ["KF Deku Babas"] } },
        "KokiriForest/Gate_Vanilla": { room: 4, module: "Mido", opens: { exits: ["LostWoods"] } },
      },
    },
    LostWoods: {
      rows: [
        {
          id: "extra/gate_09",
          name: "Woods Gate",
          walls: [[[1, 0, 1], [5, 0, 1]]],
          zone: { center: [3, 0, 3], half: [1, 1], height: 8, yaw: 0 },
          held: false,
          spot: [3, 0, -1],
          watches: [],
          opens: null,
        },
      ],
      raw: {
        "extra/gate_09": {
          map: "LostWoods",
          room: 2,
          watches: [],
          barrier: {
            name: "Woods Gate",
            map: "LostWoods",
            walls: [[[1, 0, 1], [5, 0, 1]]],
            held: false,
            spot: [3, 0, -1],
            zone: { center: [3, 0, 3], half: [1, 1], height: 8, yaw: 0 },
          },
        },
      },
      targets: {
        "extra/gate_09": { room: 2, barrier: { name: "Woods Gate" }, opens: null },
      },
    },
  };

  const mockFetch = async url => {
    const q = new URLSearchParams((url.split("?")[1] || ""));
    const m = q.get("map") || "";
    if (url.startsWith("/api/silver-rooms?")) {
      return { ok: true, status: 200, json: async () => ({ version: "sv1", silver_rooms: {}, revs: {}, next_id: 1 }) };
    }
    if (url.startsWith("/api/silver/targets?")) {
      const entry = mapGates[m] || { targets: {} };
      return { ok: true, status: 200, json: async () => ({ map: m, gates: entry.targets, chests: [], game_open: false }) };
    }
    if (url.startsWith("/api/enemies/placements?")) {
      return { ok: true, status: 200, json: async () => ({ rows: [], behaviors: {} }) };
    }
    if (url.startsWith("/api/enemies/gates?")) {
      const entry = mapGates[m] || { rows: [] };
      return { ok: true, status: 200, json: async () => ({ map: m, rows: entry.rows }) };
    }
    if (url.startsWith("/api/gates/zone-check?")) {
      return { ok: true, status: 200, json: async () => ({ level: "ok", text: "ok" }) };
    }
    if (url.startsWith("/api/gates?")) {
      const key = m === "KokiriForest" ? "KokiriForest_Child" : m;
      const entry = mapGates[key] || { raw: {} };
      const revs = Object.fromEntries(Object.keys(entry.raw).map(k => [k, "gr1"]));
      return { ok: true, status: 200, json: async () => ({ version: "gv1", revs, gates: entry.raw }) };
    }
    return { ok: true, status: 200, json: async () => ({}) };
  };

  const ctx = loadSilverStudio(mockFetch);
  ctx.$("sv-btn").click();
  await flushAsync();

  assert.equal(ctx.SV.open, true);
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.GED.mode, "silver");
  assert.equal(ctx.GED.host, ctx.$("sv-gates"));
  assert.equal(ctx.$("sv-gates").contains(ctx.$("ged-wrap")), true);
  assert.match(ctx.$("ged-wrap").textContent, /Gates on this map/);

  const listItems = ctx.$("ged-list").querySelectorAll(".ged-item");
  assert.deepEqual(listItems.map(x => x.title), ["extra/gate_01", "KokiriForest/Gate_Vanilla"]);
  assert.equal(listItems.some(x => /guard/.test(x.textContent)), false);

  listItems[0].click();
  assert.equal(ctx.EM.gsel, "extra/gate_01");
  assert.equal(ctx.$("ged-mg"), null);
  assert.ok(ctx.$("ged-sr-use"));
  assert.equal(ctx.$("ged-sr-use").textContent, "Use as SR target");
  assert.ok(ctx.$("ged-name"));

  ctx.$("ged-sr-use").click();
  assert.equal(ctx.SV.isNew, true);
  assert.equal(ctx.SV.rec.target.kind, "gate");
  assert.equal(ctx.SV.rec.target.gate_id, "extra/gate_01");
  assert.equal(ctx.SV.rec.label, "Custom Gate 1");
  assert.equal(ctx.SV.rec.room, 0);

  const vanillaItem = ctx.$("ged-list").querySelectorAll(".ged-item")[1];
  vanillaItem.click();
  assert.equal(ctx.EM.gsel, "KokiriForest/Gate_Vanilla");
  assert.equal(ctx.$("ged-mg"), null);
  assert.ok(ctx.$("ged-sr-use"));
  assert.match(ctx.$("ged-edit").textContent, /Vanilla gate/);

  ctx.$("ged-sr-use").click();
  assert.equal(ctx.SV.isNew, true);
  assert.equal(ctx.SV.rec.target.kind, "gate");
  assert.equal(ctx.SV.rec.target.gate_id, "KokiriForest/Gate_Vanilla");
  assert.equal(ctx.SV.rec.label, "Mido Exit");
  assert.equal(ctx.SV.rec.room, 4);

  ctx.S.map = { name: "LostWoods" };
  ctx.svOnMapChange("LostWoods");
  await flushAsync();
  assert.equal(ctx.SV.mapName, "LostWoods");
  assert.equal(ctx.EM.name, "LostWoods");
  assert.equal(ctx.EM.gsel, "");
  assert.deepEqual(ctx.$("ged-list").querySelectorAll(".ged-item").map(x => x.title), ["extra/gate_09"]);

  ctx.S.map = null;
  ctx.svOnMapChange("");
  assert.equal(ctx.GED.host, null);
  assert.equal(ctx.GED.mode, "enemies");
  assert.equal(ctx.$("ged-wrap"), null);
  assert.equal(ctx.$("sv-gates"), null);

  ctx.S.map = { name: "KokiriForest_Child" };
  ctx.svOnMapChange("KokiriForest_Child");
  await flushAsync();
  assert.equal(ctx.GED.host, ctx.$("sv-gates"));
  assert.equal(ctx.GED.mode, "silver");

  ctx.GED.add = { id: "extra/gate_01", p1: [0, 0, 0] };
  ctx.svClose();
  assert.equal(ctx.SV.open, false);
  assert.equal(ctx.$("sv-panel").className, "");
  assert.equal(ctx.GED.host, null);
  assert.equal(ctx.GED.mode, "enemies");
  assert.equal(ctx.GED.add, null);

  ctx.$("sv-btn").click();
  await flushAsync();
  assert.equal(ctx.SV.open, true);
  assert.equal(ctx.GED.host, ctx.$("sv-gates"));

  ctx.$("em-btn").click();
  await flushAsync();
  assert.equal(ctx.SV.open, false);
  assert.equal(ctx.EM.open, true);
  assert.equal(ctx.GED.mode, "enemies");
  assert.equal(ctx.GED.host, ctx.$("em-panel"));
  ctx.$("ged-list").querySelectorAll(".ged-item")[0].click();
  assert.ok(ctx.$("ged-mg"));
  assert.equal(ctx.$("ged-sr-use"), null);

  ctx.$("sv-btn").click();
  await flushAsync();
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.SV.open, true);
  assert.equal(ctx.GED.mode, "silver");
  assert.equal(ctx.GED.host, ctx.$("sv-gates"));
});
