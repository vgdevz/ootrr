"use strict";
const SV_SPOT_COLOR = "#7ce8ff";
const SV_SWITCH_COLOR = "#ffbe3b";
const SV_TARGET_COLOR = "#ffbe3b";
const SV_POLL_MS = 250;
const SV_MAX_SPOTS = 5;
const SV_MIN_SECONDS = 10;
const SV_MAX_SECONDS = 300;
const SV_ARM_MS = 4000;
const SV_SLUG_RE = /^[A-Za-z0-9_]+$/;
const SV = {
  open: false,
  mapName: "",
  rooms: {},
  revs: {},
  version: "",
  nextId: 1,
  roomsWhy: "",
  targets: null,
  targetsWhy: "",
  key: "",
  isNew: false,
  rec: null,
  rev: "",
  base: "",
  spotSel: -1,
  switchMode: false,
  editing: false,
  since: 0,
  lastLost: 0,
  timer: 0,
  pollBusy: false,
  syncBusy: false,
  syncQueued: false,
  syncResetQueued: false,
  syncPromise: null,
  roomSeq: 0,
  busy: false,
  seq: 0,
  said: null,
  conflict: false,
  armed: false,
  armTimer: 0,
  pickQ: "",
  targetFilter: "all",
  targetsOpen: false,
  helpOpen: false,
  drafts: {}
};

let svTopEl = null;
let svGatesEl = null;
let svInspEl = null;
let svFootEl = null;
let svGatesMounted = false;

const svR3 = v => { const r = Math.round(v * 1000) / 1000; return r === 0 ? 0 : r; };
const svR6 = v => { const r = Math.round(v * 1000000) / 1000000; return r === 0 ? 0 : r; };
const svDegToRad = d => svR6(d * Math.PI / 180);
const svRadToDeg = r => svR3(r * 180 / Math.PI);
const svTwo = p => p.map(v => Number(v).toFixed(2)).join(", ");
const svDist3 = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const svFamily = n => (n || "").replace(/_(Child|Adult)$/, "");
const svValidSlugSeg = s => typeof s === "string" && SV_SLUG_RE.test(s);
const svDirty = () => !!SV.rec && (SV.isNew || JSON.stringify(SV.rec) !== SV.base);
const svAnyDirty = () => svDirty() || Object.keys(SV.drafts || {}).length > 0;
const svTransient409 = e => !!e && e.status === 409 && /warp is already running|still looking/i.test(String(e.message || ""));
const svTyping = t => !!t && (!!t.isContentEditable || /^(TEXTAREA|SELECT)$/.test(t.tagName || "") || (t.tagName === "INPUT" && !/^(checkbox|radio|range|button|submit|reset)$/.test(t.type || "")));

function svSlugify(raw) {
  const s = String(raw || "").replace(/[^A-Za-z0-9_]+/g, "_").replace(/^_+|_+$/g, "");
  return s || "room";
}

function svUniqueKey(mapName, rawSlug, existingRooms) {
  const rooms = existingRooms || SV.rooms || {};
  const base = svSlugify(rawSlug);
  let candidate = `${mapName}/${base}`;
  if (!Object.prototype.hasOwnProperty.call(rooms, candidate)) return candidate;
  for (let n = 2; n < 10000; n++) {
    candidate = `${mapName}/${base}_${n}`;
    if (!Object.prototype.hasOwnProperty.call(rooms, candidate)) return candidate;
  }
  return `${mapName}/${base}_${Date.now()}`;
}

function svUniqueLabel(base, existingRooms) {
  const rooms = existingRooms || SV.rooms || {};
  const used = new Set(Object.values(rooms).map(r => r && r.label ? String(r.label).trim() : "").filter(Boolean));
  const clean = String(base || "").trim() || "Silver Rupee Room";
  if (!used.has(clean)) return clean;
  for (let n = 2; n < 10000; n++) {
    const cand = `${clean} ${n}`;
    if (!used.has(cand)) return cand;
  }
  return `${clean} ${Date.now()}`;
}

function svCloneTarget(t) {
  if (!t || typeof t !== "object") return { kind: "chest", chest_hash: "" };
  if (t.kind === "gate") {
    const out = { kind: "gate", gate_id: String(t.gate_id || "") };
    if (t.shutter_hash !== undefined && t.shutter_hash !== null) out.shutter_hash = String(t.shutter_hash);
    if (t.lock) out.lock = String(t.lock);
    return out;
  }
  return { kind: "chest", chest_hash: String(t.chest_hash || "") };
}

function svCloneRec(r) {
  if (!r) return null;
  const out = {
    map: String(r.map || ""),
    room: r.room === undefined ? null : r.room,
    label: String(r.label || ""),
    target: svCloneTarget(r.target),
    spots: Array.isArray(r.spots) ? r.spots.map(p => [Number(p[0]), Number(p[1]), Number(p[2])]) : [],
    timed: !!r.timed,
    seconds: Number.isFinite(Number(r.seconds)) ? Number(r.seconds) : 60,
    switch: r.switch && Array.isArray(r.switch.pos)
      ? { pos: [Number(r.switch.pos[0]), Number(r.switch.pos[1]), Number(r.switch.pos[2])], yaw: Number.isFinite(Number(r.switch.yaw)) ? Number(r.switch.yaw) : 0 }
      : null,
    shuffle: !!r.shuffle,
    enabled: r.enabled !== false,
    notes: r.notes && typeof r.notes === "object" && !Array.isArray(r.notes) ? { ...r.notes } : {}
  };
  if (r.id !== undefined && r.id !== null) out.id = r.id;
  if (r.counter !== undefined) out.counter = r.counter ? { pos: r.counter.pos.slice(), scale: r.counter.scale } : null;
  if (r.needs_unshuffled_entrances !== undefined) out.needs_unshuffled_entrances = !!r.needs_unshuffled_entrances;
  return out;
}

function svRoomFromGate(mapName, gateId, gate, existingRooms) {
  const g = gate || {};
  const b = g.barrier || {};
  const opens = g.opens || {};
  const rawName = b.name || (opens.locations && opens.locations[0]) || (opens.exits && opens.exits[0]) || gateId.split("/").pop() || "Gate Room";
  const rawSlug = gateId.startsWith("extra/") ? gateId.slice("extra/".length) : (gateId.split("/").pop() || "gate");
  const key = svUniqueKey(mapName, rawSlug, existingRooms);
  const label = svUniqueLabel(rawName, existingRooms);
  const rec = {
    map: mapName,
    room: g.room === undefined ? null : g.room,
    label,
    target: { kind: "gate", gate_id: gateId },
    spots: [],
    timed: false,
    seconds: 60,
    switch: null,
    shuffle: false,
    enabled: true,
    notes: {}
  };
  return { key, rec };
}

function svRoomFromChest(mapName, chest, existingRooms, actorLabel) {
  const h = String(chest.hash || "");
  const suffix = h.slice(-6) || "chest";
  const rawLabel = actorLabel && actorLabel !== chest.gyaml ? actorLabel : `${mapName} Chest ${h.slice(-4)}`;
  const rawSlug = actorLabel && actorLabel !== chest.gyaml ? actorLabel : `chest_${suffix}`;
  const key = svUniqueKey(mapName, rawSlug, existingRooms);
  const label = svUniqueLabel(rawLabel, existingRooms);
  const rec = {
    map: mapName,
    room: chest.room === undefined ? null : chest.room,
    label,
    target: { kind: "chest", chest_hash: h },
    spots: [],
    timed: false,
    seconds: 60,
    switch: null,
    shuffle: false,
    enabled: true,
    notes: {}
  };
  return { key, rec };
}

function svSavePayload(state) {
  const rec = state && state.rec ? state.rec : {};
  const isNew = !!(state && state.isNew);
  const sw = rec.timed && rec.switch && Array.isArray(rec.switch.pos)
    ? { pos: rec.switch.pos.map(Number), yaw: Number.isFinite(Number(rec.switch.yaw)) ? Number(rec.switch.yaw) : 0 }
    : null;
  const record = {
    room: rec.room === undefined || rec.room === "" ? null : Number(rec.room),
    label: String(rec.label || ""),
    target: svCloneTarget(rec.target),
    spots: Array.isArray(rec.spots) ? rec.spots.map(p => [Number(p[0]), Number(p[1]), Number(p[2])]) : [],
    timed: !!rec.timed,
    seconds: Number(rec.seconds),
    switch: sw,
    shuffle: !!rec.shuffle,
    enabled: rec.enabled !== false,
    notes: rec.notes && typeof rec.notes === "object" && !Array.isArray(rec.notes) ? { ...rec.notes } : {}
  };
  if (isNew) {
    record.map = String(rec.map || "");
    if (rec.id !== undefined && rec.id !== null) record.id = Number(rec.id);
    return {
      op: "create",
      version: String(state.version || ""),
      key: String(state.key || ""),
      record
    };
  }
  return {
    op: "update",
    version: String(state.version || ""),
    rev: String(state.rev || ""),
    key: String(state.key || ""),
    record
  };
}

