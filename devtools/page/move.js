"use strict";
const MV = { picked: new Set(), map: "", drag: null, mouse: null, raf: 0, names: {}, all: [], nmap: "", special: false };
const MV_NAME = /^[a-z][a-z0-9_]{0,47}$/;
const mvVanilla = rows => rows.filter(r => r.origin === "vanilla");
const mvPreview = rows => rows.filter(r => r.fill !== undefined || !!r.draft);
const mvReadOnly = r => r.origin === "vanilla" || r.fill !== undefined || !!r.draft;
function mvRefuse(rows, what) {
  const n = mvVanilla(rows).length, p = mvPreview(rows).length;
  if (!n && !p) return false;
  if (p && !n) {
    emSay(`${p === 1 ? "A fill or reshuffle preview enemy" : `${p} preview enemies`} can't be ${what}: it is preview-only and not saved in enemy_placements.json. Shift+click drops it from the selection.`, true);
    return true;
  }
  emSay(`${n === 1 ? "A vanilla enemy" : `${n} vanilla enemies`}${p ? ` (and ${p} preview)` : ""} can't be ${what}: it is the game's own and is only shown here. Shift+click drops it from the selection.`, true);
  return true;
}
function mvChange(r, set, un) {
  const s = { ...set };
  if (r.origin === "generated") s.origin = "hand";
  return { id: r.id, set: s, unset: (un || []).slice() };
}
const MV_TURN = Math.PI / 12;
const MV_COLOUR = "#ffe066";
const mvRound = (v, n) => Math.round(v * n) / n;
const mvPos = p => p.map(v => mvRound(v, 1000));
const mvAt = e => { const C = $("gl"), b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
const mvTyping = e => /^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "") || !!(e.target || {}).isContentEditable;

function mvRows() {
  if (MV.map !== EM.name) { MV.picked = new Set(); MV.map = EM.name; }
  if (!MV.picked.size || !EM.open || !S.map || S.map.name !== EM.name || EM.why) return [];
  return EM.rows.filter(r => MV.picked.has(r.id));
}
function mvOne() { const rs = mvRows(); return rs.length === 1 ? rs[0] : null; }
function mvHint() {
  const n = mvRows().length;
  if (!n) return "";
  return `${n} selected. Drag moves, drag the arrow tip or Q and E turn, Delete removes, Shift+click adds or drops one, Ctrl+Z undoes.`;
}
function mvRefresh() { emPlaceLine(); emInfo(); touch(); }
function mvClear() { if (!MV.picked.size) return; MV.picked = new Set(); mvRefresh(); }
function mvTurn(a, d) {
  let v = (a + d) % (2 * Math.PI);
  if (v > Math.PI) v -= 2 * Math.PI;
  if (v <= -Math.PI) v += 2 * Math.PI;
  return mvRound(v, 1000);
}

const mvDeg = r => r.origin === "vanilla" || Math.abs(r.rot_y || 0) > 6.5;
const mvRad = r => mvDeg(r) ? (r.rot_y || 0) * Math.PI / 180 : (r.rot_y || 0);
function mvTurnVal(r, raw, d) {
  if (!mvDeg(r)) return mvTurn(raw, d);
  const v = (raw + d * 180 / Math.PI) % 360;
  return mvRound(v < 0 ? v + 360 : v, 10);
}

function mvArrow(F, r) {
  const p = project(F, r.pos); if (!p) return null;
  const a = mvRad(r), q = project(F, [r.pos[0] + Math.sin(a) * 3, r.pos[1], r.pos[2] + Math.cos(a) * 3]);
  let dx = 0, dy = -1;
  if (q) { const l = Math.hypot(q[0] - p[0], q[1] - p[1]); if (l > 1e-3) { dx = (q[0] - p[0]) / l; dy = (q[1] - p[1]) / l; } }
  const len = 32 * devicePixelRatio;
  return { p, tip: [p[0] + dx * len, p[1] + dy * len], d: [dx, dy] };
}

