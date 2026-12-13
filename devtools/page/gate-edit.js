"use strict";
const GED = { ver: "", revs: {}, recs: {}, off: "", drag: null, add: null, down: null, mouse: null, raf: 0, msg: "", busy: false, chk: {}, asking: false, mg: "", mgDown: null, nw: null, nwDown: null, nwMsg: "", host: null, mode: "enemies", onUseForSilver: null, loadSeq: 0, loadingFor: "" };
const GED_BAD = "#ff4d4d";
let gedWrapEl = null;
let gedNewEl = null;
const gedR = v => Math.round(v * 100) / 100;
const gedCopy = w => JSON.parse(JSON.stringify(w));
const gedAt = e => { const C = $("gl"), b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
const gedTyping = e => /^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "") || !!(e.target || {}).isContentEditable;
const gedMapName = () => (typeof S !== "undefined" && S.map ? S.map.name : "");
function gedActive() {
  const m = gedMapName();
  if (!m) return false;
  if (GED.mode === "enemies") return !!EM.open && m === EM.name;
  if (GED.mode === "silver") return typeof SV !== "undefined" && !!SV.open && EM.name === m;
  return false;
}
function gedGatesVisible() {
  const m = gedMapName();
  if (!m) return false;
  if (EM.open && EM.gshow && m === EM.name) return true;
  if (GED.mode === "silver" && typeof SV !== "undefined" && SV.open && EM.name === m) return true;
  return false;
}
function gedMatchesMap(id, rec, mapName) {
  if (!rec || !mapName) return false;
  const fam = undoBase(mapName);
  const gm = rec.map || "";
  if (!gm) return false;
  if (gm !== mapName && gm !== fam && undoBase(gm) !== mapName) return false;
  if (mapName !== fam) {
    const slash = id.indexOf("/");
    if (slash > 0) {
      const prefix = id.slice(0, slash);
      if (undoBase(prefix) === fam && prefix !== fam && prefix !== mapName) return false;
    }
    if (rec.barrier && rec.barrier.map) return rec.barrier.map === mapName;
  }
  return true;
}
function gedAllGates() {
  const mapName = gedMapName() || EM.name;
  const out = [];
  const seen = new Set();
  for (const gt of EM.gates || []) {
    if (!gt || !gt.id || seen.has(gt.id)) continue;
    seen.add(gt.id);
    out.push(gt);
  }
  const extra = [];
  for (const [id, rec] of Object.entries(GED.recs || {})) {
    if (seen.has(id) || !gedMatchesMap(id, rec, mapName)) continue;
    if (id.startsWith("extra/") && (!rec.barrier || rec.barrier.map !== mapName)) continue;
    seen.add(id);
    extra.push(gedRow(id, rec));
  }
  extra.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  return out.concat(extra);
}
function gedSel() {
  if (!gedGatesVisible()) return null;
  return gedAllGates().find(g => g.id === EM.gsel) || null;
}
function gedPlaneY(gt) {
  const ys = (gt.walls || []).flatMap(w => [w[0][1], w[1][1]]);
  return ys.length ? ys.reduce((a, b) => a + b, 0) / ys.length : 0;
}
function gedPlane(x, y, py) {
  const F = frame(), dx = (x / F.w * 2 - 1) / F.ax, dy = (1 - y / F.h * 2) / F.k, D = add(add(F.f, F.r, dx), F.u, dy);
  if (Math.abs(D[1]) < 1e-9) return null;
  const t = (py - F.e[1]) / D[1];
  return t > 0 ? add(F.e, D, t) : null;
}
function gedGround(x, y, py) {
  return pickGround(x, y) || gedPlane(x, y, py);
}
const gedPoint = g => [gedR(g[0]), gedR(g[1]), gedR(g[2])];

const gedAxes = z => { const y = z.yaw || 0; return [[Math.cos(y), -Math.sin(y)], [Math.sin(y), Math.cos(y)]]; };
const GED_SIGNS = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
function gedInside(q, x, y) {
  let in_ = false;
  for (let i = 0, j = q.length - 1; i < q.length; j = i++) {
    if ((q[i][1] > y) !== (q[j][1] > y) && x < (q[j][0] - q[i][0]) * (y - q[i][1]) / (q[j][1] - q[i][1]) + q[i][0]) in_ = !in_;
  }
  return in_;
}

async function gedLoad(base, seq) {
  let nextVer = "", nextRevs = {}, nextRecs = {}, nextOff = "";
  try {
    const j = await get("/api/gates?map=" + encodeURIComponent(base));
    nextVer = j.version; nextRevs = j.revs; nextRecs = j.gates; nextOff = "";
  } catch (e) {
    nextOff = `Wall edits are off: ${e.message}`;
  }
  if (seq !== undefined && seq !== GED.loadSeq) return;
  GED.ver = nextVer; GED.revs = nextRevs; GED.recs = nextRecs; GED.off = nextOff;
  GED.drag = null; GED.add = null; GED.mg = ""; GED.mgDown = null; GED.msg = ""; GED.chk = {}; GED.nw = null; GED.nwDown = null; GED.nwMsg = "";
}
async function gedReload() {
  const m = EM.name || gedMapName();
  const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(m));
  EM.gates = gj.rows;
  await gedLoad(undoBase(m));
}
async function gedLoadMap(mapName) {
  if (!mapName) return;
  if (GED.loadingFor === mapName) return;
  GED.loadingFor = mapName;
  const seq = ++GED.loadSeq;
  const changed = EM.name !== mapName;
  EM.name = mapName;
  if (changed) {
    EM.gsel = "";
    EM.gates = [];
    EM.gwhy = "";
    if (EM.placementsFor !== mapName) {
      EM.baseRows = [];
      EM.fillRows = [];
      EM.previewRows = [];
      EM.previewDrop = new Set();
      if (typeof emSyncRows === "function") emSyncRows();
      EM.why = "";
    }
  }
  const base = undoBase(mapName);
  try {
    const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(mapName));
    if (seq !== GED.loadSeq || EM.name !== mapName) return;
    EM.gates = gj.rows || [];
    EM.gwhy = "";
  } catch (e) {
    if (seq !== GED.loadSeq || EM.name !== mapName) return;
    EM.gates = [];
    EM.gwhy = `Gates can't be read: ${e.message}`;
  }
  await gedLoad(base, seq);
  if (seq === GED.loadSeq && GED.loadingFor === mapName) GED.loadingFor = "";
  if (seq !== GED.loadSeq || EM.name !== mapName) return;
  gedRefresh();
  if (typeof touch === "function") touch();
}