function svApply(rec, ev) {
  if (!rec || !ev) return { rec, changed: false, warn: "", note: "", spotIndex: -1 };
  const btn = String(ev.button || "").toUpperCase();
  if (!Array.isArray(ev.pos) || ev.pos.length !== 3 || !ev.pos.every(n => typeof n === "number" && Number.isFinite(n))) {
    const why = ev.why ? `: ${ev.why}` : ": no player position";
    return { rec, changed: false, warn: `Ignored ${btn || "press"}${why}`, note: "", spotIndex: -1 };
  }
  if (!ev.map || svFamily(ev.map) !== svFamily(rec.map)) {
    return { rec, changed: false, warn: `Ignored ${btn || "press"}: game is in ${ev.map || "no map"}, not ${rec.map}`, note: "", spotIndex: -1 };
  }
  const pos = [svR3(ev.pos[0]), svR3(ev.pos[1]), svR3(ev.pos[2])];
  if (btn === "L") {
    const spots = Array.isArray(rec.spots) ? rec.spots.map(p => p.slice()) : [];
    if (spots.length < SV_MAX_SPOTS) {
      spots.push(pos);
      const idx = spots.length - 1;
      return { rec: { ...rec, spots }, changed: true, warn: "", note: `Added spot #${idx + 1} at ${svTwo(pos)}`, spotIndex: idx };
    }
    let bestIdx = 0;
    let bestDist = Infinity;
    for (let i = 0; i < spots.length; i++) {
      const d = svDist3(spots[i], pos);
      if (d < bestDist) {
        bestDist = d;
        bestIdx = i;
      }
    }
    spots[bestIdx] = pos;
    return { rec: { ...rec, spots }, changed: true, warn: "", note: `Moved spot #${bestIdx + 1} to ${svTwo(pos)}`, spotIndex: bestIdx };
  }
  if (btn === "R") {
    if (!rec.timed) {
      return { rec, changed: false, warn: "turn on Timed first", note: "", spotIndex: -1 };
    }
    const yaw = typeof ev.yaw === "number" && Number.isFinite(ev.yaw) ? svDegToRad(ev.yaw) : 0;
    return { rec: { ...rec, switch: { pos, yaw } }, changed: true, warn: "", note: `Placed switch at ${svTwo(pos)}`, spotIndex: -1 };
  }
  return { rec, changed: false, warn: "", note: "", spotIndex: -1 };
}

function svRowByHash(hash) {
  if (!hash || typeof S === "undefined" || !Array.isArray(S.rows)) return null;
  const h = String(hash);
  return S.rows.find(r => r.h === h) || null;
}

function svHexToDec(hexStr) {
  if (!hexStr || !/^[0-9a-fA-F]+$/.test(hexStr)) return "";
  try { return BigInt("0x" + hexStr).toString(); } catch (_) { return ""; }
}

function svGatePos(gateId, gate) {
  const gedRec = !gate && typeof GED !== "undefined" && GED.recs ? GED.recs[gateId] : null;
  const g = gate || (gedRec && gedRec.barrier ? gedRec : null) || (SV.targets && SV.targets.gates && SV.targets.gates[gateId]) || gedRec;
  if (g && g.barrier) {
    const b = g.barrier;
    if (Array.isArray(b.spot) && b.spot.length === 3) return b.spot;
    if (b.zone && Array.isArray(b.zone.center) && b.zone.center.length === 3) return b.zone.center;
    if (Array.isArray(b.walls) && b.walls.length && Array.isArray(b.walls[0]) && b.walls[0].length >= 2) {
      const w0 = b.walls[0][0], w1 = b.walls[0][1];
      return [svR3((w0[0] + w1[0]) / 2), svR3((w0[1] + w1[1]) / 2), svR3((w0[2] + w1[2]) / 2)];
    }
  }
  if (g && g.module && typeof S !== "undefined" && S.map && Array.isArray(S.map.groups)) {
    const grp = S.map.groups.find(x => x.n === g.module);
    if (grp && Array.isArray(grp.m)) {
      let fallback = null;
      for (const h of grp.m) {
        const row = svRowByHash(h);
        if (!row || !Array.isArray(row.p)) continue;
        if (/Shutter|Door/i.test(row.n || "")) return row.p;
        if (!fallback) fallback = row.p;
      }
      if (fallback) return fallback;
    }
  }
  if (g && Array.isArray(g.watches)) {
    for (const w of g.watches) {
      const dec = svHexToDec(w && w.placement);
      const row = svRowByHash(dec);
      if (row && Array.isArray(row.p)) return row.p;
    }
  }
  return null;
}

function svChestPos(chestHash) {
  const h = String(chestHash || "");
  if (SV.targets && Array.isArray(SV.targets.chests)) {
    const found = SV.targets.chests.find(c => String(c.hash) === h);
    if (found && Array.isArray(found.pos)) return found.pos;
  }
  const row = svRowByHash(h);
  return row && Array.isArray(row.p) ? row.p : null;
}

function svTargetPos(rec) {
  if (!rec || !rec.target) return null;
  if (rec.target.kind === "chest") return svChestPos(rec.target.chest_hash);
  if (rec.target.kind === "gate") {
    if (rec.target.shutter_hash) {
      const row = svRowByHash(rec.target.shutter_hash);
      if (row && Array.isArray(row.p)) return row.p;
    }
    return svGatePos(rec.target.gate_id, null);
  }
  return null;
}

function svChestLabel(chest) {
  const row = svRowByHash(chest.hash);
  if (row && typeof labelOf === "function") {
    const [lab, dim] = labelOf(row);
    if (lab && !dim) return lab;
  }
  return `${chest.gyaml || "Chest"} #${String(chest.hash).slice(-6)}`;
}

function svGateLabel(gateId, gate) {
  const b = gate && gate.barrier;
  if (b && b.name) return b.name;
  const o = gate && gate.opens;
  if (o && Array.isArray(o.locations) && o.locations.length) return o.locations[0];
  if (o && Array.isArray(o.exits) && o.exits.length) return o.exits[0];
  return gateId;
}

function svFormatErr(status, j, fallback) {
  let msg = fallback || `HTTP ${status}`;
  if (j && Array.isArray(j.errors) && j.errors.length) msg = j.errors.join("\n");
  else if (j && j.error) msg = String(j.error);
  if (status === 409 && !/reload/i.test(msg)) {
    msg += " (Reload the silver rooms list before saving again.)";
  }
  return msg;
}

async function svReq(url, body) {
  const opts = body === undefined
    ? {}
    : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) };
  const r = await fetch(url, opts);
  let j = null;
  try { j = await r.json(); } catch (_) { j = null; }
  if (!r.ok) {
    const err = new Error(svFormatErr(r.status, j, `the viewer answered ${r.status}`));
    err.status = r.status;
    err.data = j;
    throw err;
  }
  return j || {};
}

function svSay(text, bad) {
  SV.said = text ? { text, bad: !!bad } : null;
  svShow();
}

function svDisarm() {
  SV.armed = false;
  clearTimeout(SV.armTimer);
  SV.armTimer = 0;
}

function svBadge() {
  const b = $("sv-badge");
  if (!b) return;
  const count = Object.keys(SV.rooms || {}).length;
  const star = svAnyDirty() ? "*" : "";
  b.textContent = SV.editing ? `EDIT${star}` : (SV.mapName ? `${count}${star}` : "");
  b.classList.toggle("live", SV.editing);
}

function svGameSetPayload(rec, resetEvents) {
  let sw = null;
  if (rec.timed && rec.switch && Array.isArray(rec.switch.pos)) {
    const rawYaw = rec.switch.yaw;
    const rad = rawYaw !== undefined && rawYaw !== null && Number.isFinite(Number(rawYaw)) ? Number(rawYaw) : 0;
    sw = { pos: rec.switch.pos.slice(), yaw: svRadToDeg(rad) };
  }
  const body = {
    op: "set",
    spots: (rec.spots || []).map(p => p.slice()),
    switch: sw,
    map: rec.map
  };
  if (resetEvents) body.reset_events = true;
  return body;
}