function mvDraw(F, g) {
  const k = devicePixelRatio;
  for (const r of mvRows()) {
    if (!emShown(r)) continue;
    const a = mvArrow(F, r); if (!a) continue;
    g.strokeStyle = MV_COLOUR; g.fillStyle = MV_COLOUR; g.lineWidth = 2.5 * k;
    g.beginPath(); g.arc(a.p[0], a.p[1], 9 * k, 0, 7); g.stroke();
    g.lineWidth = 2 * k; g.beginPath(); g.moveTo(a.p[0] + a.d[0] * 9 * k, a.p[1] + a.d[1] * 9 * k); g.lineTo(a.tip[0], a.tip[1]); g.stroke();
    if (mvReadOnly(r)) continue;
    const on = MV.drag && MV.drag.kind === "turn";
    g.fillStyle = on ? "#fff" : MV_COLOUR; g.strokeStyle = "#000"; g.lineWidth = 1.5 * k;
    g.beginPath(); g.arc(a.tip[0], a.tip[1], 5.5 * k, 0, 7); g.fill(); g.stroke();
  }
}

function mvHitArrow(x, y) {
  const F = frame(), lim = 9 * devicePixelRatio;
  let best = null, bd = lim;
  for (const r of mvRows()) {
    if (!emShown(r) || mvReadOnly(r)) continue;
    const a = mvArrow(F, r); if (!a) continue;
    const d = Math.hypot(a.tip[0] - x, a.tip[1] - y);
    if (d < bd) { bd = d; best = r; }
  }
  return best;
}

function mvPlane(x, y, py) {
  const F = frame(), dx = (x / F.w * 2 - 1) / F.ax, dy = (1 - y / F.h * 2) / F.k, D = add(add(F.f, F.r, dx), F.u, dy);
  if (Math.abs(D[1]) < 1e-9) return null;
  const t = (py - F.e[1]) / D[1];
  return t > 0 ? add(F.e, D, t) : null;
}

function mvApplyDrag() {
  MV.raf = 0;
  const d = MV.drag, m = MV.mouse; if (!d || !m) return;
  if (d.kind === "move") {
    const g = pickGround(m[0], m[1]); if (!g) return;
    const dl = [g[0] - d.g0[0], g[1] - d.g0[1], g[2] - d.g0[2]];
    for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) r.pos = [o.pos[0] + dl[0], o.pos[1] + dl[1], o.pos[2] + dl[2]]; }
  } else {
    const ref = d.orig.get(d.ref.id), g = pickGround(m[0], m[1]) || mvPlane(m[0], m[1], ref.pos[1]); if (!g) return;
    const dx = g[0] - ref.pos[0], dz = g[2] - ref.pos[2];
    if (Math.hypot(dx, dz) < 0.3) return;
    const delta = Math.atan2(dx, dz) - ref.rot;
    for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) r.rot_y = mvTurnVal(r, o.raw, delta); }
  }
  d.moved = true; touch();
}

function mvRestore(d) {
  for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) { r.pos = o.pos; r.rot_y = o.raw; } }
}

async function mvReload() {
  const name = S.map ? S.map.name : "";
  if (!name || name !== EM.name) return;
  const me = S.maps.find(m => m.name === name), age = me ? me.age : "";
  const j = await get("/api/enemies/placements?map=" + encodeURIComponent(undoBase(name)));
  if (EM.name === name) {
    EM.baseRows = j.rows.filter(r => !age || r.age === "both" || r.age === age);
    emSyncRows();
  }
}

function mvSync(rec) {
  const at = EM.baseRows.findIndex(x => x.id === rec.id);
  if (at < 0) return;
  EM.baseRows[at] = { ...EM.baseRows[at], ...emRec(rec) };
  for (const k of ["gate", "behavior"]) if (!(k in rec)) delete EM.baseRows[at][k];
  emSyncRows();
}

async function mvNames() {
  const name = S.map ? S.map.name : "";
  if (!name || MV.nmap === name) return;
  MV.nmap = name;
  try {
    const j = await get("/api/enemies/placements?map=" + encodeURIComponent(undoBase(name)));
    MV.names = j.behaviors || {};
    MV.all = [...new Set(Object.values(MV.names).flat())].sort();
  } catch { MV.nmap = ""; return; }
  mvRefresh();
}