async function gedCommit(id, patch, what) {
  const rec = GED.recs[id];
  if (!rec || !GED.ver) throw new Error(GED.off || "this gate's file entry was not read: reload the map");
  if (patch.walls && !patch.walls.length) throw new Error("a gate keeps at least one wall");
  const before = gedCopy(rec.barrier);
  const j = await post("/api/gates/edit", { op: "update", id, version: GED.ver, rev: GED.revs[id], record: { barrier: { ...rec.barrier, ...patch } } });
  GED.ver = j.version; GED.revs[id] = j.rev; GED.recs[id] = j.record;
  if (what && j.changed) undoPush(what, [{ kind: "gate", map: undoBase(EM.name || gedMapName()), id, before: { barrier: before }, after: { barrier: j.record.barrier }, rev: j.rev }]);
  return j.record.barrier;
}
async function gedRun(id, patch, what) {
  GED.busy = true;
  try {
    await gedCommit(id, patch, what);
    const gt = EM.gates.find(g => g.id === id);
    if (gt && GED.recs[id]) gedAssignRow(gt, id, GED.recs[id]);
    GED.msg = `Saved: ${what}.`;
  } catch (e) {
    let msg = `Not saved: ${e.message}`;
    try { await gedReload(); } catch (e2) { msg += ` (and the gates can't be re-read: ${e2.message})`; }
    GED.msg = msg;
  }
  GED.busy = false; emInfo(); touch();
}

const gedKey = z => [GED.ver, z.center[0], z.center[2], z.half[0], z.half[1], z.yaw || 0].join(",");
async function gedAsk(gt, key) {
  GED.asking = true;
  const z = gt.zone, q = `id=${encodeURIComponent(gt.id)}&center=${z.center[0]},${z.center[2]}&half=${z.half[0]},${z.half[1]}&yaw=${z.yaw || 0}`;
  try { GED.chk[gt.id] = { key, ...(await get("/api/gates/zone-check?" + q)) }; }
  catch (e) { GED.chk[gt.id] = { key, level: "error", text: `The zone was not checked: ${e.message}` }; }
  GED.asking = false; gedNote(); touch();
}
function gedWarn(gt) {
  if (!gt.zone || !GED.ver || !GED.recs[gt.id]) return null;
  const c = GED.chk[gt.id], key = gedKey(gt.zone);
  if ((!c || c.key !== key) && !GED.asking && !(GED.drag && !GED.drag.zone && GED.drag.id === gt.id)) gedAsk(gt, key);
  return c || null;
}
function gedNote() {
  const box = $("ged-zone-note") || gedById(gedWrapEl, "ged-zone-note"), gt = gedSel();
  if (!box || !gt || box.dataset.id !== gt.id) return;
  const c = GED.chk[gt.id], turned = !!(gt.zone && Math.abs(gt.zone.yaw || 0) > 1e-4);
  const bad = (c && c.level !== "ok") || turned;
  let text = c ? (c.level === "ok" ? "Zone: " + c.text : "Warning: " + c.text) : "Zone: checking...";
  if (turned && (!c || !/yaw/i.test(c.text || ""))) {
    const deg = Math.round((gt.zone.yaw || 0) * 180 / Math.PI);
    const warn = `Zone rotation (${deg} deg) is ignored by the randomizer; keep yaw 0.`;
    text = c ? `Warning: ${warn} ${c.text}` : `Warning: ${warn}`;
  }
  box.textContent = text;
  box.style.color = bad ? GED_BAD : "";
  box.className = bad ? "" : "soft";
}

function gedHandle(x, y) {
  const gt = gedSel();
  if (!gt || !GED.recs[gt.id]) return null;
  const F = frame(), lim = 10 * devicePixelRatio;
  let best = null, bd = lim;
  (gt.walls || []).forEach((w, wi) => [0, 1].forEach(end => {
    const p = project(F, w[end]); if (!p) return;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d < bd) { bd = d; best = { id: gt.id, wi, end, from: gedCopy(gt.walls), moved: false }; }
  }));
  if (best || !gt.zone) return best;
  const z = gt.zone, from = gedCopy(z), base = { id: gt.id, zone: true, from, moved: false };
  emZone(z).forEach((c, i) => {
    const p = project(F, c); if (!p) return;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d < bd) { bd = d; best = { ...base, mode: "corner", corner: i }; }
  });
  if (best || emPlacing() || emPick(x, y)) return best;
  const floor = emZone(z).map(c => project(F, c)), top = emZone(z).map(c => project(F, emUp(c, z.height)));
  if ((floor.every(Boolean) && gedInside(floor, x, y)) || (top.every(Boolean) && gedInside(top, x, y))) {
    const g = gedPlane(x, y, z.center[1]);
    if (g) return { ...base, mode: "move", start: g };
  }
  return null;
}
function gedZoneDrag(dr, g) {
  const gt = EM.gates.find(x => x.id === dr.id); if (!gt) return;
  const f = dr.from, z = gedCopy(f), [u, v] = gedAxes(f);
  if (dr.mode === "move") {
    z.center = [gedR(f.center[0] + g[0] - dr.start[0]), f.center[1], gedR(f.center[2] + g[2] - dr.start[2])];
  } else {
    const s = GED_SIGNS[(dr.corner + 2) % 4], o = [f.center[0] + s[0] * f.half[0] * u[0] + s[1] * f.half[1] * v[0], f.center[2] + s[0] * f.half[0] * u[1] + s[1] * f.half[1] * v[1]];
    const own = GED_SIGNS[dr.corner];
    let a = g[0] - o[0], b = g[2] - o[1];
    a = (Math.sign(a) || own[0]) * Math.max(Math.abs(a), 1); b = (Math.sign(b) || own[1]) * Math.max(Math.abs(b), 1);
    z.half = [gedR(Math.abs(a) / 2), gedR(Math.abs(b) / 2)];
    z.center = [gedR(o[0] + a / 2), f.center[1], gedR(o[1] + b / 2)];
  }
  z.yaw = 0;
  gt.zone = z; dr.moved = true;
}
function gedAddOff() { if (GED.add) { GED.add = null; GED.mouse = null; } }
function gedCancelTools() {
  if (GED.raf) { cancelAnimationFrame(GED.raf); GED.raf = 0; }
  if (GED.drag) {
    const gt = EM.gates.find(g => g.id === GED.drag.id);
    if (gt && GED.drag.from) {
      if (GED.drag.zone) gt.zone = gedCopy(GED.drag.from);
      else gt.walls = gedCopy(GED.drag.from);
    }
    GED.drag = null;
  }
  GED.down = null; GED.mouse = null;
  gedAddOff();
  GED.mg = ""; GED.mgDown = null;
  GED.nw = null; GED.nwDown = null; GED.nwMsg = "";
  GED.msg = "";
  if ($("ged-new") || gedNewEl) gedNewShow();
}
function gedMove() {
  GED.raf = 0;
  const m = GED.mouse; if (!m) return;
  const dr = GED.drag;
  if (dr && dr.zone) {
    const g = gedPlane(m[0], m[1], dr.from.center[1]);
    if (g) gedZoneDrag(dr, g);
  } else if (dr) {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const old = gt.walls[dr.wi][dr.end], g = gedGround(m[0], m[1], old[1]);
    if (!g) return;
    gt.walls[dr.wi][dr.end] = gedPoint(g); dr.moved = true;
  }
  touch();
}
function gedQueue(e) { GED.mouse = gedAt(e); if (!GED.raf) GED.raf = requestAnimationFrame(gedMove); }
const GED_WHAT = { move: "moved the trigger zone", corner: "resized the trigger zone" };