function svSyncGame(resetEvents) {
  if (!SV.editing || !SV.rec) return Promise.resolve();
  if (SV.syncBusy) {
    SV.syncQueued = true;
    if (resetEvents) SV.syncResetQueued = true;
    return SV.syncPromise || Promise.resolve();
  }
  SV.syncPromise = (async () => {
    let reset = !!resetEvents;
    while (SV.editing && SV.rec) {
      SV.syncBusy = true;
      SV.syncQueued = false;
      SV.syncResetQueued = false;
      try {
        const res = await svReq("/api/silver/game", svGameSetPayload(SV.rec, reset));
        if (reset && SV.editing) {
          SV.since = Math.max(0, (res.next || 1) - 1);
          SV.lastLost = res.lost || 0;
        }
      } catch (e) {
        if (!SV.editing) break;
        if (reset && SV.syncQueued) SV.syncResetQueued = true;
        if (svTransient409(e)) {
          SV.said = { text: e.message + " (waiting to sync wireframe...)", bad: false };
          svShow();
        } else if (e.status === 409) {
          SV.said = { text: "Wireframe sync failed: " + e.message, bad: true };
          svStopEdit(false, true);
        } else {
          SV.said = { text: "Wireframe sync failed: " + e.message, bad: true };
          svShow();
        }
      } finally {
        SV.syncBusy = false;
      }
      if (!SV.syncQueued || !SV.editing || !SV.rec) break;
      reset = SV.syncResetQueued;
    }
    SV.syncQueued = false;
    SV.syncResetQueued = false;
    SV.syncPromise = null;
  })();
  return SV.syncPromise;
}

async function svStartEdit() {
  if (!SV.rec || SV.busy || SV.editing) return;
  if (typeof HOSTED !== "undefined" && HOSTED) { svSay("Silver editing works only from the viewer's own page.", true); return; }
  if (typeof L !== "undefined" && L.off) { svSay("This program was started with --no-live.", true); return; }
  if (typeof S === "undefined" || !S.map || svFamily(S.map.name) !== svFamily(SV.rec.map)) {
    svSay("Open this room's map first.", true);
    return;
  }
  SV.busy = true;
  svSay("Starting silver rupee editing mode...");
  let turnedOn = false;
  try {
    await svReq("/api/silver/game", { op: "on" });
    turnedOn = true;
    const setRes = await svReq("/api/silver/game", svGameSetPayload(SV.rec, true));
    SV.editing = true;
    SV.roomSeq++;
    SV.since = Math.max(0, (setRes.next || 1) - 1);
    SV.lastLost = setRes.lost || 0;
    const worldNote = setRes.world === false && setRes.why ? ` (Longshot world drawing paused: ${setRes.why})` : "";
    SV.said = { text: `Editing mode ON: press L to capture spot, R to place switch.${worldNote}`, bad: false };
    clearTimeout(SV.timer);
    SV.timer = setTimeout(svPoll, SV_POLL_MS);
  } catch (e) {
    if (turnedOn) {
      svReq("/api/silver/game", { op: "off" }).catch(() => {});
    }
    SV.editing = false;
    clearTimeout(SV.timer);
    SV.timer = 0;
    SV.said = { text: "Could not start editing mode: " + e.message, bad: true };
  }
  SV.busy = false;
  svBadge();
  svShow();
  touch();
}

function svStopEdit(quiet, keepSaid) {
  clearTimeout(SV.timer);
  SV.timer = 0;
  SV.syncQueued = false;
  SV.syncResetQueued = false;
  SV.switchMode = false;
  SV.roomSeq++;
  const was = SV.editing;
  SV.editing = false;
  if (was && typeof fetch === "function") {
    fetch("/api/silver/game", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ op: "off" }),
      keepalive: true
    }).catch(() => {});
  }
  if (!quiet) {
    if (was && !keepSaid) SV.said = { text: "Silver rupee editing mode stopped.", bad: false };
    svBadge();
    svShow();
    if (typeof touch === "function") touch();
  }
}

async function svPoll() {
  SV.timer = 0;
  if (!SV.editing || SV.pollBusy) return;
  if (!SV.open || !SV.rec || (document.body.dataset.tab || "map") !== "map" || !S.map || svFamily(S.map.name) !== svFamily(SV.rec.map)) {
    svStopEdit(false, false);
    return;
  }
  SV.pollBusy = true;
  const seq = SV.roomSeq;
  try {
    const res = await svReq("/api/silver/game", { op: "events", since: SV.since });
    if (!SV.editing || seq !== SV.roomSeq) return;
    if (res.enabled === false) {
      SV.said = { text: "Silver rupee editing mode was turned off in the game.", bad: true };
      svStopEdit(false, true);
      return;
    }
    const lost = Number(res.lost || 0);
    let lostWarn = "";
    if (lost > 0 && lost !== SV.lastLost) {
      SV.lastLost = lost;
      lostWarn = `Warning: ${lost} older bumper press(es) were dropped before polling.`;
    }
    const events = Array.isArray(res.events) ? res.events : [];
    let maxSeq = SV.since;
    let anyChanged = false;
    let lastNote = "";
    let lastWarn = lostWarn;
    for (const ev of events) {
      if (typeof ev.seq === "number" && ev.seq > maxSeq) maxSeq = ev.seq;
      const out = svApply(SV.rec, ev);
      if (out.changed) {
        SV.rec = out.rec;
        if (out.spotIndex >= 0) SV.spotSel = out.spotIndex;
        anyChanged = true;
        if (out.note) lastNote = out.note;
      } else if (out.warn) {
        lastWarn = out.warn;
      }
    }
    SV.since = maxSeq;
    if (anyChanged) {
      SV.said = { text: lastWarn ? `${lastNote} (${lastWarn})` : lastNote, bad: !!lastWarn };
      svBadge();
      svShow();
      touch();
      await svSyncGame();
    } else if (lastWarn) {
      SV.said = { text: lastWarn, bad: true };
      svShow();
    }
  } catch (e) {
    if (!SV.editing) return;
    if (svTransient409(e)) {
      SV.said = { text: e.message + " (waiting for game...)", bad: false };
      svShow();
    } else {
      SV.said = { text: "Stopped editing: " + e.message, bad: true };
      svStopEdit(false, true);
      return;
    }
  } finally {
    SV.pollBusy = false;
  }
  if (SV.editing) SV.timer = setTimeout(svPoll, SV_POLL_MS);
}

async function svLoad(keepDraft) {
  const mapName = typeof S !== "undefined" && S.map ? S.map.name : "";
  const seq = ++SV.seq;
  SV.mapName = mapName;
  SV.roomsWhy = "";
  SV.targetsWhy = "";
  if (!mapName) {
    SV.rooms = {};
    SV.revs = {};
    SV.targets = null;
    SV.key = "";
    SV.isNew = false;
    SV.rec = null;
    SV.rev = "";
    SV.base = "";
    SV.spotSel = -1;
    svBadge();
    svShow();
    return;
  }
  SV.roomsWhy = "loading...";
  svShow();
  const q = encodeURIComponent(mapName);
  const [roomsRes, targetsRes] = await Promise.allSettled([
    svReq("/api/silver-rooms?map=" + q),
    svReq("/api/silver/targets?map=" + q)
  ]);
  if (seq !== SV.seq) return;
  if (roomsRes.status === "fulfilled") {
    const j = roomsRes.value;
    SV.version = j.version || "";
    SV.rooms = j.silver_rooms || {};
    SV.revs = j.revs || {};
    SV.nextId = j.next_id || 1;
    SV.roomsWhy = "";
  } else {
    SV.rooms = {};
    SV.revs = {};
    SV.version = "";
    SV.roomsWhy = roomsRes.reason.message;
  }
  if (targetsRes.status === "fulfilled") {
    SV.targets = targetsRes.value;
    SV.targetsWhy = "";
  } else {
    SV.targets = null;
    SV.targetsWhy = targetsRes.reason.message;
  }
  SV.conflict = false;
  const keepSameMap = keepDraft && SV.rec && SV.rec.map === mapName;
  const savedDraft = !keepSameMap && SV.drafts ? SV.drafts[mapName] : null;
  if (savedDraft && savedDraft.rec) {
    SV.key = savedDraft.key;
    SV.isNew = savedDraft.isNew;
    SV.rec = svCloneRec(savedDraft.rec);
    SV.rev = (!savedDraft.isNew && SV.revs[SV.key]) || savedDraft.rev || "";
    SV.base = savedDraft.base || "";
    SV.spotSel = typeof savedDraft.spotSel === "number" ? savedDraft.spotSel : (SV.rec.spots.length ? 0 : -1);
    delete SV.drafts[mapName];
    SV.said = { text: `Restored unsaved draft (${SV.rec.spots.length}/${SV_MAX_SPOTS} spots). Click Revert to discard.`, bad: false };
  } else if (!keepSameMap) {
    if (SV.key && Object.prototype.hasOwnProperty.call(SV.rooms, SV.key)) {
      svSelectRoom(SV.key, true);
    } else {
      const keys = Object.keys(SV.rooms);
      if (keys.length) svSelectRoom(keys[0], true);
      else {
        SV.key = "";
        SV.isNew = false;
        SV.rec = null;
        SV.rev = "";
        SV.base = "";
        SV.spotSel = -1;
        SV.targetsOpen = true;
      }
    }
  }
  svBadge();
  svShow();
  if (typeof touch === "function") touch();
}