async function mvSave(label, changes, note) {
  if (EM.busy || UNDO.busy || !changes.length) { mvRefresh(); return; }
  const name = S.map.name, base = undoBase(name), entries = [];
  EM.busy = true; emSay(`Saving: ${label}...`);
  let bad = "", flipped = 0;
  try {
    const cur = await get("/api/placements?map=" + encodeURIComponent(base));
    let ver = cur.version;
    const revs = cur.revs, old = new Map(cur.placements.map(r => [r.id, r]));
    const moved = changes.filter(c => c.set.pos);
    if (moved.length) {
      const rj = await post("/api/enemies/room", { map: name, points: moved.map(c => c.set.pos) });
      moved.forEach((c, i) => { c.set.room = rj.rooms[i]; });
    }
    for (const c of changes) {
      const o = old.get(c.id);
      if (!o) throw new Error(`enemy ${c.id} is no longer in the file`);
      const un = c.unset || [], keys = [...Object.keys(c.set), ...un, ...(c.set.pos ? ["spot"] : [])], before = {};
      for (const k of keys) if (k in o) before[k] = o[k];
      const body = { op: "update", id: c.id, version: ver, rev: revs[c.id], record: c.set, variant: name };
      if (un.length) body.unset = un;
      const j = await post("/api/placements/edit", body);
      ver = j.version;
      mvSync(j.record);
      if (o.origin === "generated" && j.record.origin !== "generated") flipped++;
      if (j.changed) {
        const after = {};
        for (const k of keys) after[k] = j.record[k];
        entries.push({ kind: "placement", map: base, id: c.id, before, after, rev: j.rev });
      }
    }
  } catch (e) {
    bad = e.message;
    try { await mvReload(); } catch (e2) { bad += ` (and the enemies can't be re-read: ${e2.message})`; }
  }
  if (entries.length) undoPush(label, entries);
  EM.busy = false;
  if (bad) emSay(`Not saved: ${bad}${entries.length ? ` (${entries.length} of ${changes.length} were saved and can be undone)` : ""}`, true);
  else {
    const tail = [flipped ? (flipped === 1 ? "It is now a hand-placed enemy." : `${flipped} are now hand-placed enemies.`) : "", note || ""].filter(Boolean).join(" ");
    emSay(`Saved: ${label}.${tail ? " " + tail : ""}`, !!note);
  }
  emShow(); mvRefresh();
}

async function mvDelete() {
  const rows = mvRows();
  if (!rows.length || EM.busy || UNDO.busy || mvRefuse(rows, "deleted")) return;
  const name = S.map.name, base = undoBase(name), entries = [], deletedGuards = [];
  const label = rows.length === 1 ? `deleted ${rows[0].kind}` : `deleted ${rows.length} enemies`;
  EM.busy = true; emSay(`Saving: ${label}...`);
  let bad = "";
  try {
    const cur = await get("/api/placements?map=" + encodeURIComponent(base));
    let ver = cur.version;
    const revs = cur.revs, old = new Map(cur.placements.map(r => [r.id, r]));
    for (const r of rows) {
      const o = old.get(r.id);
      if (!o) throw new Error(`enemy ${r.id} is no longer in the file`);
      const j = await post("/api/placements/edit", { op: "delete", id: r.id, version: ver, rev: revs[r.id] });
      ver = j.version;
      entries.push({ kind: "placement", map: base, id: r.id, before: o, after: null, rev: null, at: j.index, raw: j.text });
      const gate = o.gate || (typeof emGuardOf === "function" ? emGuardOf(r)[0] : "");
      if (gate) deletedGuards.push({ id: r.id, gate });
      EM.baseRows = EM.baseRows.filter(x => x.id !== r.id);
      emSyncRows();
      MV.picked.delete(r.id);
    }
  } catch (e) {
    bad = e.message;
    try { await mvReload(); } catch (e2) { bad += ` (and the enemies can't be re-read: ${e2.message})`; }
  }
  let undoRecs = entries;
  if (deletedGuards.length && typeof gedDropWatches === "function") {
    try {
      const dropped = await gedDropWatches(base, deletedGuards);
      if (Array.isArray(dropped) && dropped.length) {
        undoRecs = [...entries, ...dropped];
      }
    } catch (e) {
      bad = bad ? `${bad}; gate watches were not updated: ${e.message}` : `gate watches were not updated: ${e.message}`;
    }
  }
  if (undoRecs.length) undoPush(label, undoRecs);
  EM.busy = false;
  if (bad) emSay(`Not saved: ${bad}${entries.length ? ` (${entries.length} of ${rows.length} were deleted and can be undone)` : ""}`, true);
  else emSay(`Deleted ${entries.length}. Ctrl+Z brings them back.`);
  EM.hover = null; emShow(); mvRefresh();
}