$("gl").addEventListener("pointerdown", e => {
  GED.down = [e.clientX, e.clientY, e.button];
  if (e.button !== 0 || GED.busy || GED.add || GED.nw || GED.mg || !gedGatesVisible()) return;
  const h = gedHandle(...gedAt(e));
  if (!h) return;
  GED.drag = h; emDown = null; GED.mouse = gedAt(e);
  try { $("gl").setPointerCapture(e.pointerId); } catch {}
  e.stopImmediatePropagation(); e.preventDefault(); $("gl").focus();
}, true);
$("gl").addEventListener("pointermove", e => {
  if (GED.drag || GED.add) gedQueue(e);
  if (GED.drag) e.stopImmediatePropagation();
}, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.down; GED.down = null;
  if (GED.drag) {
    const dr = GED.drag; GED.drag = null; emDown = null;
    e.stopImmediatePropagation();
    const gt = EM.gates.find(g => g.id === dr.id);
    if (gt && dr.moved && dr.zone) gedRun(dr.id, { zone: gedCopy(gt.zone) }, GED_WHAT[dr.mode]);
    else if (gt && dr.moved) gedRun(dr.id, { walls: gedCopy(gt.walls) }, `moved the ${dr.end ? "far" : "near"} end of wall ${dr.wi + 1}`);
    else touch();
    return;
  }
  const gt = GED.add && gedSel();
  if (GED.add && (!gt || gt.id !== GED.add.id)) { gedAddOff(); return; }
  if (!gt || !d || d[2] !== 0 || e.button !== 0 || Math.abs(e.clientX - d[0]) + Math.abs(e.clientY - d[1]) >= 4) return;
  e.stopImmediatePropagation(); emDown = null; drag = null;
  const [x, y] = gedAt(e), g = gedGround(x, y, GED.add.p1 ? GED.add.p1[1] : gedPlaneY(gt));
  if (!g) { GED.msg = "No floor there: click on the floor."; emInfo(); touch(); return; }
  if (!GED.add.p1) { GED.add.p1 = gedPoint(g); GED.msg = "Click the second end of the new wall."; emInfo(); touch(); return; }
  const p2 = gedPoint(g), p1 = GED.add.p1;
  if (Math.hypot(p2[0] - p1[0], p2[2] - p1[2]) < 0.1) { GED.msg = "That is the same spot: click somewhere else for the second end."; emInfo(); touch(); return; }
  gedAddOff();
  gedRun(gt.id, { walls: [...gedCopy(gt.walls), [p1, p2]] }, `added wall ${gt.walls.length + 1}`);
}, true);
window.addEventListener("keydown", e => {
  if (e.key !== "Escape" || gedTyping(e)) return;
  if (GED.add) { gedAddOff(); GED.msg = "Add wall cancelled."; emInfo(); touch(); }
  if (GED.drag && GED.drag.zone) {
    const gt = gedAllGates().find(g => g.id === GED.drag.id);
    if (gt) gt.zone = gedCopy(GED.drag.from);
    GED.drag = null; GED.msg = "Zone change cancelled."; emInfo(); touch();
  }
});

const GED_READS = ["Dead", "Logic_Alive"];
const GED_MG = "#00e5ff";
const gedCanGuard = (r, gid) => !mvReadOnly(r) && (!r.gate || r.gate === gid);
function gedMg() {
  if (!GED.mg) return null;
  const gt = gedSel();
  if (gt && gt.id === GED.mg) return gt;
  GED.mg = ""; GED.mgDown = null; GED.msg = ""; emInfo(); touch();
  return null;
}
function gedMgSay(text) { GED.msg = text; emInfo(); touch(); }
function gedMgOff(text) { GED.mg = ""; GED.mgDown = null; GED.msg = text || ""; emInfo(); touch(); }

async function gedPlacementWrite(id, on, gid, ver, rev) {
  const body = { op: "update", id, version: ver, rev };
  if (on) body.record = { gate: gid }; else { body.record = {}; body.unset = ["gate"]; }
  return post("/api/placements/edit", body);
}

async function gedSetWatches(id, base, version, rev, watches) {
  const j = await post("/api/gates/edit", { op: "update", id, version, rev, record: { watches } });
  gedSync({ id, map: base }, j);
  return j;
}

async function gedRollbackWatches(base, wrote, version) {
  const lost = [];
  let ver = version;
  for (const w of wrote.slice().reverse()) {
    try {
      const j = await gedSetWatches(w.id, base, ver, w.rev, w.before);
      ver = j.version;
    } catch (e) {
      lost.push(`${w.id} (${e.message})`);
    }
  }
  return lost;
}

async function gedDropWatches(base, guards) {
  const ids = new Set(Array.from(guards || [], g => (typeof g === "string" ? g : g && g.id)).filter(Boolean));
  if (!ids.size) return [];
  const gj = await get("/api/gates?map=" + encodeURIComponent(base));
  let ver = gj.version;
  const wrote = [];
  try {
    for (const [gid, cur] of Object.entries(gj.gates || {})) {
      if (!cur || !Array.isArray(cur.watches) || !cur.watches.length) continue;
      const next = cur.watches.filter(w => !ids.has(w && w.placement));
      if (next.length === cur.watches.length) continue;
      const j = await gedSetWatches(gid, base, ver, gj.revs[gid], next);
      ver = j.version;
      if (j.changed) wrote.push({ id: gid, before: cur.watches, after: next, rev: j.rev });
    }
  } catch (e) {
    const lost = await gedRollbackWatches(base, wrote, ver);
    throw new Error(lost.length
      ? `${e.message} (and these gates could not have their watches put back: ${lost.join(", ")}; reload the map and check them)`
      : `${e.message}${wrote.length ? " (the gate watches were put back as they were; nothing changed)" : ""}`);
  }
  return wrote.map(w => ({
    kind: "gate",
    map: base,
    id: w.id,
    before: { watches: w.before },
    after: { watches: w.after },
    rev: w.rev,
  }));
}

