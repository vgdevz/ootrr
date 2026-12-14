"use strict";
const GED = { ver: "", revs: {}, recs: {}, off: "", drag: null, add: null, down: null, mouse: null, raf: 0, msg: "", busy: false, chk: {}, asking: false, mg: "", mgDown: null, nw: null, nwDown: null, nwMsg: "" };
const GED_BAD = "#ff4d4d";
const gedR = v => Math.round(v * 100) / 100;
const gedR4 = v => Math.round(v * 10000) / 10000;
const gedCopy = w => JSON.parse(JSON.stringify(w));
const gedAt = e => { const C = $("gl"), b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
function gedSel() {
  if (!EM.open || !EM.gshow || !S.map || S.map.name !== EM.name) return null;
  return EM.gates.find(g => g.id === EM.gsel) || null;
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
function gedTurnAt(z) {
  const [, v] = gedAxes(z), r = z.half[1] + 3;
  return [z.center[0] + v[0] * r, z.center[1], z.center[2] + v[1] * r];
}
function gedInside(q, x, y) {
  let in_ = false;
  for (let i = 0, j = q.length - 1; i < q.length; j = i++) {
    if ((q[i][1] > y) !== (q[j][1] > y) && x < (q[j][0] - q[i][0]) * (y - q[i][1]) / (q[j][1] - q[i][1]) + q[i][0]) in_ = !in_;
  }
  return in_;
}

async function gedLoad(base) {
  try {
    const j = await get("/api/gates?map=" + encodeURIComponent(base));
    GED.ver = j.version; GED.revs = j.revs; GED.recs = j.gates; GED.off = "";
  } catch (e) {
    GED.ver = ""; GED.revs = {}; GED.recs = {}; GED.off = `Wall edits are off: ${e.message}`;
  }
  GED.drag = null; GED.add = null; GED.mg = ""; GED.mgDown = null; GED.msg = ""; GED.chk = {}; GED.nw = null; GED.nwDown = null; GED.nwMsg = "";
}
async function gedReload() {
  const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(EM.name));
  EM.gates = gj.rows;
  await gedLoad(EM.name.replace(/_(Adult|Child).*$/, ""));
}

async function gedCommit(id, patch, what) {
  const rec = GED.recs[id];
  if (!rec || !GED.ver) throw new Error(GED.off || "this gate's file entry was not read: reload the map");
  if (patch.walls && !patch.walls.length) throw new Error("a gate keeps at least one wall");
  const before = gedCopy(rec.barrier);
  const j = await post("/api/gates/edit", { op: "update", id, version: GED.ver, rev: GED.revs[id], record: { barrier: { ...rec.barrier, ...patch } } });
  GED.ver = j.version; GED.revs[id] = j.rev; GED.recs[id] = j.record;
  if (what && j.changed) undoPush(what, [{ kind: "gate", map: undoBase(EM.name), id, before: { barrier: before }, after: { barrier: j.record.barrier }, rev: j.rev }]);
  return j.record.barrier;
}
async function gedRun(id, patch, what) {
  GED.busy = true;
  try {
    const saved = await gedCommit(id, patch, what);
    const gt = EM.gates.find(g => g.id === id);
    if (gt) { gt.walls = gedCopy(saved.walls); gt.zone = saved.zone ? gedCopy(saved.zone) : null; }
    GED.msg = `Saved: ${what}.`;
  } catch (e) {
    GED.msg = `Not saved: ${e.message}`;
    try { await gedReload(); } catch (e2) { GED.msg += ` (and the gates can't be re-read: ${e2.message})`; }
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
  const box = $("ged-zone-note"), gt = gedSel();
  if (!box || !gt || box.dataset.id !== gt.id) return;
  const c = GED.chk[gt.id], bad = c && c.level !== "ok";
  box.textContent = c ? (c.level === "ok" ? "Zone: " + c.text : "Warning: " + c.text) : "Zone: checking...";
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
  const t = project(F, gedTurnAt(z));
  if (t && Math.hypot(t[0] - x, t[1] - y) < bd) best = { ...base, mode: "turn" };
  if (best || emPlacing() || emPick(x, y)) return best;
  const floor = emZone(z).map(c => project(F, c)), top = emZone(z).map(c => project(F, emUp(c, z.height)));
  if ((floor.every(Boolean) && gedInside(floor, x, y)) || (top.every(Boolean) && gedInside(top, x, y))) {
    const g = gedPlane(x, y, z.center[1]);
    if (g) return { ...base, mode: "move", start: g };
  }
  return null;
}
function gedZoneDrag(dr, g, snap) {
  const gt = EM.gates.find(x => x.id === dr.id); if (!gt) return;
  const f = dr.from, z = gedCopy(f), [u, v] = gedAxes(f);
  if (dr.mode === "move") {
    z.center = [gedR(f.center[0] + g[0] - dr.start[0]), f.center[1], gedR(f.center[2] + g[2] - dr.start[2])];
  } else if (dr.mode === "turn") {
    let y = Math.atan2(g[0] - f.center[0], g[2] - f.center[2]);
    if (snap) y = Math.round(y / (Math.PI / 12)) * (Math.PI / 12);
    z.yaw = gedR4(y);
  } else {
    const s = GED_SIGNS[(dr.corner + 2) % 4], o = [f.center[0] + s[0] * f.half[0] * u[0] + s[1] * f.half[1] * v[0], f.center[2] + s[0] * f.half[0] * u[1] + s[1] * f.half[1] * v[1]];
    const d = [g[0] - o[0], g[2] - o[1]], own = GED_SIGNS[dr.corner];
    let a = d[0] * u[0] + d[1] * u[1], b = d[0] * v[0] + d[1] * v[1];
    a = (Math.sign(a) || own[0]) * Math.max(Math.abs(a), 1); b = (Math.sign(b) || own[1]) * Math.max(Math.abs(b), 1);
    z.half = [gedR(Math.abs(a) / 2), gedR(Math.abs(b) / 2)];
    z.center = [gedR(o[0] + (a * u[0] + b * v[0]) / 2), f.center[1], gedR(o[1] + (a * u[1] + b * v[1]) / 2)];
  }
  gt.zone = z; dr.moved = true;
}
function gedAddOff() { if (GED.add) { GED.add = null; GED.mouse = null; } }
function gedMove() {
  GED.raf = 0;
  const m = GED.mouse; if (!m) return;
  const dr = GED.drag;
  if (dr && dr.zone) {
    const g = gedPlane(m[0], m[1], dr.from.center[1]);
    if (g) gedZoneDrag(dr, g, GED.shift);
  } else if (dr) {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const old = gt.walls[dr.wi][dr.end], g = gedGround(m[0], m[1], old[1]);
    if (!g) return;
    gt.walls[dr.wi][dr.end] = gedPoint(g); dr.moved = true;
  }
  touch();
}
function gedQueue(e) { GED.mouse = gedAt(e); GED.shift = e.shiftKey; if (!GED.raf) GED.raf = requestAnimationFrame(gedMove); }
const GED_WHAT = { move: "moved the trigger zone", corner: "resized the trigger zone", turn: "turned the trigger zone" };

$("gl").addEventListener("pointerdown", e => {
  GED.down = [e.clientX, e.clientY, e.button];
  if (e.button !== 0 || GED.busy || GED.add || GED.nw) return;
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
  if (e.key === "Escape" && GED.add) { gedAddOff(); GED.msg = "Add wall cancelled."; emInfo(); touch(); }
  if (e.key === "Escape" && GED.drag && GED.drag.zone) {
    const gt = EM.gates.find(g => g.id === GED.drag.id);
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

async function gedGuardToggle(gt, r) {
  const gid = gt.id, name = gid.replace("extra/", ""), base = undoBase(EM.name), on = r.gate !== gid;
  if (!gid.startsWith("extra/gate_")) { gedMgSay("Only a custom gate (extra/gate_NN) can have its guards changed here."); return; }
  if (!GED.recs[gid] || !GED.ver) { gedMgSay(GED.off || "This gate's file entry was not read: reload the map."); return; }
  if (r.fill !== undefined || r.draft) { gedMgSay(`${r.kind} is a preview enemy: only an enemy you added can guard a gate.`); return; }
  if (r.origin === "vanilla") { gedMgSay(`${r.kind} is a vanilla enemy: only an enemy you added can guard a gate.`); return; }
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
    if (!on && old.gate !== gid) throw new Error(`${r.kind} no longer guards ${name}`);
    const watches = (cur.watches || []).filter(w => w.placement !== r.id);
    if (on) watches.push({ placement: r.id, reads: GED_READS.slice(), counted: true });
    first = await gedPlacementWrite(r.id, on, gid, pj.version, pj.revs[r.id]);
    if (on) r.gate = gid; else delete r.gate;
    let second = null;
    try {
      second = await post("/api/gates/edit", { op: "update", id: gid, version: gj.version, rev: gj.revs[gid], record: { watches } });
    } catch (e) {
      bad = e.message;
      try {
        await gedPlacementWrite(r.id, !on, gid, first.version, first.rev);
        if (on) delete r.gate; else r.gate = gid;
        bad = `${e.message} (the enemy was put back as it was; nothing changed)`;
      } catch (e2) {
        bad = `${e.message} (and the enemy could not be put back: ${e2.message}; reload the map and check ${r.id})`;
      }
      throw new Error(bad);
    }
    GED.ver = second.version; GED.revs[gid] = second.rev; GED.recs[gid] = second.record;
    const recs = [{ kind: "placement", map: base, id: r.id, before: on ? {} : { gate: gid }, after: on ? { gate: gid } : {}, rev: first.rev }];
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
  if (e.key === "Escape" && GED.mg && !/^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "")) gedMgOff("Stopped managing guards.");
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
  gedMgDraw(F, g);
  gedNewDraw(F, g);
  const gt = gedSel(); if (!gt) return;
  const k = devicePixelRatio, dr = GED.drag;
  if (gt.zone && GED.recs[gt.id]) {
    const z = gt.zone, cs = emZone(z), t = gedTurnAt(z), mid = [(cs[2][0] + cs[3][0]) / 2, z.center[1], (cs[2][2] + cs[3][2]) / 2];
    g.strokeStyle = "#fff"; g.lineWidth = 1.5 * k; emLine(F, g, mid, t);
    cs.forEach((c, i) => { const p = project(F, c); if (p) gedDot(g, p, dr && dr.zone && dr.mode === "corner" && dr.corner === i ? 6 : 4.5, dr && dr.zone && dr.mode === "corner" && dr.corner === i ? "#ffe066" : "#fff", true); });
    const tp = project(F, t); if (tp) gedDot(g, tp, 5.5, dr && dr.zone && dr.mode === "turn" ? "#ffe066" : "#7fd7ff", false);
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
  const deg = Math.round((z.yaw || 0) * 180 / Math.PI);
  box.append(el("div", { className: "soft", textContent: `${(2 * z.half[0]).toFixed(1)} x ${(2 * z.half[1]).toFixed(1)}, turned ${deg} deg, at ${z.center[0].toFixed(1)}, ${z.center[2].toFixed(1)}` }));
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
  gedNote();
}

function gedGuardControls(gt, box) {
  const rec = GED.recs[gt.id], on = GED.mg === gt.id, custom = gt.id.startsWith("extra/gate_");
  box.append(el("div", { textContent: "Guards", style: "font-weight:600;margin-top:6px" }));
  const bk = rec.barrier && rec.barrier.guard_kind;
  box.append(el("div", { className: "soft", id: "ged-guard-kind", textContent: `Guard kind in the gate file: ${bk || "none"}` }));
  const gs = emGuards(gt);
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
  if (on && EM.hover) box.append(el("div", { className: "soft", textContent: `Pointing at ${EM.hover.kind} (${emOrigin(EM.hover)}${EM.hover.gate ? ", guard of " + EM.hover.gate : ""})` }));
}

const gedF = v => (Number.isInteger(v) ? v.toFixed(1) : String(v));
const gedPt = p => "[" + p.map(gedF).join(", ") + "]";
const gedRow = (id, rec) => { const b = rec.barrier || {}; return { id, name: b.name ?? null, walls: gedCopy(b.walls || []), zone: b.zone ? gedCopy(b.zone) : null, held: b.held ?? null, opens: rec.opens ?? null }; };

function gedSync(r, j) {
  GED.ver = j.version;
  const here = !!EM.name && undoBase(EM.name) === r.map;
  if (j.record === null) {
    delete GED.revs[r.id]; delete GED.recs[r.id]; delete GED.chk[r.id];
    if (here) { EM.gates = EM.gates.filter(g => g.id !== r.id); if (EM.gsel === r.id) EM.gsel = ""; if (GED.mg === r.id) GED.mg = ""; }
    return;
  }
  GED.revs[r.id] = j.rev; GED.recs[r.id] = j.record;
  if (!here) return;
  const gt = EM.gates.find(g => g.id === r.id);
  if (gt) { gt.walls = gedCopy(j.record.barrier.walls); gt.zone = j.record.barrier.zone ? gedCopy(j.record.barrier.zone) : null; } else if (j.record.barrier && j.record.barrier.map === EM.name) EM.gates.push(gedRow(r.id, j.record));
}

function gedNewText(name, base, map, a, b, spot, z) {
  const zone = `{"center": ${gedPt(z.center)}, "half": ${gedPt(z.half)}, "height": ${gedF(z.height)}, "yaw": ${gedF(z.yaw)}}`;
  const bar = `{"name": ${JSON.stringify(name)}, "map": ${JSON.stringify(map)}, "walls": [[${gedPt(a)}, ${gedPt(b)}]], "sink": 0.0, "radius": ${gedF(z.radius)}, "guard_kind": null, "more_kind": null, "loose": [], "scale": 1.0, "closed_forest_only": false, "held": true, "zone": ${zone}, "spot": ${gedPt(spot)}}`;
  return `{"source": "extra", "setting": "enemy_gates", "map": ${JSON.stringify(base)}, "room": null, "module": null, "timed": false, "opens": null, "watches": [], "requires": null, "is_gate": true, "not_a_gate_reason": null, "guards_can_be_swapped": false, "guards_cannot_be_swapped_reason": "new gate: held, not built until released", "barrier": ${bar}}`;
}

function gedNewReady() { return EM.open && !!S.map && S.map.name === EM.name && !EM.why && !EM.gwhy && !!GED.ver && !GED.off; }
function gedNewSay(text) { GED.nwMsg = text; gedNewShow(); touch(); }
function gedNewOff(text) { GED.nw = null; GED.nwDown = null; GED.nwMsg = text || ""; gedNewShow(); touch(); }
function gedNewShow() {
  let box = $("ged-new");
  if (!box) {
    const inp = el("input", { type: "text", id: "ged-new-name", placeholder: "Place name, e.g. the path to the lake", style: "width:100%;margin:3px 0" });
    const go = el("button", { id: "ged-new-go", textContent: "New gate" });
    go.addEventListener("click", () => {
      if (GED.nw) { gedNewOff("New gate cancelled."); return; }
      const name = inp.value.trim();
      if (!name || !gedNewReady() || GED.busy || EM.busy) return;
      gedAddOff(); if (GED.mg) gedMgOff(""); EM.sel = new Set(); mvClear(); emShow();
      GED.nw = { name, map: EM.name, pts: [] }; GED.nwMsg = "Click the first end of the wall on the floor.";
      gedNewShow(); touch();
    });
    inp.addEventListener("input", gedNewShow);
    box = el("div", { id: "ged-new", style: "margin-top:10px" }, el("div", { textContent: "New gate", style: "font-weight:600" }), inp, el("div", {}, go), el("div", { id: "ged-new-msg", className: "soft" }));
    $("em-info").before(box);
  }
  const inp = $("ged-new-name"), go = $("ged-new-go"), ready = gedNewReady();
  box.style.display = EM.open ? "" : "none";
  inp.disabled = !!GED.nw;
  go.textContent = GED.nw ? "Cancel new gate" : "New gate";
  go.disabled = GED.nw ? false : !(ready && inp.value.trim() && !GED.busy && !EM.busy);
  go.title = ready ? "Type the place name, press this, then click the two ends of the wall and once on the side the guards stand" : (GED.off || EM.gwhy || "Open a map first");
  $("ged-new-msg").textContent = GED.nwMsg;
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
    if (EM.name === nw.map) { EM.gates.push(gedRow(id, j.record)); EM.gsel = id; }
    undoPush(`added gate ${id.replace("extra/", "")}`, [{ kind: "gate", map: base, id, before: null, after: j.record, rev: j.rev }]);
    GED.msg = `Saved: added gate ${id.replace("extra/", "")}. It starts held and opens nothing. ${z.level === "ok" ? "" : "Warning: " + z.text}`;
    done = true;
  } catch (e) { bad = e.message; }
  GED.busy = false;
  GED.nwMsg = done ? `Added ${id.replace("extra/", "")}.` : `Not saved: ${bad}`;
  gedNewShow(); emInfo(); touch();
}

$("gl").addEventListener("pointerdown", e => { GED.nwDown = GED.nw ? [e.clientX, e.clientY, e.button] : null; }, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.nwDown; GED.nwDown = null;
  const nw = GED.nw;
  if (!nw || !d) return;
  if (nw.map !== EM.name || !S.map || S.map.name !== EM.name) { gedNewOff("New gate cancelled: the map changed."); return; }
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
  if (e.key === "Escape" && GED.nw && !/^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "")) gedNewOff("New gate cancelled.");
});
function gedNewDraw(F, g) {
  const nw = GED.nw; if (!nw || nw.map !== EM.name) return;
  const k = devicePixelRatio, ps = nw.pts.map(p => project(F, p));
  if (nw.pts.length >= 2 && ps[0] && ps[1]) { g.strokeStyle = "#ffe066"; g.lineWidth = 3 * k; emLine(F, g, nw.pts[0], nw.pts[1]); }
  ps.forEach((p, i) => { if (p) gedDot(g, p, 6, i < 2 ? "#ffe066" : GED_MG, i === 2); });
}

async function gedDelete(gt) {
  const gid = gt.id, name = gid.replace("extra/", ""), base = undoBase(EM.name);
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
    for (const w of wrote) { const r = EM.rows.find(x => x.id === w.id); if (r) delete r.gate; }
    gedSync({ id: gid, map: base }, { record: null, version: d.version });
    ok = true;
  } catch (e) {
    bad = e.message;
    if (wrote.length) { try { await mvReload(); } catch {} }
  }
  GED.busy = false; EM.busy = false;
  GED.msg = ok ? `Saved: deleted gate ${name}${nGuards ? ` and cleared the gate of ${nGuards} guard${nGuards === 1 ? "" : "s"}` : ""}.` : `Not saved: ${bad}`;
  emShow(); emInfo(); touch();
}
function gedDeleteControls(gt, box) {
  const custom = gt.id.startsWith("extra/gate_"), n = emGuards(gt).length;
  const b = el("button", { id: "ged-del", textContent: "Delete gate", disabled: GED.busy || EM.busy || !custom, title: custom ? `Remove this gate and clear the gate of its ${n} guard${n === 1 ? "" : "s"} (the enemies stay). Ctrl+Z undoes it.` : "Only a custom gate can be deleted here" });
  b.addEventListener("click", () => { gedAddOff(); gedDelete(gt); });
  box.append(el("div", { style: "margin-top:8px" }, b));
}

function gedControls(gt, box) {
  box.append(el("div", { textContent: "Walls", style: "font-weight:600;margin-top:6px" }));
  if (GED.off || !GED.recs[gt.id]) {
    box.append(el("div", { className: "warn", textContent: GED.off || "This gate is not in the gate file: its walls can't be edited." }));
    return;
  }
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
  gedGuardControls(gt, box);
  gedDeleteControls(gt, box);
  box.append(el("div", { id: "ged-msg", className: "soft", textContent: GED.msg || "Drag a white end to move a wall end. Drag inside the zone to move it, a square corner to resize it, the blue dot to turn it (Shift: 15 deg steps). Each change is saved when you let go." }));
}