function mvCommit(d) {
  const rows = mvRows();
  if (d.kind === "move") mvSave(rows.length === 1 ? `moved ${rows[0].kind}` : `moved ${rows.length} enemies`, rows.map(r => mvChange(r, { pos: mvPos(r.pos) })));
  else mvSave(rows.length === 1 ? `turned ${rows[0].kind}` : `turned ${rows.length} enemies`, rows.map(r => mvChange(r, { rot_y: r.rot_y })));
}

function mvStart(e, kind, ref) {
  const rows = mvRows();
  if (mvRefuse(rows, kind === "move" ? "moved" : "turned")) return;
  const orig = new Map(rows.map(r => [r.id, { pos: r.pos.slice(), rot: mvRad(r), raw: r.rot_y || 0 }]));
  const [x, y] = mvAt(e);
  let g0 = null;
  if (kind === "move") {
    g0 = pickGround(x, y);
    if (!g0) { emSay("No floor under that click (the Collision layer must be on), so it can't be dragged.", true); return; }
  }
  MV.drag = { kind, g0, orig, ref, moved: false, x0: e.clientX, y0: e.clientY, far: false };
  MV.mouse = [x, y];
  try { $("gl").setPointerCapture(e.pointerId); } catch {}
}

$("gl").addEventListener("pointerdown", e => {
  if (e.button !== 0 || !EM.open || EM.busy || UNDO.busy || MV.drag || emPlacing() || (typeof GED !== "undefined" && (GED.add || GED.nw || GED.mg || GED.drag)) || !S.map || S.map.name !== EM.name || EM.why) return;
  const [x, y] = mvAt(e), a = mvHitArrow(x, y);
  const hit = a || emPick(x, y);
  if (!hit) return;
  e.stopImmediatePropagation(); e.preventDefault(); emDown = null; $("gl").focus();
  EM.gsel = ""; EM.said = null;
  if (a) { mvStart(e, "turn", a); mvRefresh(); return; }
  if (e.shiftKey) { if (MV.picked.has(hit.id)) MV.picked.delete(hit.id); else MV.picked.add(hit.id); mvRefresh(); return; }
  if (!MV.picked.has(hit.id)) MV.picked = new Set([hit.id]);
  MV.map = EM.name;
  mvStart(e, "move", hit);
  mvRefresh();
}, true);

$("gl").addEventListener("pointermove", e => {
  const d = MV.drag; if (!d) return;
  e.stopImmediatePropagation();
  if (!d.far) { if (Math.abs(e.clientX - d.x0) + Math.abs(e.clientY - d.y0) < 4) return; d.far = true; }
  MV.mouse = mvAt(e);
  if (!MV.raf) MV.raf = requestAnimationFrame(mvApplyDrag);
}, true);

$("gl").addEventListener("pointerup", e => {
  const d = MV.drag; if (!d) return;
  MV.drag = null; emDown = null;
  e.stopImmediatePropagation();
  if (MV.raf) { cancelAnimationFrame(MV.raf); MV.raf = 0; mvApplyDrag(); }
  if (d.moved) mvCommit(d); else touch();
}, true);

$("gl").addEventListener("pointercancel", () => {
  const d = MV.drag; if (!d) return;
  MV.drag = null; mvRestore(d); touch();
}, true);

window.addEventListener("keydown", e => {
  if (e.ctrlKey || e.metaKey || e.altKey || mvTyping(e) || !EM.open || document.body.dataset.tab !== "map") return;
  const rows = mvRows(); if (!rows.length) return;
  if (e.key === "Escape") { mvClear(); return; }
  const k = e.key.toLowerCase();
  if (k === "q" || k === "e") {
    e.preventDefault(); e.stopImmediatePropagation();
    if (e.repeat || MV.drag) return;
    const d = k === "q" ? MV_TURN : -MV_TURN;
    if (mvRefuse(rows, "turned")) return;
    mvSave(rows.length === 1 ? `turned ${rows[0].kind}` : `turned ${rows.length} enemies`, rows.map(r => mvChange(r, { rot_y: mvTurnVal(r, r.rot_y || 0, d) })));
  } else if (e.key === "Delete") {
    e.preventDefault(); e.stopImmediatePropagation();
    if (!MV.drag) mvDelete();
  }
}, true);

function mvSwitch(r, on) {
  const un = [];
  if (!on && r.behavior) un.push("behavior");
  const set = on ? { origin: "special", always: true } : { origin: "hand", always: !!r.gate };
  mvSave(on ? `${r.kind} always appears` : `${r.kind} is hand-placed`, [{ id: r.id, set, unset: un }]);
}