async function gedGuardToggle(gt, r) {
  const gid = gt.id, name = gid.replace("extra/", ""), base = undoBase(EM.name || gedMapName());
  const watched = typeof emWatchHas === "function" && emWatchHas(gt, r.id);
  const on = !(r.gate === gid || watched);
  if (!gid.startsWith("extra/gate_")) { gedMgSay("Only a custom gate (extra/gate_NN) can have its guards changed here."); return; }
  if (!GED.recs[gid] || !GED.ver) { gedMgSay(GED.off || "This gate's file entry was not read: reload the map."); return; }
  if (r.fill !== undefined || r.draft) { gedMgSay(`${r.kind} is a preview enemy: only an enemy you added can guard a gate.`); return; }
  if (on && r.origin === "vanilla") { gedMgSay(`${r.kind} is a vanilla enemy: only an enemy you added can guard a gate.`); return; }
  if (r.gate && r.gate !== gid) { gedMgSay(`${r.kind} already guards ${r.gate.replace("extra/", "")}: manage that gate to release it first.`); return; }
  const label = on ? `made ${r.kind} a guard of ${name}` : `took ${r.kind} off ${name}`;
  GED.busy = true; EM.busy = true; GED.msg = `Saving: ${label}...`; emInfo(); touch();
  let first = null, done = false, bad = "";
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base)), cur = gj.gates[gid];
    if (!cur) throw new Error(`gate ${gid} is no longer in the gate file`);
    const pj = await get("/api/placements?map=" + encodeURIComponent(base)), old = pj.placements.find(x => x.id === r.id);
    if (!old) throw new Error(`enemy ${r.id} is no longer in the file`);
    if (on && old.gate && old.gate !== gid) throw new Error(`${r.kind} now guards ${old.gate}`);
    const curWatched = Array.isArray(cur.watches) && cur.watches.some(w => w && w.placement === r.id);
    if (!on && old.gate && old.gate !== gid) throw new Error(`${r.kind} now guards ${old.gate}`);
    if (!on && old.gate !== gid && !curWatched) throw new Error(`${r.kind} no longer guards ${name}`);
    const watches = (cur.watches || []).filter(w => w.placement !== r.id);
    if (on) watches.push({ placement: r.id, reads: GED_READS.slice(), counted: true });
    const touchPlacement = on || old.gate === gid;
    if (touchPlacement) {
      first = await gedPlacementWrite(r.id, on, gid, pj.version, pj.revs[r.id]);
      const br = EM.baseRows.find(x => x.id === r.id);
      if (br) { if (on) br.gate = gid; else delete br.gate; }
      if (on) r.gate = gid; else delete r.gate;
      emSyncRows();
    }
    let second = null;
    try {
      second = await gedSetWatches(gid, base, gj.version, gj.revs[gid], watches);
    } catch (e) {
      bad = e.message;
      if (first) {
        try {
          await gedPlacementWrite(r.id, !on, gid, first.version, first.rev);
          const br = EM.baseRows.find(x => x.id === r.id);
          if (br) { if (on) delete br.gate; else br.gate = gid; }
          if (on) delete r.gate; else r.gate = gid;
          emSyncRows();
          bad = `${e.message} (the enemy was put back as it was; nothing changed)`;
        } catch (e2) {
          bad = `${e.message} (and the enemy could not be put back: ${e2.message}; reload the map and check ${r.id})`;
        }
      }
      throw new Error(bad);
    }
    const recs = [];
    if (first) recs.push({ kind: "placement", map: base, id: r.id, before: on ? {} : { gate: gid }, after: on ? { gate: gid } : {}, rev: first.rev });
    if (second.changed) recs.push({ kind: "gate", map: base, id: gid, before: "watches" in cur ? { watches: cur.watches } : {}, after: { watches }, rev: second.rev });
    undoPush(label, recs);
    done = true;
  } catch (e) {
    bad = e.message;
    if (first && !done) { try { await mvReload(); } catch {} }
  }
  GED.busy = false; EM.busy = false;
  GED.msg = done ? `Saved: ${label}.` : `Not saved: ${bad}`;
  emShow(); emInfo(); touch();
}

$("gl").addEventListener("pointerdown", e => {
  GED.mgDown = null;
  const gt = gedMg();
  if (!gt || e.button !== 0 || GED.busy || EM.busy || UNDO.busy || GED.drag) return;
  const r = emPick(...gedAt(e));
  if (!r) return;
  GED.mgDown = { id: r.id, x: e.clientX, y: e.clientY };
  emDown = null; e.stopImmediatePropagation(); e.preventDefault(); $("gl").focus();
}, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.mgDown; if (!d) return;
  GED.mgDown = null; emDown = null; e.stopImmediatePropagation();
  const gt = gedMg(), r = gt && EM.rows.find(x => x.id === d.id);
  if (!r || Math.abs(e.clientX - d.x) + Math.abs(e.clientY - d.y) >= 4) return;
  gedGuardToggle(gt, r);
}, true);
window.addEventListener("keydown", e => {
  if (e.key === "Escape" && GED.mg && !gedTyping(e)) gedMgOff("Stopped managing guards.");
});

function gedMgDraw(F, g) {
  const gt = gedMg(); if (!gt) return;
  const k = devicePixelRatio;
  for (const r of EM.rows) {
    if (!emShown(r) || !gedCanGuard(r, gt.id)) continue;
    const p = project(F, r.pos); if (!p) continue;
    if (r.gate === gt.id) {
      g.fillStyle = GED_MG + "55"; g.strokeStyle = GED_MG; g.lineWidth = 3.5 * k;
      g.beginPath(); g.arc(p[0], p[1], 13 * k, 0, 7); g.fill(); g.stroke();
    } else {
      g.strokeStyle = "#fff"; g.lineWidth = 1.5 * k; g.setLineDash([3 * k, 3 * k]);
      g.beginPath(); g.arc(p[0], p[1], 10 * k, 0, 7); g.stroke(); g.setLineDash([]);
    }
  }
}

function gedDot(g, p, r, fill, square) {
  const k = devicePixelRatio;
  g.fillStyle = fill; g.strokeStyle = "#000"; g.lineWidth = 1.5 * k; g.beginPath();
  if (square) g.rect(p[0] - r * k, p[1] - r * k, 2 * r * k, 2 * r * k); else g.arc(p[0], p[1], r * k, 0, 7);
  g.fill(); g.stroke();
}
function gedDrawWarn(F, g) {
  const k = devicePixelRatio;
  for (const gt of EM.gates) {
    const c = gedWarn(gt);
    if (!c || c.level === "ok" || !emGateOn(gt)) continue;
    const z = emZone(gt.zone), h = gt.zone.height, pb = z.map(v => project(F, v)), pt = z.map(v => project(F, emUp(v, h)));
    g.strokeStyle = GED_BAD; g.fillStyle = GED_BAD + "40"; g.lineWidth = 2.5 * k; g.setLineDash([]);
    for (const q of [pb, pt]) {
      if (!q.every(Boolean)) continue;
      g.beginPath(); q.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1])); g.closePath(); g.fill(); g.stroke();
    }
    for (let i = 0; i < 4; i++) emLine(F, g, z[i], emUp(z[i], h));
  }
}
function gedDraw(F, g) {
  gedDrawWarn(F, g);
  if (GED.mode !== "silver") gedMgDraw(F, g);
  gedNewDraw(F, g);
  const gt = gedSel(); if (!gt) return;
  const dr = GED.drag;
  if (gt.zone && GED.recs[gt.id]) {
    emZone(gt.zone).forEach((c, i) => { const p = project(F, c); if (p) gedDot(g, p, dr && dr.zone && dr.mode === "corner" && dr.corner === i ? 6 : 4.5, dr && dr.zone && dr.mode === "corner" && dr.corner === i ? "#ffe066" : "#fff", true); });
  }
  (gt.walls || []).forEach((w, wi) => [0, 1].forEach(end => {
    const p = project(F, w[end]); if (!p) return;
    const on = dr && !dr.zone && dr.wi === wi && dr.end === end;
    gedDot(g, p, on ? 7 : 5.5, on ? "#ffe066" : "#fff", false);
  }));
  if (GED.add && GED.add.p1) {
    const p = project(F, GED.add.p1);
    if (p) gedDot(g, p, 6, "#ffe066", false);
  }
}