function svStashDraft() {
  if (!SV.mapName || !svDirty() || !SV.rec) return false;
  SV.drafts[SV.mapName] = {
    key: SV.key,
    isNew: SV.isNew,
    rec: svCloneRec(SV.rec),
    rev: SV.rev,
    base: SV.base,
    spotSel: SV.spotSel
  };
  return true;
}

function svOnMapChange(newMap) {
  const next = newMap || "";
  if (SV.editing && (!next || !SV.rec || svFamily(next) !== svFamily(SV.rec.map) || next !== SV.mapName)) {
    svStopEdit(false, false);
  }
  if (!next) {
    if (svStashDraft() && typeof toast === "function") {
      toast(`Kept unsaved Silver draft for ${SV.mapName}`);
    }
    SV.switchMode = false;
    SV.said = null;
    SV.conflict = false;
    svDisarm();
    SV.mapName = "";
    SV.rooms = {};
    SV.revs = {};
    SV.targets = null;
    SV.key = "";
    SV.isNew = false;
    SV.rec = null;
    SV.rev = "";
    SV.base = "";
    SV.spotSel = -1;
    svBadge();
    if (SV.open) svShow();
    return;
  }
  SV.switchMode = false;
  SV.said = null;
  SV.conflict = false;
  svDisarm();
  if (SV.open) {
    const prevSeq = typeof GED !== "undefined" ? GED.loadSeq : -1;
    svLoad(false);
    if (typeof gedLoadMap === "function" && (typeof GED === "undefined" || GED.loadSeq === prevSeq || (typeof EM !== "undefined" && EM.name !== next))) {
      gedLoadMap(next);
    }
  } else {
    SV.mapName = "";
    SV.rooms = {};
    SV.revs = {};
    SV.targets = null;
    SV.key = "";
    SV.isNew = false;
    SV.rec = null;
    SV.rev = "";
    SV.base = "";
    SV.spotSel = -1;
    svBadge();
  }
}

function svSelectRoom(key, skipDraw) {
  const r = SV.rooms[key];
  if (!r) return Promise.resolve();
  svDisarm();
  SV.key = key;
  SV.isNew = false;
  SV.rec = svCloneRec(r);
  SV.rev = SV.revs[key] || "";
  SV.base = JSON.stringify(SV.rec);
  SV.spotSel = SV.rec.spots.length ? 0 : -1;
  SV.switchMode = false;
  SV.conflict = false;
  SV.roomSeq++;
  if (!skipDraw) SV.said = null;
  const syncP = SV.editing ? svSyncGame(true) : Promise.resolve();
  if (!skipDraw) {
    svBadge();
    svShow();
    if (typeof touch === "function") touch();
  }
  return syncP;
}

function svNewFromGate(gateId, gate) {
  if (typeof S === "undefined" || !S.map) return Promise.resolve();
  svDisarm();
  const { key, rec } = svRoomFromGate(S.map.name, gateId, gate, SV.rooms);
  SV.key = key;
  SV.isNew = true;
  SV.rec = rec;
  SV.rev = "";
  SV.base = "";
  SV.spotSel = -1;
  SV.switchMode = false;
  SV.conflict = false;
  SV.roomSeq++;
  SV.said = { text: `Draft room for gate ${gateId}. Capture 5 spots then Save.`, bad: false };
  const syncP = SV.editing ? svSyncGame(true) : Promise.resolve();
  svBadge();
  svShow();
  if (typeof touch === "function") touch();
  return syncP;
}

function svUseGateAsTarget(gid) {
  if (!gid) return Promise.resolve();
  const tGate = SV.targets && SV.targets.gates ? SV.targets.gates[gid] : null;
  const emGate = typeof EM !== "undefined" && Array.isArray(EM.gates) ? EM.gates.find(g => g && g.id === gid) : null;
  const gedRec = typeof GED !== "undefined" && GED.recs ? GED.recs[gid] : null;
  if (!emGate && !gedRec) return svNewFromGate(gid, tGate || { barrier: {}, opens: null });
  const name = (emGate && emGate.name) ?? (gedRec && gedRec.barrier && gedRec.barrier.name) ?? (tGate && tGate.barrier && tGate.barrier.name) ?? null;
  const barrier = gedRec && gedRec.barrier ? { ...gedRec.barrier } : (tGate && tGate.barrier ? { ...tGate.barrier } : {});
  if (name !== null && name !== undefined) barrier.name = name;
  const opens = (emGate && emGate.opens) || (gedRec && gedRec.opens) || (tGate && tGate.opens) || null;
  const room = tGate && tGate.room !== undefined ? tGate.room : (gedRec && gedRec.room !== undefined ? gedRec.room : null);
  return svNewFromGate(gid, { ...(tGate || {}), room, barrier, opens });
}

function svNewFromChest(chest) {
  if (typeof S === "undefined" || !S.map) return Promise.resolve();
  svDisarm();
  const { key, rec } = svRoomFromChest(S.map.name, chest, SV.rooms, svChestLabel(chest));
  SV.key = key;
  SV.isNew = true;
  SV.rec = rec;
  SV.rev = "";
  SV.base = "";
  SV.spotSel = -1;
  SV.switchMode = false;
  SV.conflict = false;
  SV.roomSeq++;
  SV.said = { text: `Draft room for chest ${chest.hash}. Capture 5 spots then Save.`, bad: false };
  const syncP = SV.editing ? svSyncGame(true) : Promise.resolve();
  svBadge();
  svShow();
  if (typeof touch === "function") touch();
  return syncP;
}

function svFocus(p) {
  if (!p || typeof S === "undefined") return;
  S.t = p.slice();
  if (S.mode !== "orbit") { S.mode = "orbit"; if (typeof modeShow === "function") modeShow(); }
  S.d = Math.min(S.d, 16);
  if (typeof changed === "function") changed();
}

function svWarp(p) {
  if (!p || typeof S === "undefined" || !S.map) return;
  const why = typeof warpWhy === "function" ? warpWhy() : "the live game panel is not loaded";
  if (why) {
    svSay("Can't warp: " + why, true);
    if (typeof toast === "function") toast("Can't warp: " + why);
    return;
  }
  warpAsk(p);
  svSay("Warp asked, watch the Running game card for the answer.");
  if (typeof toast === "function") toast("Warp asked, watch the Running game card for the answer.");
}

async function svSave() {
  if (SV.busy || !SV.rec || SV.rec.spots.length !== SV_MAX_SPOTS) return;
  svDisarm();
  SV.busy = true;
  SV.conflict = false;
  svSay("Saving...");
  try {
    const payload = svSavePayload(SV);
    const res = await svReq("/api/silver-rooms", payload);
    SV.version = res.version || "";
    SV.rev = res.rev || "";
    SV.nextId = res.next_id || SV.nextId;
    SV.isNew = false;
    SV.key = res.key || SV.key;
    if (res.record) {
      SV.rooms[SV.key] = res.record;
      SV.revs[SV.key] = SV.rev;
      SV.rec = svCloneRec(res.record);
      SV.base = JSON.stringify(SV.rec);
      delete SV.drafts[SV.mapName];
    }
    const w = Array.isArray(res.warnings) ? res.warnings : [];
    const msg = w.length ? `Saved ${SV.key} with warnings:\n${w.join("\n")}` : `Saved ${SV.key}.`;
    SV.said = { text: msg, bad: w.length > 0 };
    if (typeof toast === "function") toast(w.length ? `Saved ${SV.key} (${w.length} warning(s))` : `Saved ${SV.key}`);
  } catch (e) {
    if (e.status === 409) SV.conflict = true;
    SV.said = { text: e.message, bad: true };
  }
  SV.busy = false;
  svBadge();
  svShow();
  if (typeof touch === "function") touch();
}