function mvBehavior(r, text) {
  const name = text.trim();
  if (name === (r.behavior || "")) return;
  if (name && !MV_NAME.test(name)) { emSay("A behaviour name is lower case letters, digits and underscores, starting with a letter (48 at most).", true); mvRefresh(); return; }
  let note = "";
  if (name && !(MV.names[r.kind] || []).includes(name)) {
    note = MV.all.includes(name)
      ? `Warning: ${name} is not used by ${r.kind} anywhere in the data yet; check the randomizer's code handles it for this kind.`
      : `Warning: ${name} is a new behaviour, not in the data yet; the randomizer needs new code for it.`;
  }
  const un = name ? [] : ["behavior"];
  mvSave(name ? `${r.kind} behaviour ${name}` : `${r.kind} behaviour none`, [{ id: r.id, set: name ? { behavior: name } : {}, unset: un }], note);
  if (name) { MV.names[r.kind] = [...new Set([...(MV.names[r.kind] || []), name])].sort(); MV.all = [...new Set([...MV.all, name])].sort(); }
}

function mvControls(box) {
  const r = mvOne();
  if (!r || (EM.hover && EM.hover.id !== r.id)) return;
  mvNames();
  const part = el("div", { id: "mv-controls" });
  if (r.origin === "vanilla") {
    part.append(el("div", { className: "soft", textContent: "Vanilla: shown only. It can't be moved, turned or deleted." }));
  } else if (r.fill !== undefined || r.draft) {
    part.append(el("div", { className: "soft", textContent: r.draft ? "Reshuffle preview: read-only (not written to enemy_placements.json)." : `Fill ${r.fill} preview: read-only (not stored in enemy_placements.json).` }));
  } else {
    const cb = el("input", { type: "checkbox", id: "mv-always", checked: r.origin === "special" });
    cb.addEventListener("change", () => mvSwitch(r, cb.checked));
    part.append(el("label", { title: "A special enemy appears at every extras amount. Off makes it a hand-placed one." }, cb, el("span", { textContent: " Always appears" })));
    if (r.origin === "special") {
      const list = el("datalist", { id: "mv-behaviors" });
      const mine = MV.names[r.kind] || [];
      for (const n of [...mine, ...MV.all.filter(n => !mine.includes(n))]) list.append(el("option", { value: n }));
      const inp = el("input", { type: "text", id: "mv-behavior", value: r.behavior || "", placeholder: "none", size: 18 });
      inp.setAttribute("list", "mv-behaviors");
      inp.addEventListener("change", () => mvBehavior(r, inp.value));
      part.append(el("div", {}, el("span", { textContent: "Behaviour: " }), inp, list));
    } else if (r.origin === "generated") {
      part.append(el("div", { className: "soft", textContent: "Generated: moving or turning it makes it hand-placed." }));
    }
  }
  box.append(part);
}

function mvPlaceOpt(box) {
  if (!emPlacing()) return;
  const cb = el("input", { type: "checkbox", id: "mv-place-special", checked: MV.special });
  cb.addEventListener("change", () => { MV.special = cb.checked; });
  box.append(el("label", { title: "The enemies you place are special: they always appear." }, cb, el("span", { textContent: " Place as special (always appears)" })));
}

const mvPlaceFirst = emPlace;
emPlace = async function (...a) {
  const n = UNDO.steps.length;
  await mvPlaceFirst(...a);
  if (!MV.special || UNDO.steps.length !== n + 1) return;
  const step = UNDO.steps[n], rec = step.recs[0];
  if (step.recs.length !== 1 || rec.kind !== "placement" || rec.before !== null || !rec.after) return;
  EM.busy = true;
  try {
    const cur = await get("/api/placements?map=" + encodeURIComponent(rec.map));
    const j = await post("/api/placements/edit", { op: "update", id: rec.id, version: cur.version, rev: cur.revs[rec.id], record: { origin: "special", always: true } });
    rec.after = undoCopy(j.record); rec.rev = j.rev; step.label = step.label.replace("placed", "placed special");
    mvSync(j.record);
    emSay(`Placed ${rec.after.kind} as a special enemy (always appears).`);
  } catch (e) { emSay(`Placed, but not made special: ${e.message}`, true); }
  EM.busy = false; emShow(); mvRefresh();
};