function gedNum(label, id, value, step, title, set) {
  const i = el("input", { type: "number", id, value: String(value), step: String(step), title, disabled: GED.busy, style: "width:6em" });
  i.addEventListener("change", () => {
    const v = Number(i.value);
    if (!Number.isFinite(v)) { GED.msg = `${label} must be a number.`; emInfo(); return; }
    set(v);
  });
  return el("label", { style: "margin-right:8px" }, el("span", { textContent: label + " " }), i);
}
function gedZoneControls(gt, box) {
  box.append(el("div", { textContent: "Trigger zone", style: "font-weight:600;margin-top:6px" }));
  const z = gt.zone;
  if (!z) { box.append(el("div", { className: "warn", textContent: "This gate has no trigger zone in the gate file." })); return; }
  const yaw = z.yaw || 0, turned = Math.abs(yaw) > 1e-4;
  box.append(el("div", { className: "soft", textContent: `${(2 * z.half[0]).toFixed(1)} x ${(2 * z.half[1]).toFixed(1)}, at ${z.center[0].toFixed(1)}, ${z.center[2].toFixed(1)}` }));
  if (turned) {
    const deg = Math.round(yaw * 180 / Math.PI);
    const rst = el("button", { id: "ged-zone-reset-yaw", textContent: "Reset rotation", disabled: GED.busy, title: "Set zone yaw to 0 so it matches the randomizer" });
    rst.addEventListener("click", () => {
      const c = gedCopy(GED.recs[gt.id].barrier.zone);
      c.yaw = 0;
      gedRun(gt.id, { zone: c }, "reset the zone rotation");
    });
    box.append(el("div", { className: "warn", style: "margin:4px 0" },
      el("span", { textContent: `Zone has ${deg} deg rotation (yaw ${yaw.toFixed(3)}): the randomizer ignores yaw and uses 0. ` }),
      rst));
  }
  box.append(el("div", {},
    gedNum("Height", "ged-zone-h", z.height, 0.5, "How tall the zone is, from its floor up", v => {
      if (v < 0.5) { GED.msg = "The zone is at least 0.5 tall."; emInfo(); return; }
      gedRun(gt.id, { zone: { ...gedCopy(GED.recs[gt.id].barrier.zone), height: gedR(v) } }, `set the zone height to ${gedR(v)}`);
    }),
    gedNum("Floor y", "ged-zone-y", z.center[1], 0.1, "The height of the zone's floor", v => {
      const c = gedCopy(GED.recs[gt.id].barrier.zone);
      c.center = [c.center[0], gedR(v), c.center[2]];
      gedRun(gt.id, { zone: c }, `set the zone floor to ${gedR(v)}`);
    })));
  const note = el("div", { id: "ged-zone-note", className: "soft" });
  note.dataset.id = gt.id;
  box.append(note);
  gedWarn(gt);
  gedNote();
}

function gedGuardControls(gt, box) {
  const rec = GED.recs[gt.id], on = GED.mg === gt.id, custom = gt.id.startsWith("extra/gate_");
  box.append(el("div", { textContent: "Guards", style: "font-weight:600;margin-top:6px" }));
  const bk = rec.barrier && rec.barrier.guard_kind;
  box.append(el("div", { className: "soft", id: "ged-guard-kind", textContent: `Guard kind in the gate file: ${bk || "none"}` }));
  const gs = typeof emGuards === "function" ? emGuards(gt) : [];
  box.append(el("div", { className: "soft", id: "ged-guard-list", textContent: gs.length ? `Guard placements: ${gs.map(r => `${r.kind} (${r.id})`).join(", ")}` : "Guard placements: none" }));
  const w = rec.watches || [];
  box.append(el("div", { className: "soft", id: "ged-guard-watches", textContent: `Watched by the gate: ${w.length ? w.map(x => x.placement).join(", ") : "nothing"}` }));
  const b = el("button", { id: "ged-mg", textContent: on ? "Done managing guards" : "Manage guards", disabled: GED.busy || !custom, title: custom ? "Click an enemy you added to make it a guard of this gate, or to release it. Esc ends." : "Only a custom gate can have its guards changed here" });
  b.addEventListener("click", () => {
    if (on) { gedMgOff("Stopped managing guards."); return; }
    gedAddOff(); EM.sel = new Set(); mvClear();
    GED.mg = gt.id; GED.msg = "Click an enemy you added to make it a guard of this gate; click a guard (blue ring) to release it. Vanilla enemies can't be guards. Esc ends.";
    emShow(); emInfo(); touch();
  });
  box.append(el("div", { style: "margin-top:4px" }, b));
}

const gedF = v => (Number.isInteger(v) ? v.toFixed(1) : String(v));
const gedPt = p => "[" + p.map(gedF).join(", ") + "]";
const gedRow = (id, rec) => {
  const b = (rec && rec.barrier) || {};
  const watches = rec && Array.isArray(rec.watches) ? rec.watches.map(w => (typeof w === "string" ? w : w && w.placement)).filter(Boolean) : [];
  return { id, name: b.name ?? null, walls: gedCopy(b.walls || []), zone: b.zone ? gedCopy(b.zone) : null, held: b.held ?? null, spot: b.spot ? gedCopy(b.spot) : null, watches, opens: rec ? (rec.opens ?? null) : null };
};
function gedAssignRow(gt, id, rec) { Object.assign(gt, gedRow(id, rec)); }

function gedSync(r, j) {
  GED.ver = j.version;
  const mapName = EM.name || gedMapName();
  const here = !!mapName && undoBase(mapName) === r.map;
  if (j.record === null) {
    delete GED.revs[r.id]; delete GED.recs[r.id]; delete GED.chk[r.id];
    if (here) { EM.gates = EM.gates.filter(g => g.id !== r.id); if (EM.gsel === r.id) EM.gsel = ""; if (GED.mg === r.id) GED.mg = ""; if (GED.add && GED.add.id === r.id) gedAddOff(); }
    return;
  }
  GED.revs[r.id] = j.rev; GED.recs[r.id] = j.record;
  if (!here) return;
  const gt = EM.gates.find(g => g.id === r.id);
  if (gt) {
    if (j.record.barrier) gedAssignRow(gt, r.id, j.record);
    else { EM.gates = EM.gates.filter(g => g.id !== r.id); if (EM.gsel === r.id) EM.gsel = ""; if (GED.mg === r.id) GED.mg = ""; }
  } else if (j.record.barrier && j.record.barrier.map === mapName) EM.gates.push(gedRow(r.id, j.record));
}

function gedNewText(name, base, map, a, b, spot, z) {
  const zone = `{"center": ${gedPt(z.center)}, "half": ${gedPt(z.half)}, "height": ${gedF(z.height)}, "yaw": ${gedF(z.yaw)}}`;
  const bar = `{"name": ${JSON.stringify(name)}, "map": ${JSON.stringify(map)}, "walls": [[${gedPt(a)}, ${gedPt(b)}]], "sink": 0.0, "radius": ${gedF(z.radius)}, "guard_kind": null, "more_kind": null, "loose": [], "scale": 1.0, "closed_forest_only": false, "held": true, "zone": ${zone}, "spot": ${gedPt(spot)}}`;
  return `{"source": "extra", "setting": "enemy_gates", "map": ${JSON.stringify(base)}, "room": null, "module": null, "timed": false, "opens": null, "watches": [], "requires": null, "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": false, "guards_cannot_be_swapped_reason": "new gate: held, not built until released", "barrier": ${bar}}`;
}