function svRevertClick() {
  if (SV.busy || !svDirty()) return;
  if (!SV.armed) {
    SV.armed = true;
    clearTimeout(SV.armTimer);
    SV.armTimer = setTimeout(() => { SV.armed = false; SV.armTimer = 0; svShow(); }, SV_ARM_MS);
    svShow();
    return;
  }
  svDisarm();
  SV.conflict = false;
  delete SV.drafts[SV.mapName];
  let didSwitch = false;
  if (SV.isNew) {
    const keys = Object.keys(SV.rooms || {});
    if (keys.length) { svSelectRoom(keys[0], true); didSwitch = true; }
    else { SV.key = ""; SV.isNew = false; SV.rec = null; SV.rev = ""; SV.base = ""; SV.spotSel = -1; }
    SV.said = { text: "Discarded draft room.", bad: false };
  } else {
    SV.rec = JSON.parse(SV.base);
    SV.spotSel = SV.rec.spots.length ? 0 : -1;
    SV.said = { text: "Reverted unsaved changes.", bad: false };
  }
  if (!didSwitch && SV.editing && SV.rec) svSyncGame();
  svBadge();
  svShow();
  touch();
}

function svReload() {
  if (SV.busy) return;
  svDisarm();
  SV.said = null;
  SV.conflict = false;
  delete SV.drafts[SV.mapName];
  svLoad(false);
}

function svUnmountGates() {
  svGatesMounted = false;
  if ((typeof EM === "undefined" || !EM.open) && typeof gedMount === "function" && typeof GED !== "undefined" && GED.mode === "silver") {
    gedMount(null);
  }
}

function svClose() {
  if (!SV.open) return;
  svStopEdit(true, false);
  svDisarm();
  SV.open = false;
  SV.switchMode = false;
  svUnmountGates();
  svShow();
  if (typeof touch === "function") touch();
}

function svToggle() {
  const next = !SV.open;
  if (next) {
    if (typeof EM !== "undefined" && EM.open && $("em-btn")) $("em-btn").click();
    if (typeof gsClose === "function") gsClose();
    SV.open = true;
    const curMap = typeof S !== "undefined" && S.map ? S.map.name : "";
    if (!curMap || SV.mapName !== curMap || SV.roomsWhy) svLoad(true);
    else { svShow(); touch(); }
  } else {
    svClose();
  }
}

function svPill(text, cls, title) {
  return el("span", { className: "sv-pill " + (cls || ""), textContent: text, title: title || "" });
}

function svUsedTargets() {
  const gates = new Set();
  const chests = new Set();
  for (const r of Object.values(SV.rooms || {})) {
    if (!r || !r.target) continue;
    if (r.target.kind === "gate" && r.target.gate_id) gates.add(r.target.gate_id);
    if (r.target.kind === "chest" && r.target.chest_hash) chests.add(String(r.target.chest_hash));
  }
  return { gates, chests };
}

function svHelpBox() {
  return el("div", { id: "sv-help", className: "gs-help" },
    el("h4", { textContent: "Sources" }),
    el("ul", {},
      el("li", {},
        el("b", { textContent: "Reads from: " }),
        el("code", { textContent: "RomFS" }),
        el("span", { textContent: ", " }),
        el("code", { textContent: "<longshot_mod>/data/{silver_rupee_rooms,gates}.json" }),
        el("span", { textContent: " (+ live Longshot via " }),
        el("code", { textContent: "ls4ctl.py" }),
        el("span", { textContent: ")" })
      ),
      el("li", {},
        el("b", { textContent: "Writes to: " }),
        el("code", { textContent: "<longshot_mod>/data/{silver_rupee_rooms,gates}.json" })
      )
    ),
    el("h4", { textContent: "Gates in SR" }),
    el("ul", {},
      el("li", {},
        el("span", { textContent: "Edit custom gates (walls, trigger zone, place name, held state, or create a new gate) and inspect vanilla gates directly inside SR, then click Use as SR target without leaving this panel." })
      )
    )
  );
}

function svHeader(box) {
  const n = Object.keys(SV.rooms || {}).length;
  const hbtn = el("button", {
    type: "button",
    id: "sv-help-btn",
    className: "gs-help-btn" + (SV.helpOpen ? " on" : ""),
    textContent: "?",
    title: "Reads from: RomFS, <longshot_mod>/data/{silver_rupee_rooms,gates}.json (+ live Longshot via ls4ctl.py); Writes to: <longshot_mod>/data/{silver_rupee_rooms,gates}.json"
  });
  hbtn.addEventListener("click", () => { SV.helpOpen = !SV.helpOpen; svShow(); });
  box.append(el("div", { className: "sv-head" }, el("h3", { textContent: "Silver Rupee Rooms" }), hbtn));
  if (SV.helpOpen) box.append(svHelpBox());
  box.append(el("div", { className: "row" },
    el("b", { textContent: SV.mapName || "No map open" }),
    el("span", { className: "soft", textContent: SV.mapName ? `${n} room${n === 1 ? "" : "s"} on this map` : "Pick a map to author silver rupee rooms." })
  ));
  if (SV.roomsWhy) box.append(el("div", { className: SV.roomsWhy.startsWith("loading") ? "soft" : "warn", textContent: SV.roomsWhy }));
  if (SV.targetsWhy) box.append(el("div", { className: "warn", textContent: SV.targetsWhy }));
  if (SV.targets && SV.targets.game_open === false && SV.targets.why) {
    box.append(el("div", { className: "soft", textContent: `Chests unavailable: ${SV.targets.why}` }));
  }
  if (!SV.mapName) return;
  const q = el("input", { type: "search", id: "sv-q", placeholder: "Search rooms, gates or chests", value: SV.pickQ, style: "width:100%; margin-top:6px" });
  q.addEventListener("input", () => { SV.pickQ = q.value; svShow(); });
  box.append(q);
}

