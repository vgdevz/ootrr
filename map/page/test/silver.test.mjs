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
  assert.deepEqual(JSON.parse(JSON.stringify(r2.rec.switch)), { pos: [1.5, 2.25, 3.75], yaw: -45.125 });

  const r3 = ctx.svApply(timed, { seq: 6, button: "R", pos: [4, 5, 6], yaw: null, map: "KokiriForest_Child" });
  assert.equal(r3.changed, true);
  assert.deepEqual(JSON.parse(JSON.stringify(r3.rec.switch)), { pos: [4, 5, 6], yaw: 0 });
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
    "KokiriForest_Child/gate_06": { label: "Deku Path" }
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