function gedById(root, id) {
  if (!root) return null;
  if (root.id === id) return root;
  for (const c of root.children || []) {
    const hit = gedById(c, id);
    if (hit) return hit;
  }
  return null;
}
function gedDetach(node) {
  if (!node || !node.parentNode) return;
  if (typeof node.remove === "function") node.remove();
  else {
    const p = node.parentNode, i = p.children ? p.children.indexOf(node) : -1;
    if (i >= 0) p.children.splice(i, 1);
    node.parentNode = null;
  }
}
function gedNewReady() { return gedActive() && (GED.mode === "silver" || !EM.why) && !EM.gwhy && !!GED.ver && !GED.off; }
function gedNewSay(text) { GED.nwMsg = text; gedNewShow(); touch(); }
function gedNewOff(text) { GED.nw = null; GED.nwDown = null; GED.nwMsg = text || ""; gedNewShow(); touch(); }
function gedNewShow() {
  const wrap = $("ged-wrap") || gedWrapEl;
  let box = $("ged-new") || gedNewEl;
  if (!gedActive()) {
    if (box) { box.style.display = "none"; gedDetach(box); }
    return;
  }
  if (!box) {
    const inp = el("input", { type: "text", id: "ged-new-name", placeholder: "Place name, e.g. the path to the lake", style: "width:100%;margin:3px 0" });
    const go = el("button", { id: "ged-new-go", textContent: "New gate" });
    go.addEventListener("click", () => {
      if (GED.nw) { gedNewOff("New gate cancelled."); return; }
      const name = inp.value.trim();
      if (!name || !gedNewReady() || GED.busy || EM.busy) return;
      gedAddOff(); if (GED.mg) gedMgOff(""); EM.sel = new Set(); if (typeof mvClear === "function") mvClear();
      if (EM.open && typeof emShow === "function") emShow();
      GED.nw = { name, map: gedMapName() || EM.name, pts: [] }; GED.nwMsg = "Click the first end of the wall on the floor.";
      gedNewShow(); touch();
    });
    inp.addEventListener("input", gedNewShow);
    box = el("div", { id: "ged-new", style: "margin-top:10px" }, el("div", { textContent: "New gate", style: "font-weight:600" }), inp, el("div", {}, go), el("div", { id: "ged-new-msg", className: "soft" }));
    gedNewEl = box;
  }
  if (wrap) {
    const edit = gedById(wrap, "ged-edit");
    if (edit && box.parentNode !== wrap) edit.before(box);
    else if (!edit && box.parentNode !== wrap) wrap.append(box);
  } else if ($("em-info") && box.parentNode !== $("em-info").parentNode) {
    $("em-info").before(box);
  }
  const inp = gedById(box, "ged-new-name"), go = gedById(box, "ged-new-go"), msg = gedById(box, "ged-new-msg"), ready = gedNewReady();
  box.style.display = "";
  inp.disabled = !!GED.nw;
  go.textContent = GED.nw ? "Cancel new gate" : "New gate";
  go.disabled = GED.nw ? false : !(ready && inp.value.trim() && !GED.busy && !EM.busy);
  go.title = ready ? "Type the place name, press this, then click the two ends of the wall and once on the side the guards stand" : (GED.off || EM.gwhy || "Open a map first");
  msg.textContent = GED.nwMsg;
}

async function gedNewMake() {
  const nw = GED.nw, [a, b, spot] = nw.pts, base = undoBase(nw.map), q = p => encodeURIComponent(p.join(","));
  GED.nw = null; GED.busy = true; GED.nwMsg = "Placing the zone and saving...";
  gedNewShow(); touch();
  let id = "", done = false, bad = "";
  try {
    const z = await get(`/api/gates/zone-new?a=${q(a)}&b=${q(b)}&spot=${q(spot)}`);
    const gj = await get("/api/gates?map=" + encodeURIComponent(base));
    const j = await post("/api/gates/edit", { op: "add", version: gj.version, raw: gedNewText(nw.name, base, nw.map, a, b, spot, { ...z.zone, radius: z.radius }) });
    id = j.id;
    GED.ver = j.version; GED.revs[id] = j.rev; GED.recs[id] = j.record;
    if ((EM.name || gedMapName()) === nw.map) { EM.gates.push(gedRow(id, j.record)); EM.gsel = id; }
    undoPush(`added gate ${id.replace("extra/", "")}`, [{ kind: "gate", map: base, id, before: null, after: j.record, rev: j.rev }]);
    GED.msg = `Saved: added gate ${id.replace("extra/", "")}. It starts held and opens nothing. ${z.level === "ok" ? "" : "Warning: " + z.text}`;
    done = true;
  } catch (e) { bad = e.message; }
  GED.busy = false;
  GED.nwMsg = done ? `Added ${id.replace("extra/", "")}.` : `Not saved: ${bad}`;
  gedNewShow(); emInfo(); touch();
}

$("gl").addEventListener("pointerdown", e => { GED.nwDown = gedActive() && GED.nw ? [e.clientX, e.clientY, e.button] : null; }, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.nwDown; GED.nwDown = null;
  const nw = GED.nw;
  if (!gedActive() || !nw || !d) return;
  const mapName = gedMapName();
  if (!mapName || nw.map !== mapName || EM.name !== mapName) { gedNewOff("New gate cancelled: the map changed."); return; }
  if (d[2] !== 0 || e.button !== 0 || Math.abs(e.clientX - d[0]) + Math.abs(e.clientY - d[1]) >= 4 || GED.busy) return;
  e.stopImmediatePropagation(); emDown = null; drag = null;
  const g = pickGround(...gedAt(e));
  if (!g) { gedNewSay("No floor there: click on the floor (the Collision layer must be on)."); return; }
  const p = gedPoint(g);
  if (nw.pts.length === 1 && Math.hypot(p[0] - nw.pts[0][0], p[2] - nw.pts[0][2]) < 0.1) { gedNewSay("That is the same spot: click somewhere else for the second end."); return; }
  nw.pts.push(p);
  if (nw.pts.length === 1) { gedNewSay("Click the second end of the wall."); return; }
  if (nw.pts.length === 2) { gedNewSay("Now click on the floor on the side the guards will stand."); return; }
  const [a, b, s] = nw.pts, n = [-(b[2] - a[2]), b[0] - a[0]], dist = Math.abs(n[0] * (s[0] - a[0]) + n[1] * (s[2] - a[2])) / Math.hypot(n[0], n[1]);
  if (dist < 0.1) { nw.pts.pop(); gedNewSay("That is on the wall's line: click on one side of it."); return; }
  gedNewMake();
}, true);
window.addEventListener("keydown", e => {
  if (e.key === "Escape" && GED.nw && !gedTyping(e)) gedNewOff("New gate cancelled.");
});
function gedNewDraw(F, g) {
  const nw = GED.nw, mapName = gedMapName(); if (!gedActive() || !nw || nw.map !== mapName) return;
  const k = devicePixelRatio, ps = nw.pts.map(p => project(F, p));
  if (nw.pts.length >= 2 && ps[0] && ps[1]) { g.strokeStyle = "#ffe066"; g.lineWidth = 3 * k; emLine(F, g, nw.pts[0], nw.pts[1]); }
  ps.forEach((p, i) => { if (p) gedDot(g, p, 6, i < 2 ? "#ffe066" : GED_MG, i === 2); });
}