function svPicker(box) {
  const q = SV.pickQ.trim().toLowerCase();
  const roomEntries = Object.entries(SV.rooms || {}).sort((a, b) => (a[1].id || 0) - (b[1].id || 0) || a[0].localeCompare(b[0]));
  const filteredRooms = roomEntries.filter(([k, r]) => {
    if (!q) return true;
    const t = r.target || {};
    return [k, r.label, t.gate_id, t.chest_hash].some(x => String(x || "").toLowerCase().includes(q));
  });
  const list = el("div", { id: "sv-list" });
  if (!filteredRooms.length) {
    list.append(el("div", { className: "soft", style: "padding:5px 7px", textContent: roomEntries.length ? "no room matches" : "no silver rupee rooms on this map yet" }));
  }
  for (const [k, r] of filteredRooms) {
    const on = SV.key === k && !SV.isNew;
    const item = el("div", { className: "sv-item" + (on ? " on" : ""), title: k });
    const left = el("div", { className: "sv-name" }, el("div", { textContent: r.label || k }), el("div", { className: "soft", style: "font-size:11px", textContent: k }));
    const tags = el("div", { className: "sv-tags" });
    const kind = r.target && r.target.kind === "gate" ? "gate" : "chest";
    tags.append(svPill(kind, kind));
    const sc = Array.isArray(r.spots) ? r.spots.length : 0;
    tags.append(svPill(`${sc}/5`, sc === 5 ? "ok" : "warn"));
    tags.append(svPill(r.timed ? `${r.seconds}s` : "untimed", r.timed ? "timed" : "dim"));
    if (r.shuffle) tags.append(svPill("shuffle", "ok"));
    if (r.enabled === false) tags.append(svPill("off", "bad"));
    item.append(left, tags);
    item.addEventListener("click", () => svSelectRoom(k, false));
    list.append(item);
  }
  box.append(list);

  const gatesObj = (SV.targets && SV.targets.gates) || {};
  const gateEntries = Object.entries(gatesObj).sort((a, b) => {
    const ae = a[0].startsWith("extra/") ? 0 : 1, be = b[0].startsWith("extra/") ? 0 : 1;
    return ae - be || a[0].localeCompare(b[0]);
  });
  const chests = (SV.targets && Array.isArray(SV.targets.chests)) ? SV.targets.chests : [];
  const det = el("details", { className: "sv-targets-box", open: SV.targetsOpen || SV.isNew || !roomEntries.length });
  det.addEventListener("toggle", () => { SV.targetsOpen = det.open; });
  det.append(el("summary", { textContent: `New room from target (${gateEntries.length} gate${gateEntries.length === 1 ? "" : "s"}, ${chests.length} chest${chests.length === 1 ? "" : "s"})` }));

  const chips = el("div", { className: "row sv-filters" });
  for (const [f, label] of [["all", "All"], ["gates", `Gates (${gateEntries.length})`], ["chests", `Chests (${chests.length})`]]) {
    const b = el("button", { className: "dt-chip" + (SV.targetFilter === f ? " on" : ""), textContent: label });
    b.addEventListener("click", () => { SV.targetFilter = f; svShow(); });
    chips.append(b);
  }
  det.append(chips);

  const used = svUsedTargets();
  const tlist = el("div", { id: "sv-targets" });
  let shown = 0;

  if (SV.targetFilter !== "chests") {
    for (const [gid, g] of gateEntries) {
      const label = svGateLabel(gid, g);
      if (q && ![gid, label, g.module || ""].some(x => String(x).toLowerCase().includes(q))) continue;
      shown++;
      const pos = svGatePos(gid, g);
      const on = SV.isNew && SV.rec && SV.rec.target && SV.rec.target.kind === "gate" && SV.rec.target.gate_id === gid;
      const item = el("div", { className: "sv-item" + (on ? " on" : ""), title: gid });
      const left = el("div", { className: "sv-name" }, el("div", { textContent: label }), el("div", { className: "soft", style: "font-size:11px", textContent: gid + (g.room !== null && g.room !== undefined ? ` (room ${g.room})` : "") }));
      const acts = el("div", { className: "sv-tags" }, svPill("gate", "gate"));
      if (used.gates.has(gid)) acts.append(svPill("used", "dim"));
      if (pos) {
        const fb = el("button", { textContent: "Focus", title: "Focus camera on gate" });
        fb.addEventListener("click", ev => { ev.stopPropagation(); svFocus(pos); });
        const wb = el("button", { textContent: "Warp", className: "warpbtn", title: "Warp Link to gate" });
        wb.addEventListener("click", ev => { ev.stopPropagation(); svWarp(pos); });
        acts.append(fb, wb);
      }
      item.append(left, acts);
      item.addEventListener("click", () => svNewFromGate(gid, g));
      tlist.append(item);
    }
  }

  if (SV.targetFilter !== "gates") {
    for (const c of chests) {
      const label = svChestLabel(c);
      if (q && ![c.hash, c.gyaml, label].some(x => String(x || "").toLowerCase().includes(q))) continue;
      shown++;
      const on = SV.isNew && SV.rec && SV.rec.target && SV.rec.target.kind === "chest" && SV.rec.target.chest_hash === String(c.hash);
      const item = el("div", { className: "sv-item" + (on ? " on" : ""), title: c.hash });
      const left = el("div", { className: "sv-name" }, el("div", { textContent: label }), el("div", { className: "soft", style: "font-size:11px", textContent: `${c.gyaml} | ${c.hash}${c.room !== null && c.room !== undefined ? ` (room ${c.room})` : ""}` }));
      const acts = el("div", { className: "sv-tags" }, svPill("chest", "chest"));
      if (used.chests.has(String(c.hash))) acts.append(svPill("used", "dim"));
      if (Array.isArray(c.pos)) {
        const fb = el("button", { textContent: "Focus", title: "Focus camera on chest" });
        fb.addEventListener("click", ev => { ev.stopPropagation(); svFocus(c.pos); });
        const wb = el("button", { textContent: "Warp", className: "warpbtn", title: "Warp Link to chest" });
        wb.addEventListener("click", ev => { ev.stopPropagation(); svWarp(c.pos); });
        acts.append(fb, wb);
      }
      item.append(left, acts);
      item.addEventListener("click", () => svNewFromChest(c));
      tlist.append(item);
    }
  }

  if (!shown) tlist.append(el("div", { className: "soft", style: "padding:5px 7px", textContent: "no matching gate or chest targets" }));
  det.append(tlist);
  box.append(det);
}

function svNumInput(val, step, onVal, opt) {
  const o = opt || {};
  const inp = el("input", {
    type: "number",
    step: String(step),
    value: val === null || val === undefined ? "" : String(val),
    placeholder: o.placeholder || "",
    style: `width:${o.w || "6.0em"}`
  });
  if (o.min !== undefined) inp.min = String(o.min);
  if (o.max !== undefined) inp.max = String(o.max);
  if (o.key) inp.dataset.svf = o.key;
  inp.addEventListener("input", () => {
    if (o.allowEmpty && inp.value.trim() === "") { onVal(null); return; }
    const x = parseFloat(inp.value);
    if (Number.isFinite(x)) onVal(x);
  });
  return inp;
}

function svSpotCard(rec, s, i) {
  const card = el("div", { className: "sv-spot" + (SV.spotSel === i ? " on" : "") });
  card.addEventListener("click", ev => {
    if (ev.target === card || ev.target.tagName === "B") {
      SV.spotSel = i;
      svShow();
      touch();
    }
  });
  const coords = [0, 1, 2].map(a => svNumInput(s[a], 0.1, x => {
    rec.spots[i][a] = svR3(x);
    svBadge();
    touch();
    if (SV.editing) svSyncGame();
  }, { w: "5.8em", key: `sp:${i}:${a}` }));
  const rm = el("button", { textContent: "Remove", title: "Remove this spot" });
  rm.addEventListener("click", () => {
    rec.spots.splice(i, 1);
    if (SV.spotSel >= rec.spots.length) SV.spotSel = rec.spots.length - 1;
    svBadge();
    svShow();
    touch();
    if (SV.editing) svSyncGame();
  });
  const fb = el("button", { textContent: "Focus" });
  fb.addEventListener("click", () => { SV.spotSel = i; svFocus(s); svShow(); });
  const wb = el("button", { textContent: "Warp", className: "warpbtn", title: "Warp Link to this spot" });
  wb.addEventListener("click", () => svWarp(s));
  card.append(
    el("div", { className: "row", style: "margin-top:0" }, el("b", { textContent: `#${i + 1}` }), ...coords),
    el("div", { className: "row" }, fb, wb, rm)
  );
  return card;
}