async function gedDelete(gt) {
  const gid = gt.id, name = gid.replace("extra/", ""), base = undoBase(EM.name || gedMapName());
  if (!gid.startsWith("extra/gate_")) { GED.msg = "Only a custom gate (extra/gate_NN) can be deleted here."; emInfo(); return; }
  GED.busy = true; EM.busy = true; GED.msg = `Deleting ${name}...`; emInfo(); touch();
  const wrote = [];
  let ok = false, bad = "", pv = "", nGuards = 0;
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base)), cur = gj.gates[gid];
    if (!cur) throw new Error(`gate ${gid} is no longer in the gate file`);
    const pj = await get("/api/placements?map=" + encodeURIComponent(base)), guards = pj.placements.filter(p => p.gate === gid);
    pv = pj.version; nGuards = guards.length;
    for (const p of guards) {
      const w = await gedPlacementWrite(p.id, false, gid, pv, pj.revs[p.id]);
      pv = w.version; wrote.push({ id: p.id, rev: w.rev });
    }
    let d;
    try {
      d = await post("/api/gates/edit", { op: "delete", id: gid, version: gj.version, rev: gj.revs[gid] });
    } catch (e) {
      bad = e.message;
      const lost = [];
      for (const w of wrote.slice().reverse()) {
        try { const r = await gedPlacementWrite(w.id, true, gid, pv, w.rev); pv = r.version; } catch (e2) { lost.push(`${w.id} (${e2.message})`); }
      }
      throw new Error(lost.length ? `${bad} (and these enemies could not be put back as guards: ${lost.join(", ")}; reload the map and check them)` : `${bad}${wrote.length ? " (the guards were put back as they were; nothing changed)" : ""}`);
    }
    const recs = wrote.map(w => ({ kind: "placement", map: base, id: w.id, before: { gate: gid }, after: {}, rev: w.rev }));
    recs.push({ kind: "gate", map: base, id: gid, before: cur, after: null, at: d.index, raw: d.text });
    undoPush(`deleted gate ${name}${nGuards ? ` and cleared ${nGuards} guard${nGuards === 1 ? "" : "s"}` : ""}`, recs);
    for (const w of wrote) { const r = (EM.baseRows || []).find(x => x.id === w.id); if (r) delete r.gate; }
    if (typeof emSyncRows === "function") emSyncRows();
    gedSync({ id: gid, map: base }, { record: null, version: d.version });
    ok = true;
  } catch (e) {
    bad = e.message;
    if (wrote.length && typeof mvReload === "function") { try { await mvReload(); } catch {} }
  }
  GED.busy = false; EM.busy = false;
  GED.msg = ok ? `Saved: deleted gate ${name}${nGuards ? ` and cleared the gate of ${nGuards} guard${nGuards === 1 ? "" : "s"}` : ""}.` : `Not saved: ${bad}`;
  if (EM.open && typeof emShow === "function") emShow();
  emInfo(); touch();
}
function gedDeleteControls(gt, box) {
  const custom = gt.id.startsWith("extra/gate_"), n = typeof emGuards === "function" ? emGuards(gt).length : (gt.watches || []).length;
  const b = el("button", { id: "ged-del", textContent: "Delete gate", disabled: GED.busy || EM.busy || !custom, title: custom ? `Remove this gate and clear the gate of its ${n} guard${n === 1 ? "" : "s"} (the enemies stay). Ctrl+Z undoes it.` : "Only a custom gate can be deleted here" });
  b.addEventListener("click", () => { gedAddOff(); gedDelete(gt); });
  box.append(el("div", { style: "margin-top:8px" }, b));
}

function gedMetaControls(gt, box) {
  const rec = GED.recs[gt.id], b = (rec && rec.barrier) || {};
  const inp = el("input", { type: "text", id: "ged-name", value: b.name || "", placeholder: "Place name", disabled: GED.busy, style: "width:100%;margin:3px 0" });
  const saveBtn = el("button", { id: "ged-name-save", textContent: "Save", disabled: GED.busy, title: "Save this gate's place name" });
  const saveName = () => {
    if (GED.busy || !inp.isConnected) return;
    const curRec = GED.recs[gt.id], curName = (curRec && curRec.barrier && curRec.barrier.name) || "";
    const next = inp.value.trim();
    if (next === curName) return;
    if (!next) { GED.msg = "Place name cannot be empty."; emInfo(); return; }
    gedRun(gt.id, { name: next }, `renamed gate to ${next}`);
  };
  saveBtn.addEventListener("click", saveName);
  inp.addEventListener("change", saveName);
  inp.addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); saveName(); } });
  box.append(el("div", { style: "margin-top:4px" }, el("span", { textContent: "Place: " }), inp, saveBtn));

  const heldCb = el("input", { type: "checkbox", id: "ged-held", checked: !!b.held, disabled: GED.busy, title: "Held gates stay gray and dashed until a placement extra/gate/NN/0 exists to release them" });
  heldCb.addEventListener("change", () => {
    const want = heldCb.checked;
    if (!want) {
      const nn = gt.id.startsWith("extra/gate_") ? gt.id.slice("extra/gate_".length) : "";
      const reqId = nn ? `extra/gate/${nn}/0` : "";
      const hasOwnSlot = !!reqId && (EM.baseRows || []).some(r => r && r.id === reqId);
      if (!hasOwnSlot) {
        heldCb.checked = true;
        GED.msg = `Cannot un-hold ${gt.id.replace("extra/", "")}: the randomizer requires placement ${reqId || "extra/gate/NN/0"} when un-held.`;
        emInfo();
        return;
      }
    }
    gedRun(gt.id, { held: want }, want ? "held the gate (not built yet)" : "un-held the gate (built)");
  });
  box.append(el("label", { style: "display:block;margin-top:4px" }, heldCb, el("span", { textContent: " Held (not built yet)" })));
}

function gedControls(gt, box) {
  const rec = GED.recs[gt.id];
  if (GED.off || !rec) {
    box.append(el("div", { textContent: "Walls", style: "font-weight:600;margin-top:6px" }));
    box.append(el("div", { className: "warn", textContent: GED.off || "This gate is not in the gate file: its walls can't be edited." }));
    return;
  }
  if (!rec.barrier) {
    box.append(el("div", { className: "soft", style: "margin-top:4px", textContent: "Vanilla gate: barrier walls and zone are only edited on custom gates (extra/gate_*)." }));
    if (GED.mode !== "silver") gedGuardControls(gt, box);
    return;
  }
  gedMetaControls(gt, box);
  box.append(el("div", { textContent: "Walls", style: "font-weight:600;margin-top:6px" }));
  const walls = gt.walls || [];
  walls.forEach((w, i) => {
    const len = Math.hypot(w[1][0] - w[0][0], w[1][2] - w[0][2]);
    const b = el("button", { className: "ged-rm", textContent: "Remove", disabled: walls.length <= 1 || GED.busy, title: walls.length <= 1 ? "A gate keeps at least one wall" : "Remove this wall" });
    b.addEventListener("click", () => {
      if (walls.length <= 1) { GED.msg = "A gate keeps at least one wall."; emInfo(); return; }
      gedAddOff();
      gedRun(gt.id, { walls: walls.filter((_, j) => j !== i).map(gedCopy) }, `removed wall ${i + 1}`);
    });
    box.append(el("div", {}, el("span", { textContent: `Wall ${i + 1}: ${len.toFixed(1)} long  ` }), b));
  });
  const a = el("button", { id: "ged-add", textContent: GED.add ? "Cancel add wall" : "Add wall", disabled: GED.busy, title: "Click the floor twice: the two ends of the new wall" });
  a.addEventListener("click", () => {
    if (GED.add) { gedAddOff(); GED.msg = "Add wall cancelled."; } else { GED.add = { id: gt.id, p1: null }; GED.msg = "Click the first end of the new wall on the floor."; }
    emInfo(); touch();
  });
  box.append(el("div", { style: "margin-top:4px" }, a));
  gedZoneControls(gt, box);
  if (GED.mode !== "silver") gedGuardControls(gt, box);
  gedDeleteControls(gt, box);
  box.append(el("div", { id: "ged-msg", className: "soft", textContent: GED.msg || "Drag a white end to move a wall end. Drag inside the zone to move it, or a square corner to resize it. Each change is saved when you let go." }));
}
function gedEnsureSlot() {
  if (GED.host) {
    const info = $("em-info");
    if (GED.host.id === "em-panel" || (info && info.parentNode === GED.host)) {
      let slot = $("em-gates");
      if (!slot) slot = el("div", { id: "em-gates" });
      if (info) {
        const idx = GED.host.children ? Array.prototype.indexOf.call(GED.host.children, info) : -1;
        const sidx = GED.host.children ? Array.prototype.indexOf.call(GED.host.children, slot) : -1;
        if (slot.parentNode !== GED.host || sidx !== idx - 1) info.before(slot);
      } else if (slot.parentNode !== GED.host) {
        GED.host.append(slot);
      }
      return slot;
    }
    return GED.host;
  }
  if (EM.open && $("em-info")) {
    const info = $("em-info");
    let slot = $("em-gates");
    if (!slot) slot = el("div", { id: "em-gates" });
    const p = info.parentNode;
    if (p) {
      const idx = p.children ? Array.prototype.indexOf.call(p.children, info) : -1;
      const sidx = p.children ? Array.prototype.indexOf.call(p.children, slot) : -1;
      if (slot.parentNode !== p || sidx !== idx - 1) info.before(slot);
    }
    return slot;
  }
  return null;
}
function gedRenderList(list) {
  list.replaceChildren();
  const gates = gedAllGates();
  if (!gates.length) {
    list.append(el("div", { className: "soft", style: "padding:4px 6px", textContent: EM.gwhy || "no gates on this map" }));
    return;
  }
  for (const gt of gates) {
    const on = EM.gsel === gt.id;
    const item = el("div", {
      className: "ged-item" + (on ? " on" : ""),
      title: gt.id,
      style: "display:flex;align-items:center;justify-content:space-between;gap:6px;padding:4px 7px;cursor:pointer;border-bottom:1px solid #242a34;" + (on ? "background:#1e2a3a;outline:1px solid var(--hot);" : "")
    });
    const left = el("div", { style: "min-width:0;overflow:hidden" },
      el("div", { textContent: gt.id.replace("extra/", ""), style: "font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis" }),
      el("div", { className: "soft", textContent: gt.name || "(no name)", style: "font-size:11px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis" })
    );
    const tags = el("div", { style: "display:flex;gap:4px;flex:none;align-items:center" });
    if (gt.held) tags.append(el("span", { className: "dt-pill warn", textContent: "Held" }));
    if (GED.mode !== "silver") {
      const n = typeof emGuards === "function" ? emGuards(gt).length : (gt.watches || []).length;
      tags.append(el("span", { className: "dt-pill dim", textContent: `${n} guard${n === 1 ? "" : "s"}` }));
    }
    item.append(left, tags);
    item.addEventListener("click", () => {
      if (typeof MV !== "undefined" && MV.picked && MV.picked.size) MV.picked = new Set();
      EM.gsel = gt.id;
      gedRefresh();
      if (typeof emInfo === "function") emInfo();
      if (typeof touch === "function") touch();
    });
    list.append(item);
  }
}
function gedRefresh() {
  const slot = gedEnsureSlot();
  let wrap = $("ged-wrap") || gedWrapEl;
  if (!slot) {
    if (wrap) {
      wrap.style.display = "none";
      const list = gedById(wrap, "ged-list"), edit = gedById(wrap, "ged-edit");
      if (list) list.replaceChildren();
      if (edit) edit.replaceChildren();
      gedDetach($("ged-new") || gedNewEl);
    }
    if ($("em-gates")) $("em-gates").style.display = "none";
    return;
  }
  slot.style.display = "";
  if ($("em-gates") && slot !== $("em-gates")) $("em-gates").style.display = "none";
  if (!wrap) {
    wrap = el("div", { id: "ged-wrap", style: "margin-top:8px" },
      el("h3", { textContent: "Gates on this map" }),
      el("div", { id: "ged-list", style: "max-height:180px;overflow-y:auto;margin-top:4px;border:1px solid var(--line);border-radius:5px;background:var(--bg)" }),
      el("div", { id: "ged-edit" })
    );
    gedWrapEl = wrap;
  }
  if (wrap.parentNode !== slot) {
    gedDetach(wrap);
    slot.append(wrap);
  }
  const active = gedActive();
  wrap.style.display = active || EM.open ? "" : "none";
  const list = gedById(wrap, "ged-list"), edit = gedById(wrap, "ged-edit");
  if (!active) {
    if (list) list.replaceChildren(el("div", { className: "soft", style: "padding:4px 6px", textContent: EM.gwhy || (gedMapName() ? "loading gates..." : "pick a map") }));
    gedDetach($("ged-new") || gedNewEl);
    if (edit) edit.replaceChildren();
    return;
  }
  gedRenderList(list);
  gedNewShow();
  const gt = gedSel();
  edit.replaceChildren();
  if (gt) {
    if (GED.mode === "silver") {
      edit.append(el("div", { textContent: `Gate ${gt.id.replace("extra/", "")}${gt.held ? " (held: not built yet)" : ""}`, style: "font-weight:600;margin-top:8px" }));
      if (typeof emOpens === "function") edit.append(el("div", { textContent: "Opens: " + emOpens(gt.opens) }));
      const srBtn = el("button", {
        id: "ged-sr-use",
        className: "on",
        textContent: "Use as SR target",
        disabled: GED.busy,
        title: "Use this gate as the Silver Rupee room target"
      });
      srBtn.addEventListener("click", () => {
        if (typeof GED.onUseForSilver === "function") GED.onUseForSilver(gt.id);
      });
      edit.append(el("div", { className: "row", style: "margin:4px 0 6px" }, srBtn));
    }
    gedControls(gt, edit);
  }
}
function gedMount(host, opts) {
  const nextHost = host || null;
  const nextMode = (opts && opts.mode) || "enemies";
  const nextUse = (opts && opts.onUseForSilver) || null;
  if (GED.host !== nextHost || GED.mode !== nextMode) gedCancelTools();
  GED.host = nextHost;
  GED.mode = nextMode;
  GED.onUseForSilver = nextUse;
  if (GED.host && typeof S !== "undefined" && S.map) {
    if (EM.name !== S.map.name || (!GED.ver && !GED.off && !EM.gwhy && EM.why !== "loading...")) gedLoadMap(S.map.name);
  }
  gedRefresh();
}