function svInspector(box) {
  const rec = SV.rec;
  if (!rec) {
    box.append(el("div", { className: "soft", style: "margin-top:10px", textContent: "Select an existing room above or pick a gate/chest target to begin." }));
    return;
  }
  box.append(el("h3", { textContent: SV.isNew ? "New Room Draft" : "Selected Room", style: "margin-top:10px" }));

  const editBar = el("div", { className: "sv-editbar" + (SV.editing ? " on" : "") });
  const editBtn = el("button", {
    id: "sv-edit-btn",
    className: SV.editing ? "on" : "",
    disabled: SV.busy,
    textContent: SV.editing ? "Stop silver rupee editing mode" : "Silver rupee editing mode"
  });
  editBtn.addEventListener("click", () => { if (SV.editing) svStopEdit(false, false); else svStartEdit(); });
  editBar.append(editBtn, el("span", { className: "soft", textContent: SV.editing ? "Polling 250ms: L captures spot, R sets switch" : "Off" }));
  box.append(editBar);

  const dl = el("dl", { className: "sv-dl" });
  if (SV.isNew) {
    const slugNow = SV.key.includes("/") ? SV.key.split("/")[1] : SV.key;
    const slugInp = el("input", { type: "text", id: "sv-slug", value: slugNow, placeholder: "room_slug", style: "width:100%" });
    slugInp.dataset.svf = "slug";
    slugInp.addEventListener("input", () => {
      SV.key = `${rec.map}/${slugInp.value.trim()}`;
      svBadge();
    });
    dl.append(el("dt", { textContent: "Key" }), el("dd", {}, el("div", { className: "row", style: "margin-top:0; flex-wrap:nowrap" }, el("span", { className: "soft", textContent: `${rec.map}/` }), slugInp)));
  } else {
    dl.append(el("dt", { textContent: "Key" }), el("dd", { textContent: SV.key }));
    if (rec.id !== undefined && rec.id !== null) dl.append(el("dt", { textContent: "ID" }), el("dd", { textContent: String(rec.id) }));
  }
  const tgt = rec.target || {};
  const tgtText = tgt.kind === "gate"
    ? `gate: ${tgt.gate_id}${tgt.shutter_hash ? ` (shutter ${tgt.shutter_hash})` : ""}${tgt.lock ? ` [${tgt.lock}]` : ""}`
    : `chest: ${tgt.chest_hash}`;
  dl.append(el("dt", { textContent: "Target" }), el("dd", { textContent: tgtText }));
  box.append(dl);

  const tpos = svTargetPos(rec);
  if (tpos) {
    const tf = el("button", { textContent: "Focus target" });
    tf.addEventListener("click", () => svFocus(tpos));
    const tw = el("button", { textContent: "Warp Link to target", className: "warpbtn" });
    tw.addEventListener("click", () => svWarp(tpos));
    box.append(el("div", { className: "row" }, tf, tw, el("span", { className: "soft", textContent: svTwo(tpos) })));
  }

  const form = el("div", { className: "sv-form" });
  const lbl = el("input", { type: "text", id: "sv-label", value: rec.label, placeholder: "Unique room label", style: "flex:1" });
  lbl.dataset.svf = "label";
  lbl.addEventListener("input", () => { rec.label = lbl.value; svBadge(); });
  form.append(el("div", { className: "row" }, el("span", { className: "soft", style: "min-width:58px", textContent: "Label" }), lbl));

  const rmInp = svNumInput(rec.room, 1, x => { rec.room = x === null ? null : Math.trunc(x); svBadge(); }, { w: "5.5em", min: 0, allowEmpty: true, placeholder: "null", key: "room" });
  const secInp = svNumInput(rec.seconds, 1, x => { rec.seconds = x; svBadge(); }, { w: "5.5em", min: SV_MIN_SECONDS, max: SV_MAX_SECONDS, key: "seconds" });
  form.append(el("div", { className: "row" },
    el("span", { className: "soft", style: "min-width:58px", textContent: "Room" }), rmInp,
    el("span", { className: "soft", style: "margin-left:8px", textContent: "Seconds (10-300)" }), secInp
  ));

  const mkCheck = (text, checked, onChange) => {
    const cb = el("input", { type: "checkbox", checked });
    cb.addEventListener("change", () => onChange(cb.checked));
    return el("label", {}, cb, el("span", { textContent: text }));
  };
  form.append(el("div", { className: "row", style: "gap:14px" },
    mkCheck("Timed", !!rec.timed, v => {
      rec.timed = v;
      if (!v) SV.switchMode = false;
      svBadge();
      svShow();
      touch();
      if (SV.editing) svSyncGame();
    }),
    mkCheck("Shuffle", !!rec.shuffle, v => { rec.shuffle = v; svBadge(); }),
    mkCheck("Enabled", rec.enabled !== false, v => { rec.enabled = v; svBadge(); })
  ));
  box.append(form);

  box.append(el("h3", { textContent: "Timer Switch", style: "margin-top:10px" }));
  if (!rec.timed) {
    box.append(el("div", { className: "soft", textContent: "Turn on Timed to place a floor switch (optional, defaults beside target if left null)." }));
  } else {
    const swRow = el("div", { className: "row" });
    const swPickBtn = el("button", { className: "dt-chip" + (SV.switchMode ? " on" : ""), textContent: SV.switchMode ? "Click floor on map... (Esc cancels)" : "Place switch on map" });
    swPickBtn.addEventListener("click", () => { SV.switchMode = !SV.switchMode; svShow(); touch(); });
    swRow.append(swPickBtn);
    if (rec.switch) {
      const clr = el("button", { textContent: "Clear switch" });
      clr.addEventListener("click", () => { rec.switch = null; svBadge(); svShow(); touch(); if (SV.editing) svSyncGame(); });
      swRow.append(clr);
    }
    box.append(swRow);
    if (rec.switch && Array.isArray(rec.switch.pos)) {
      const swPos = [0, 1, 2].map(a => svNumInput(rec.switch.pos[a], 0.1, x => {
        rec.switch.pos[a] = svR3(x);
        svBadge();
        touch();
        if (SV.editing) svSyncGame();
      }, { w: "5.5em", key: `sw:${a}` }));
      const swYaw = svNumInput(rec.switch.yaw ?? 0, 0.1, x => {
        rec.switch.yaw = svR6(x);
        svBadge();
        touch();
        if (SV.editing) svSyncGame();
      }, { w: "6.0em", key: "sw:yaw" });
      const sf = el("button", { textContent: "Focus" });
      sf.addEventListener("click", () => svFocus(rec.switch.pos));
      const sw = el("button", { textContent: "Warp", className: "warpbtn" });
      sw.addEventListener("click", () => svWarp(rec.switch.pos));
      box.append(el("div", { className: "sv-spot" },
        el("div", { className: "row", style: "margin-top:0" }, el("b", { textContent: "SW" }), ...swPos),
        el("div", { className: "row" }, el("span", { className: "soft", textContent: "yaw (rad)" }), swYaw, sf, sw)
      ));
    } else {
      box.append(el("div", { className: "soft", style: "margin-top:4px", textContent: "No switch set yet (press R in editing mode or click Place switch on map)." }));
    }
  }

  box.append(el("h3", { textContent: `Spots (${rec.spots.length} / ${SV_MAX_SPOTS})`, style: "margin-top:10px" }));
  rec.spots.forEach((s, i) => box.append(svSpotCard(rec, s, i)));
  if (rec.spots.length < SV_MAX_SPOTS) {
    box.append(el("div", { className: "soft", style: "margin-top:4px", textContent: `Need ${SV_MAX_SPOTS - rec.spots.length} more spot(s). Start editing mode and press L in-game.` }));
  }
}

function svFoot(box) {
  const dirty = svDirty();
  const foot = box || el("div", { className: "sv-foot" });
  foot.replaceChildren();
  if (SV.said) foot.append(el("div", { className: (SV.said.bad ? "warn" : "soft") + " sv-said", textContent: SV.said.text }));
  const spotsOk = !!SV.rec && SV.rec.spots.length === SV_MAX_SPOTS;
  const save = el("button", {
    id: "sv-save-btn",
    className: "on",
    textContent: SV.isNew ? "Create & Save" : `Save${dirty ? " *" : ""}`,
    disabled: SV.busy || !SV.rec || !spotsOk,
    title: spotsOk ? "Save to silver_rupee_rooms.json (Ctrl+S)" : "Need 5 spots before saving"
  });
  save.addEventListener("click", svSave);
  const rev = el("button", {
    id: "sv-revert-btn",
    className: SV.armed ? "sv-arm" : "",
    textContent: SV.armed ? (SV.isNew ? "Confirm Discard?" : "Confirm Revert?") : (SV.isNew ? "Discard" : "Revert"),
    disabled: SV.busy || !dirty
  });
  rev.addEventListener("click", svRevertClick);
  const reload = el("button", {
    id: "sv-reload-btn",
    textContent: "Reload",
    disabled: SV.busy || (dirty && !SV.conflict),
    title: "Re-read silver_rupee_rooms.json and targets from disk"
  });
  reload.addEventListener("click", svReload);
  foot.append(el("div", { className: "row" }, save, rev, reload));
  return foot;
}

function svEnsureSections(panel) {
  const ch = panel.children || [];
  if (!svTopEl || (ch.length === 0 && !$("sv-top"))) svTopEl = el("div", { id: "sv-top" });
  if (!svGatesEl || (ch.length === 0 && !$("sv-gates"))) svGatesEl = el("div", { id: "sv-gates" });
  if (!svInspEl || (ch.length === 0 && !$("sv-insp"))) svInspEl = el("div", { id: "sv-insp" });
  if (!svFootEl) svFootEl = el("div", { className: "sv-foot" });
  if (ch.length !== 4 || ch[0] !== svTopEl || ch[1] !== svGatesEl || ch[2] !== svInspEl || ch[3] !== svFootEl) {
    panel.replaceChildren(svTopEl, svGatesEl, svInspEl, svFootEl);
  }
}

function svShow() {
  const btn = $("sv-btn"), panel = $("sv-panel");
  if (!btn || !panel) return;
  btn.classList.toggle("on", SV.open);
  panel.className = SV.open ? "open" : "";
  svBadge();
  if (!SV.open) return;
  const act = typeof document !== "undefined" ? document.activeElement : null;
  const keep = panel.scrollTop;
  const qFocus = !!act && act.id === "sv-q";
  const inPanel = !!act && typeof panel.contains === "function" && panel.contains(act);
  const fk = inPanel && act.dataset ? act.dataset.svf || "" : "";
  if (!SV.mapName) {
    svUnmountGates();
    svTopEl = null;
    svGatesEl = null;
    svInspEl = null;
    svFootEl = null;
    panel.replaceChildren();
    svHeader(panel);
    if (panel.scrollTop !== keep) panel.scrollTop = keep;
    return;
  }
  const gedKeepFocus = !!act && (
    act.id === "ged-new-name" ||
    act.id === "ged-name" ||
    (!!svGatesEl && typeof svGatesEl.contains === "function" && svGatesEl.contains(act) && svTyping(act))
  );
  svEnsureSections(panel);
  svTopEl.replaceChildren();
  svHeader(svTopEl);
  svPicker(svTopEl);
  svInspEl.replaceChildren();
  svInspector(svInspEl);
  svFoot(svFootEl);
  const alreadyMounted = typeof GED !== "undefined"
    ? GED.host === svGatesEl && GED.mode === "silver"
    : svGatesMounted;
  if (typeof gedMount === "function" && !(alreadyMounted && gedKeepFocus)) {
    gedMount(svGatesEl, { mode: "silver", onUseForSilver: gid => svUseGateAsTarget(gid) });
    svGatesMounted = true;
  }
  if (panel.scrollTop !== keep) panel.scrollTop = keep;
  if (qFocus) {
    const i = $("sv-q");
    if (i) {
      i.focus();
      if (typeof i.setSelectionRange === "function") i.setSelectionRange(i.value.length, i.value.length);
    }
  } else if (fk && typeof panel.querySelectorAll === "function") {
    const f = Array.from(panel.querySelectorAll("[data-svf]")).find(x => x.dataset.svf === fk);
    if (f) f.focus();
  }
}

function svRing(F, g, at, r, colour, dash) {
  const k = devicePixelRatio, pts = [];
  for (let i = 0; i <= 48; i++) {
    const a = i / 48 * Math.PI * 2;
    const p = project(F, [at[0] + Math.sin(a) * r, at[1] + 0.1, at[2] + Math.cos(a) * r]);
    if (!p) return;
    pts.push(p);
  }
  g.setLineDash(dash ? [6 * k, 4 * k] : []);
  g.strokeStyle = colour;
  g.lineWidth = 2 * k;
  g.beginPath();
  pts.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1]));
  g.stroke();
  g.setLineDash([]);
}

function svDiamond(g, p, s, colour) {
  g.fillStyle = colour;
  g.strokeStyle = "#000";
  g.lineWidth = devicePixelRatio;
  g.beginPath();
  g.moveTo(p[0], p[1] - s);
  g.lineTo(p[0] + s, p[1]);
  g.lineTo(p[0], p[1] + s);
  g.lineTo(p[0] - s, p[1]);
  g.closePath();
  g.fill();
  g.stroke();
}

function svSquare(g, p, s, colour) {
  g.fillStyle = colour;
  g.strokeStyle = "#000";
  g.lineWidth = devicePixelRatio;
  g.beginPath();
  g.rect(p[0] - s, p[1] - s, 2 * s, 2 * s);
  g.fill();
  g.stroke();
}

function svText(g, p, t, colour, boxes) {
  const k = devicePixelRatio, x = p[0] + 10 * k, h = 14 * k;
  g.font = `bold ${11 * k}px system-ui, sans-serif`;
  g.textAlign = "left";
  g.textBaseline = "middle";
  const w = g.measureText(t).width + 4 * k;
  let y = p[1];
  if (boxes) {
    for (let n = 0; n < 12 && boxes.some(b => x < b.x + b.w && b.x < x + w && Math.abs(b.y - y) < h); n++) y += 16 * k;
    boxes.push({ x, y, w });
    if (y !== p[1]) {
      g.strokeStyle = colour;
      g.lineWidth = k;
      g.beginPath();
      g.moveTo(p[0] + 5 * k, p[1]);
      g.lineTo(x - 2 * k, y);
      g.stroke();
    }
  }
  g.lineWidth = 3 * k;
  g.strokeStyle = "#000";
  g.fillStyle = colour;
  g.strokeText(t, x, y);
  g.fillText(t, x, y);
}

function drawSilver(F, g) {
  if (!SV.open || !S.map || !SV.rec) return;
  const k = devicePixelRatio;
  const boxes = [];
  const tpos = svTargetPos(SV.rec);
  const tp = tpos ? project(F, tpos) : null;
  if (tpos) {
    svRing(F, g, tpos, 1.8, SV_TARGET_COLOR, true);
    if (tp) {
      g.strokeStyle = SV_TARGET_COLOR;
      g.lineWidth = 2 * k;
      g.beginPath();
      g.arc(tp[0], tp[1], 11 * k, 0, 7);
      g.stroke();
      svText(g, tp, SV.rec.label || SV.key || "Target", SV_TARGET_COLOR, boxes);
    }
  }
  (SV.rec.spots || []).forEach((s, i) => {
    const p = project(F, s);
    if (!p) return;
    if (tp) {
      g.setLineDash([5 * k, 5 * k]);
      g.strokeStyle = "#7ce8ff66";
      g.lineWidth = 1.5 * k;
      g.beginPath();
      g.moveTo(tp[0], tp[1]);
      g.lineTo(p[0], p[1]);
      g.stroke();
      g.setLineDash([]);
    }
    svDiamond(g, p, (SV.spotSel === i ? 9 : 7) * k, SV_SPOT_COLOR);
    if (SV.spotSel === i) {
      g.strokeStyle = "#fff";
      g.lineWidth = 2 * k;
      g.beginPath();
      g.arc(p[0], p[1], 13 * k, 0, 7);
      g.stroke();
    }
    svText(g, p, String(i + 1), SV_SPOT_COLOR, boxes);
  });
  if (SV.rec.timed && SV.rec.switch && Array.isArray(SV.rec.switch.pos)) {
    const sp = project(F, SV.rec.switch.pos);
    if (sp) {
      svSquare(g, sp, 7.5 * k, SV_SWITCH_COLOR);
      svText(g, sp, "SW", SV_SWITCH_COLOR, boxes);
    }
  }
}

function svPickMarker(x, y) {
  if (!SV.open || !S.map || !SV.rec) return null;
  const F = frame();
  let best = null;
  let bd = 12 * devicePixelRatio;
  (SV.rec.spots || []).forEach((s, i) => {
    const p = project(F, s);
    if (!p) return;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d < bd) { bd = d; best = { spot: i }; }
  });
  if (SV.rec.timed && SV.rec.switch && Array.isArray(SV.rec.switch.pos)) {
    const sp = project(F, SV.rec.switch.pos);
    if (sp) {
      const d = Math.hypot(sp[0] - x, sp[1] - y);
      if (d < bd) { bd = d; best = { isSwitch: true }; }
    }
  }
  return best;
}

function svClick(x, y, shift) {
  if (!SV.open || !S.map || !SV.rec) return false;
  if (SV.switchMode && !shift && !SV.busy) {
    if (!SV.rec.timed) {
      SV.switchMode = false;
      svSay("turn on Timed first", true);
      return true;
    }
    const h = pickHit(x, y);
    if (!h) {
      svSay("No ground under that click (the Collision layer must be on).", true);
      return true;
    }
    const pos = [svR3(h.at[0]), svR3(h.at[1]), svR3(h.at[2])];
    const yaw = SV.rec.switch && Number.isFinite(Number(SV.rec.switch.yaw)) ? svR6(Number(SV.rec.switch.yaw)) : 0;
    SV.rec = { ...SV.rec, switch: { pos, yaw } };
    SV.switchMode = false;
    svSay("Placed switch at " + svTwo(pos));
    if (SV.editing) svSyncGame();
    touch();
    return true;
  }
  const hit = svPickMarker(x, y);
  if (!hit) return false;
  if (hit.spot !== undefined) {
    SV.spotSel = hit.spot;
    svShow();
    touch();
    return true;
  }
  if (hit.isSwitch && SV.rec.switch) {
    svSay("Switch at " + svTwo(SV.rec.switch.pos));
    touch();
    return true;
  }
  return false;
}

function svInit() {
  const btn = $("sv-btn");
  if (btn) btn.addEventListener("click", svToggle);
  const emBtn = $("em-btn");
  if (emBtn) emBtn.addEventListener("click", () => { if (typeof EM !== "undefined" && EM.open && SV.open) svClose(); });
  const gsBtn = $("gs-btn");
  if (gsBtn) gsBtn.addEventListener("click", () => { if (typeof GS !== "undefined" && GS.open && SV.open) svClose(); });
  document.addEventListener("keydown", e => {
    if (!SV.open || (document.body.dataset.tab || "map") !== "map") return;
    const k = (e.key || "").toLowerCase(), mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && k === "s") {
      e.preventDefault();
      const a = document.activeElement;
      if (a && svTyping(a)) a.blur();
      if (!SV.rec) svSay("Select or create a silver rupee room first.", true);
      else if (SV.rec.spots.length !== SV_MAX_SPOTS) svSay(`Need ${SV_MAX_SPOTS} spots before saving (have ${SV.rec.spots.length}).`, true);
      else svSave();
      return;
    }
    if (!svTyping(e.target) && !mod && !e.altKey && e.key === "Escape" && SV.switchMode) {
      SV.switchMode = false;
      svShow();
      touch();
    }
  });
  if (typeof MutationObserver !== "undefined" && document.body) {
    const obs = new MutationObserver(() => {
      if ((document.body.dataset.tab || "map") !== "map" && SV.editing) svStopEdit(false, false);
    });
    obs.observe(document.body, { attributes: true, attributeFilter: ["data-tab"] });
  }
  window.addEventListener("beforeunload", e => {
    if (SV.editing) svStopEdit(true, false);
    if (svAnyDirty()) { e.preventDefault(); e.returnValue = ""; }
  });
}

if (typeof document !== "undefined" && typeof window !== "undefined" && typeof $ === "function") svInit();
