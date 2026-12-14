"use strict";
const GS_NEEDS = ["none", "night", "hookshot", "boomerang", "longshot", "ranged", "bombable", "hammer", "soil-and-bugs", "song", "scarecrow", "fire", "bean", "keys", "lens", "tree", "crate"];
const GS_COUNTED = ["movable", "stay", "gimmick"];
const GS_BLOCKED = ["trick", "mixed"];
const GS_GOLD = "#ffd23f", GS_COLOUR = { wall: "#22d3ee", ground: "#a3e635", crate: "#fb923c", tree: "#10b981" }, GS_ROCK = "#c2410c";
const GS_STAY = 5.0, GS_NEAR = 4.0, GS_LOCK = 1.4, GS_UNDO_MAX = 50, GS_WAIT = 250, GS_ARM_MS = 4000, GS_MARK_MS = 1500;
const GS_BOX_R = { crate: 0.7, tree: 1.2 };
const GS_ROCKS = [["boulder", "Boulder", true], ["hammer_rock", "Hammer Rock", true], ["rock", "Lift Rock", false], ["silver", "Silver Rock", false]];
const GS_MODES = [["off", "Off (Browse)", "0 or Esc"], ["wall", "Wall", "1"], ["ground", "Ground", "2"], ["crate", "Crate", "3"], ["tree", "Tree", "4"]];
const GS_MODE_KEYS = { "0": "off", "1": "wall", "2": "ground", "3": "crate", "4": "tree" };
const GS_FILTERS = [["all", "All"], ["here", "On This Map"], ["placed", "Placed"], ["unplaced", "Unplaced"], ["movable", "Movable"], ["stay", "Stay"], ["gimmick", "Gimmick"], ["blocked", "Blocked (Trick/Mixed)"]];
const GS_BLOCKED_NOTE = "Cannot be relocated yet: logic requires trick or mixed alternatives.";
const GS = { open: false, st: null, why: "", busy: false, filter: "all", q: "", sel: "", mapName: "", mapData: null, mapWhy: "", mapBusy: false, mode: "off", autoAttach: true, glow: false, autoLock: true,
  work: null, base: "", version: "", checks: {}, spotSel: -1, repick: -1, needs: {}, said: null, seq: 0,
  statePromise: null, undo: [], redo: [], markKey: "", markAt: 0, timers: {}, armed: false, armTimer: 0, keysOpen: false, scrollSel: false, mapChecking: false };

const gsR3 = v => Math.round(v * 1000) / 1000;
const gsF1 = v => Math.round((v || 0) * 10) / 10;
const gsWrap = d => gsR3(((d % 360) + 360) % 360);
const gsDeg = r => gsWrap(r * 180 / Math.PI);
const gsRad = d => (d || 0) * Math.PI / 180;
const gsFlat = (a, b) => Math.hypot(a[0] - b[0], a[2] - b[2]);
const gsDist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const gsClass = h => GS.st ? GS.st.classes.find(c => c.hash === h) : null;
const gsEntries = () => GS.work ? GS.work.entries : [];
const gsEntry = h => gsEntries().find(e => e.hash === h) || null;
const gsSpots = h => { const e = gsEntry(h); return e ? e.spots : []; };
const gsDirty = () => !!GS.work && JSON.stringify(GS.work) !== GS.base;
const gsBlocked = c => !!c && GS_BLOCKED.includes(c.status);
const gsSkippedSet = () => new Set((GS.work ? GS.work.skipped : []).map(s => s.name));
const gsKind = s => s.container || (s.surface === "wall" ? "wall" : "ground");
const gsColourOf = s => GS_COLOUR[gsKind(s)];
const gsHere = c => !!c && !!S.map && (c.map_name === S.map.name || (!!GS.mapData && GS.mapData.map === S.map.name && GS.mapData.files.includes(c.file)));
const gsSkull = h => GS.mapData && GS.mapData.map === (S.map && S.map.name) ? GS.mapData.skulltulas.find(k => k.hash === h) : null;
const gsMapReady = () => !!GS.st && !!GS.st.game && !!S.map && !!GS.mapData && GS.mapData.map === S.map.name;
const gsTyping = t => !!t && (!!t.isContentEditable || /^(TEXTAREA|SELECT)$/.test(t.tagName || "") || (t.tagName === "INPUT" && !/^(checkbox|radio|range|button|submit|reset)$/.test(t.type || "")));
function gsTypeLabel(s) {
  if (s.container) return `${s.container === "crate" ? "Crate" : "Tree"} (${s.attach_hash ? "attach" : "new"})`;
  return s.surface === "wall" ? "Wall" : "Ground";
}

function gsSay(text, bad) { GS.said = text ? { text, bad: !!bad } : null; gsShow(); }

function gsSnapText() { return JSON.stringify({ entries: GS.work.entries, skipped: GS.work.skipped, needs: GS.needs }); }

function gsMark(key) {
  if (!GS.work) return;
  const now = Date.now();
  if (key && key === GS.markKey && now - GS.markAt < GS_MARK_MS) { GS.markAt = now; return; }
  GS.markKey = key || ""; GS.markAt = now;
  GS.undo.push(gsSnapText());
  if (GS.undo.length > GS_UNDO_MAX) GS.undo.shift();
  GS.redo = [];
}

function gsRestore(from, to, what) {
  if (!GS.work || GS.busy) return;
  const cur = gsSnapText();
  let snap = from.pop();
  while (snap !== undefined && snap === cur) snap = from.pop();
  if (snap === undefined) { gsSay(`Nothing to ${what}.`); return; }
  to.push(cur);
  if (to.length > GS_UNDO_MAX) to.shift();
  const d = JSON.parse(snap);
  GS.work.entries = d.entries; GS.work.skipped = d.skipped; GS.needs = d.needs || {};
  GS.markKey = ""; GS.repick = -1;
  for (const k of Object.keys(GS.timers)) clearTimeout(GS.timers[k]);
  GS.timers = {};
  const n = gsSpots(GS.sel).length;
  if (GS.spotSel >= n) GS.spotSel = n - 1;
  gsBadge(); touch();
  gsSay(`${what === "undo" ? "Undone" : "Redone"}: ${GS.undo.length} undo and ${GS.redo.length} redo step${GS.undo.length + GS.redo.length === 1 ? "" : "s"} left.`);
  gsAutoCheck(GS.sel);
}

function gsUndo() { gsRestore(GS.undo, GS.redo, "undo"); }
function gsRedo() { gsRestore(GS.redo, GS.undo, "redo"); }

function gsLoad() {
  if (!GS.statePromise) GS.statePromise = gsLoadRun().finally(() => { GS.statePromise = null; });
  return GS.statePromise;
}

async function gsLoadRun() {
  const seq = ++GS.seq;
  GS.why = "loading..."; gsShow();
  try {
    const st = await get("/api/gs/state");
    if (seq !== GS.seq) return;
    GS.st = st; GS.why = "";
    if (!GS.work || !gsDirty()) {
      GS.work = JSON.parse(JSON.stringify(st.positions)); GS.base = JSON.stringify(GS.work); GS.version = st.version; GS.checks = {};
      GS.undo = []; GS.redo = []; GS.markKey = "";
    }
  } catch (e) {
    if (seq !== GS.seq) return;
    GS.why = `The Gold Skulltula data can't be read: ${e.message}`;
  }
  gsBadge(); gsShow(); GS.mapName = ""; gsMapLoad(); touch();
}

async function gsMapLoad() {
  if (!GS.open || !S.map || !GS.st || !GS.st.game || GS.mapBusy || GS.mapName === S.map.name) return;
  const name = S.map.name;
  GS.mapName = name; GS.mapBusy = true; GS.mapWhy = "";
  try {
    const j = await get("/api/gs/map?name=" + encodeURIComponent(name));
    if (S.map && S.map.name === name) GS.mapData = j;
  } catch (e) {
    GS.mapData = null; GS.mapWhy = `Skulltulas of ${name} can't be read: ${e.message}`;
  }
  GS.mapBusy = false;
  gsShow(); touch();
  gsAutoCheck(GS.sel);
}

function gsCounts() {
  if (!GS.st) return { placed: 0, total: 0 };
  let placed = 0, total = 0;
  for (const c of GS.st.classes) if (GS_COUNTED.includes(c.status)) { total++; if (gsSpots(c.hash).length) placed++; }
  return { placed, total };
}

function gsBadge() {
  const b = $("gs-badge"); if (!b) return;
  const n = gsCounts();
  b.textContent = GS.st ? `GS ${n.placed}/${n.total}${gsDirty() ? "*" : ""}` : "GS";
}

function gsDisarm() { GS.armed = false; clearTimeout(GS.armTimer); GS.armTimer = 0; }

function gsClose() {
  if (!GS.open) return;
  GS.open = false; GS.mode = "off"; GS.repick = -1; gsDisarm();
  gsShow(); touch();
}

function gsToggle() {
  GS.open = !GS.open;
  if (GS.open && typeof EM !== "undefined" && EM.open) $("em-btn").click();
  if (GS.open) { if (!GS.st) gsLoad(); else { GS.mapName = ""; gsMapLoad(); } }
  else { GS.mode = "off"; GS.repick = -1; gsDisarm(); }
  gsShow(); touch();
}

function gsMatches(c) {
  const f = GS.filter, n = gsSpots(c.hash).length;
  if (f === "here" && !gsHere(c)) return false;
  if (f === "placed" && !n) return false;
  if (f === "unplaced" && (n || !GS_COUNTED.includes(c.status))) return false;
  if (["movable", "stay", "gimmick"].includes(f) && c.status !== f) return false;
  if (f === "blocked" && !gsBlocked(c)) return false;
  const q = GS.q.trim().toLowerCase();
  if (q && ![c.name, c.hash, c.region, c.map_name || "", c.status].some(t => (t || "").toLowerCase().includes(q))) return false;
  return true;
}

function gsFilterCount(key) {
  if (!GS.st) return 0;
  const keep = GS.filter, q = GS.q; GS.filter = key; GS.q = "";
  const n = GS.st.classes.filter(gsMatches).length;
  GS.filter = keep; GS.q = q;
  return n;
}

function gsPill(text, cls, title) { return el("span", { className: "gs-pill " + (cls || ""), textContent: text, title: title || "" }); }

function gsHeader(box) {
  const n = gsCounts();
  box.append(el("h3", { textContent: "Gold Skulltulas" }));
  const bar = el("div", { className: "gs-prog", title: "Skulltulas with at least one candidate spot, out of the movable, stay and gimmick ones" }, el("span", { style: `width:${n.total ? Math.round(n.placed * 100 / n.total) : 0}%` }));
  box.append(el("div", { className: "row" }, el("b", { textContent: `Placed: ${n.placed} / ${n.total}` }), el("span", { className: "soft", textContent: "movable+stay+gimmick" })), bar);
  const p = GS.st.paths;
  box.append(el("div", { className: "soft gs-path", textContent: `Saves to ${p.positions_path}`, title: `Classes from ${p.classes_path}` }));
  for (const w of GS.st.notes || []) box.append(el("div", { className: "warn", textContent: w }));
  const pills = el("div", { className: "row gs-filters" });
  for (const [k, label] of GS_FILTERS) {
    const b = el("button", { className: "dt-chip" + (GS.filter === k ? " on" : ""), textContent: `${label} (${gsFilterCount(k)})` });
    b.addEventListener("click", () => { GS.filter = k; gsShow(); });
    pills.append(b);
  }
  const chk = el("button", { className: "gs-checkmap", textContent: GS.mapChecking ? "Checking..." : "Check Map", disabled: GS.mapChecking || !gsMapReady(), title: "Run the spot rules on every placed spot of the open map" });
  chk.addEventListener("click", gsCheckMap);
  pills.append(chk);
  box.append(pills);
  const q = el("input", { type: "search", id: "gs-q", placeholder: "Search name, region, map or hash", value: GS.q, style: "width:100%; margin-top:5px" });
  q.addEventListener("input", () => { GS.q = q.value; gsList($("gs-list")); });
  box.append(q);
}

function gsList(list) {
  if (!list || !GS.st) return;
  list.replaceChildren();
  const skipped = gsSkippedSet();
  const rows = GS.st.classes.filter(gsMatches);
  if (!rows.length) list.append(el("div", { className: "soft", textContent: "no Skulltula matches" }));
  for (const c of rows) {
    const n = gsSpots(c.hash).length;
    const d = el("div", { className: "gs-item" + (GS.sel === c.hash ? " on" : ""), title: c.note || "" });
    d.append(el("span", { className: "gs-name", textContent: c.name }));
    const tags = el("span", { className: "gs-tags" }, gsPill(c.status, "st-" + c.status));
    if (c.sub_area) tags.append(gsPill("sub-area", "warn", "Sits in a sub-area of its region: a new spot may change what reaches it"));
    if (skipped.has(c.name)) tags.append(gsPill("skipped", "dim"));
    tags.append(gsPill(n >= 2 ? "2+" : String(n), n ? "ok" : "dim", `${n} candidate spot(s) besides vanilla`));
    d.append(tags);
    d.addEventListener("click", () => gsGo(c.hash));
    list.append(d);
  }
}

function gsPick(hash) {
  if (hash !== GS.sel) GS.mode = "off";
  GS.sel = hash; GS.spotSel = -1; GS.repick = -1;
}

function gsGo(hash) {
  const c = gsClass(hash); if (!c) return;
  gsPick(hash);
  if (c.map_name && c.pos) {
    const view = { t: c.pos.slice(), d: 18, yaw: S.yaw, pitch: Math.min(-0.35, S.pitch), mode: "orbit" };
    if (!S.map || S.map.name !== c.map_name) openMap(c.map_name, view);
    else { Object.assign(S, view); modeShow(); changed(); gsAutoCheck(hash); }
  } else gsSay(GS.st && !GS.st.game ? "Open a game to jump to this Skulltula's map." : `${c.name} was not found on any map of the open game.`, true);
  gsShow(); touch();
}

function gsNavList() {
  if (!GS.st) return [];
  const sk = gsSkippedSet();
  return GS.st.classes.filter(c => GS_COUNTED.includes(c.status) && !gsSpots(c.hash).length && !sk.has(c.name));
}

function gsNav(dir) {
  if (!GS.st) return;
  const all = GS.st.classes, L = all.length, sk = gsSkippedSet(), cur = all.findIndex(c => c.hash === GS.sel);
  const start = cur >= 0 ? cur : (dir > 0 ? -1 : L);
  for (let n = 1; n <= L; n++) {
    const c = all[(((start + dir * n) % L) + L) % L];
    if (c.hash === GS.sel || !GS_COUNTED.includes(c.status) || gsSpots(c.hash).length || sk.has(c.name)) continue;
    GS.scrollSel = true;
    gsGo(c.hash);
    return;
  }
  gsSay("Every movable, stay and gimmick Skulltula has a spot or is skipped.");
}

function gsFocus(p) {
  if (!p) return;
  S.t = p.slice(); if (S.mode !== "orbit") { S.mode = "orbit"; modeShow(); } S.d = Math.min(S.d, 14); changed();
}

function gsWarp(p) {
  if (!p) return;
  const why = typeof warpWhy === "function" ? warpWhy() : "the live game panel is not loaded";
  if (why) { toast("Can't warp: " + why); return; }
  warpAsk(p); toast("Warp asked, watch the Running game card for the answer.");
}

function gsNeedsOf(hash) {
  const e = gsEntry(hash), c = gsClass(hash);
  if (e) return e.needs;
  if (GS.needs[hash]) return GS.needs[hash];
  return c && c.needs ? c.needs.slice() : ["none"];
}

function gsSetNeed(hash, n, on) {
  gsMark();
  let list = gsNeedsOf(hash).filter(x => x !== n);
  if (on) list = n === "none" ? ["none"] : list.filter(x => x !== "none").concat(n);
  if (!list.length) list = ["none"];
  const e = gsEntry(hash);
  if (e) e.needs = list; else GS.needs[hash] = list;
  gsShow(); gsRecheckAll(hash);
}

function gsToggleSkip(c, on) {
  gsMark();
  const s = GS.work.skipped.filter(x => x.name !== c.name);
  if (on) s.push({ name: c.name, hash: c.hash });
  GS.work.skipped = s;
  gsBadge(); gsShow();
}

function gsEnsure(c) {
  let e = gsEntry(c.hash);
  if (!e) {
    e = { hash: c.hash, name: c.name, file: c.file || "", needs: gsNeedsOf(c.hash).slice(), spots: [] };
    GS.work.entries.push(e);
  }
  return e;
}

function gsPrune(hash) {
  const e = gsEntry(hash);
  if (e && !e.spots.length) { GS.needs[hash] = e.needs; GS.work.entries = GS.work.entries.filter(x => x !== e); }
}

function gsLocks(needs, at) {
  const out = [];
  if (needs.includes("bombable")) out.push({ kind: "boulder", at: at.slice() });
  if (needs.includes("hammer")) out.push({ kind: "hammer_rock", at: at.slice() });
  return out;
}

function gsCamFacing(at) {
  const e = eye();
  return gsDeg(Math.atan2(e[0] - at[0], e[2] - at[2]));
}

function gsAttachers(boxHash) {
  const out = [];
  for (const e of gsEntries()) e.spots.forEach((s, k) => { if (s.attach_hash === boxHash) out.push([e.hash, k]); });
  return out;
}

function gsClaimedFor(box, hash, i) {
  if (box.groups.some(g => !g.gs.includes(hash))) return true;
  return gsAttachers(box.hash).some(([h, k]) => h !== hash || (i !== undefined && k !== i));
}

function gsUsers(box, hash) {
  const logic = box.groups.filter(g => !g.gs.includes(hash)).map(g => g.logic);
  return logic.concat(gsAttachers(box.hash).map(([h, k]) => `${(gsClass(h) || {}).name || "GS " + h} spot #${k + 1}`));
}

function gsNearBox(at, kind, hash, i) {
  if (!GS.mapData) return null;
  let best = null, bd = GS_NEAR;
  for (const b of GS.mapData.containers) {
    if (b.kind !== kind || gsClaimedFor(b, hash, i)) continue;
    const d = gsDist(b.pos, at);
    if (d <= bd) { bd = d; best = b; }
  }
  return best;
}

function gsSnapBox(s, hash, i) {
  if (!gsMapReady() || !s.container) return null;
  let best = null, bd = Infinity;
  for (const b of GS.mapData.containers) {
    if (b.kind !== s.container || gsClaimedFor(b, hash, i)) continue;
    const d = gsDist(b.pos, s.to);
    if (d < bd) { bd = d; best = b; }
  }
  return best ? { b: best, d: bd } : null;
}

function gsSnapTo(c, s, i, b) {
  gsMark();
  const old = s.to.slice();
  s.attach_hash = b.hash; s.to = b.pos.slice(); delete s.facing; delete s.surface;
  for (const o of s.obstacles || []) if ((o.kind === "boulder" || o.kind === "hammer_rock") && gsDist(o.at, old) <= GS_LOCK) o.at = s.to.slice();
  GS.spotSel = i;
  gsSay(`Spot #${i + 1} snapped to ${b.kind} ${b.hash}.`);
  gsEdited(c.hash, i);
}

function gsPlace(h, box) {
  const c = gsClass(GS.sel); if (!c) return;
  gsMark();
  const at = h.at.map(gsR3), mode = GS.mode;
  let s;
  if (mode === "wall") s = { to: at, surface: "wall", facing: gsDeg(Math.atan2(h.normal[0], h.normal[2])) };
  else if (mode === "ground") s = { to: at, surface: "ground", facing: gsCamFacing(at) };
  else {
    const b = box || (GS.autoAttach ? gsNearBox(at, mode, c.hash, GS.repick) : null);
    s = b ? { to: b.pos.slice(), container: mode, attach_hash: b.hash } : { to: at, container: mode, facing: gsCamFacing(at) };
  }
  const e = gsEnsure(c);
  if (GS.autoLock) { const o = gsLocks(e.needs, s.to); if (o.length) s.obstacles = o; }
  if (GS.repick >= 0 && e.spots[GS.repick]) {
    const old = e.spots[GS.repick];
    if (old.obstacles && !s.obstacles) s.obstacles = old.obstacles;
    e.spots[GS.repick] = s; GS.spotSel = GS.repick; GS.repick = -1;
  } else { e.spots.push(s); GS.spotSel = e.spots.length - 1; }
  gsSay(`Added ${gsTypeLabel(s)} spot #${GS.spotSel + 1} at ${two(s.to)}.`);
  gsCheck(c.hash, GS.spotSel); gsBadge(); touch();
}

const gsSig = (hash, s) => JSON.stringify([gsNeedsOf(hash), s]);
async function gsCheck(hash, i) {
  const s = gsSpots(hash)[i]; if (!s || !S.map || !GS.st || !GS.st.game) return null;
  const key = hash + "#" + i, sig = gsSig(hash, s);
  clearTimeout(GS.timers[key]); delete GS.timers[key];
  GS.checks[key] = { sig, busy: true };
  gsPaintSpot(hash, i);
  let res;
  try {
    res = await post("/api/gs/check-spot", { map: S.map.name, hash, spot: s, needs: gsNeedsOf(hash) });
  } catch (e) {
    res = { ok: false, errors: [e.message], warnings: [] };
  }
  if (GS.checks[key] && GS.checks[key].sig === sig) { GS.checks[key] = { sig, res }; gsPaintSpot(hash, i); }
  return res;
}

function gsRecheckAll(hash) { gsSpots(hash).forEach((_, i) => gsCheck(hash, i)); }

function gsAutoCheck(hash) {
  const c = gsClass(hash);
  if (!c || gsBlocked(c) || !gsMapReady() || !gsHere(c)) return;
  gsSpots(hash).forEach((s, i) => {
    const k = GS.checks[hash + "#" + i];
    if ((!k || k.sig !== gsSig(hash, s)) && !GS.timers[hash + "#" + i]) gsCheck(hash, i);
  });
}

async function gsCheckMap() {
  if (GS.mapChecking || !gsMapReady()) return;
  const name = S.map.name, jobs = [];
  for (const c of GS.st.classes) if (gsHere(c) && !gsBlocked(c)) gsSpots(c.hash).forEach((_, i) => jobs.push([c.hash, i]));
  if (!jobs.length) { gsSay(`No placed spots on ${name} yet.`); return; }
  GS.mapChecking = true;
  gsSay(`Checking ${jobs.length} spot${jobs.length === 1 ? "" : "s"} on ${name}...`);
  const tally = { ok: 0, warn: 0, bad: 0 };
  let next = 0;
  const run = async () => {
    while (next < jobs.length) {
      const [h, i] = jobs[next++];
      const r = await gsCheck(h, i);
      if (!r || (r.errors && r.errors.length)) tally.bad++;
      else if (r.warnings && r.warnings.length) tally.warn++;
      else tally.ok++;
    }
  };
  await Promise.all([run(), run(), run(), run()]);
  GS.mapChecking = false;
  const skulls = new Set(jobs.map(j => j[0])).size;
  gsSay(`Check Map ${name}: ${jobs.length} spot${jobs.length === 1 ? "" : "s"} on ${skulls} Skulltula${skulls === 1 ? "" : "s"}: ${tally.ok} OK, ${tally.warn} warning${tally.warn === 1 ? "" : "s"}, ${tally.bad} error${tally.bad === 1 ? "" : "s"}.`, tally.bad > 0);
}

function gsCheckOf(hash, i) {
  const s = gsSpots(hash)[i], c = GS.checks[hash + "#" + i];
  if (!s || !c || c.sig !== gsSig(hash, s)) return null;
  return c;
}

function gsBadgeOf(hash, i) {
  const c = gsCheckOf(hash, i);
  if (!c) return gsPill("not checked", "dim", GS.st && GS.st.game ? "Click Check to run the spot rules" : "Open a game to run the spot rules");
  if (c.busy) return gsPill("checking...", "dim");
  const r = c.res;
  if (r.errors && r.errors.length) return gsPill(`${r.errors.length} error${r.errors.length > 1 ? "s" : ""}`, "bad", r.errors.join("\n"));
  if (r.warnings && r.warnings.length) return gsPill(`${r.warnings.length} warning${r.warnings.length > 1 ? "s" : ""}`, "warn", r.warnings.join("\n"));
  return gsPill("OK", "ok");
}

function gsShiftChecks(hash, at, delta) {
  const pre = hash + "#", moved = {};
  for (const [k, v] of Object.entries(GS.checks)) {
    if (!k.startsWith(pre)) { moved[k] = v; continue; }
    const n = +k.slice(pre.length);
    if (n < at) moved[k] = v;
    else if (delta > 0) moved[pre + (n + 1)] = v;
    else if (n > at) moved[pre + (n - 1)] = v;
  }
  GS.checks = moved;
  for (const k of Object.keys(GS.timers)) if (k.startsWith(pre)) { clearTimeout(GS.timers[k]); delete GS.timers[k]; }
}

function gsPaintSpot(hash, i) {
  const panel = $("gs-panel");
  if (!panel || !GS.open || hash !== GS.sel) return;
  const card = panel.querySelector(`.gs-spot[data-i="${i}"]`), c = gsClass(hash), s = gsSpots(hash)[i];
  if (!card || !c || !s || card.dataset.hash !== hash) return;
  const b = card.querySelector(".gs-badge-slot"), d = card.querySelector(".gs-detail");
  if (b) b.replaceChildren(gsBadgeOf(hash, i));
  if (d) d.replaceChildren(...gsDetail(c, s, i));
}

function gsFootPaint() {
  const panel = $("gs-panel"), f = panel && panel.querySelector(".gs-foot");
  if (f) f.replaceWith(gsFoot());
}

function gsEdited(hash, i) { gsCheck(hash, i); gsBadge(); touch(); }

function gsEditSoon(hash, i) {
  const key = hash + "#" + i;
  clearTimeout(GS.timers[key]);
  GS.timers[key] = setTimeout(() => { delete GS.timers[key]; gsCheck(hash, i); }, GS_WAIT);
  gsBadge(); gsFootPaint(); touch();
}

function gsNum(v, step, set, opt) {
  const o = opt || {};
  const n = el("input", { type: "number", step: String(step), value: String(v), className: o.cls || "", style: o.cls ? "" : `width:${o.w || "6.2em"}` });
  if (o.key) n.dataset.gsf = o.key;
  n.addEventListener("input", () => { const x = parseFloat(n.value); if (Number.isFinite(x)) set(x); });
  if (o.done) n.addEventListener("change", () => o.done(n));
  return n;
}

function gsObstacles(c, s, i, box) {
  const list = el("div", { className: "gs-obs" });
  (s.obstacles || []).forEach((o, k) => {
    const rm = el("button", { textContent: "x", title: "Remove this obstacle" });
    rm.addEventListener("click", () => { gsMark(); s.obstacles.splice(k, 1); if (!s.obstacles.length) delete s.obstacles; gsEdited(c.hash, i); gsShow(); });
    const key = `${c.hash}#${i}:obs${k}`;
    const coords = el("span", {}, ...[0, 1, 2].map(a => gsNum(o.at[a], 0.1, x => { gsMark(key); o.at[a] = gsR3(x); gsEditSoon(c.hash, i); }, { w: "5.4em", key: `${key}:${a}` })));
    list.append(el("div", { className: "row" }, el("span", { className: "gs-dia", style: `background:${GS_ROCK}` }), el("span", { textContent: o.kind }), coords, rm));
  });
  const add = el("div", { className: "row" }, el("span", { className: "soft", textContent: "Add:" }));
  for (const [kind, label, locks] of GS_ROCKS) {
    const b = el("button", { textContent: label, title: locks ? "Locks the spot: placed on it (within 1.4 m)" : "Blocks the way: placed 3.5 m in front of the spot, keep it on a floor and away from doors" });
    b.addEventListener("click", () => {
      gsMark();
      const f = gsRad(s.facing), at = locks ? s.to.slice() : [gsR3(s.to[0] + Math.sin(f) * 3.5), s.to[1], gsR3(s.to[2] + Math.cos(f) * 3.5)];
      (s.obstacles = s.obstacles || []).push({ kind, at });
      gsEdited(c.hash, i); gsShow();
    });
    add.append(b);
  }
  list.append(add);
  box.append(list);
}

function gsDetail(c, s, i) {
  const out = [], chk = gsCheckOf(c.hash, i);
  if (chk && chk.res) {
    const r = chk.res, info = [];
    if (r.height !== undefined && r.height !== null) info.push(`${r.height} m above floor`);
    if (r.distance !== undefined) info.push(`${r.distance} m from vanilla`);
    if (r.room !== undefined && r.room !== null) info.push(`room ${r.room}`);
    if (info.length) out.push(el("div", { className: "soft", textContent: info.join(", ") }));
    for (const m of r.errors || []) out.push(el("div", { className: "gs-err", textContent: m }));
    for (const m of r.warnings || []) out.push(el("div", { className: "warn", textContent: m }));
    const nb = r.nearest_container, mb = nb && GS.mapData ? GS.mapData.containers.find(b => b.hash === nb.hash) : null;
    if (nb && !s.container && !s.attach_hash && !nb.claimed && !(mb && gsClaimedFor(mb, c.hash, i))) {
      const b = el("button", { textContent: `Attach to ${nb.kind} ${nb.dist} m away`, title: nb.hash });
      b.addEventListener("click", () => { gsMark(); s.container = nb.kind; s.attach_hash = nb.hash; s.to = nb.pos.slice(); delete s.surface; delete s.facing; gsEdited(c.hash, i); gsShow(); });
      out.push(el("div", { className: "row" }, b));
    }
  }
  if (s.container && !s.attach_hash) {
    const near = gsSnapBox(s, c.hash, i);
    if (near) {
      const b = el("button", { textContent: `Snap nearest (${near.d.toFixed(1)}m)`, title: `Attach this spot to the nearest free ${s.container} (${near.b.hash}) and move it there` });
      b.addEventListener("click", () => gsSnapTo(c, s, i, near.b));
      out.push(el("div", { className: "row" }, b));
    }
  }
  return out;
}

function gsSpotCard(c, s, i) {
  const card = el("div", { className: "gs-spot" + (GS.spotSel === i ? " on" : "") });
  card.dataset.i = String(i); card.dataset.hash = c.hash;
  card.addEventListener("click", ev => { if (ev.target === card) { GS.spotSel = i; gsShow(); touch(); } });
  card.append(el("div", { className: "row" }, el("b", { textContent: `#${i + 1}` }), gsPill(gsTypeLabel(s), "k-" + gsKind(s)), el("span", { className: "gs-badge-slot" }, gsBadgeOf(c.hash, i))));
  if (s.attach_hash) {
    const clr = el("button", { textContent: "Clear attach", title: "Make this a new crate or tree at the same spot" });
    clr.addEventListener("click", () => { gsMark(); delete s.attach_hash; s.facing = s.facing || 0; gsEdited(c.hash, i); gsShow(); });
    const re = el("button", { textContent: "Re-pick", title: "Click another crate or tree on the map for this spot" });
    re.addEventListener("click", () => { GS.repick = i; GS.mode = s.container; GS.glow = true; gsSay(`Click a ${s.container} on the map for spot #${i + 1}.`); touch(); });
    card.append(el("div", { className: "row gs-attach" }, gsPill("attach " + s.attach_hash, "k-" + s.container, "attach_hash"), clr, re));
  }
  const tk = `${c.hash}#${i}:to`;
  card.append(el("div", { className: "row" }, el("span", { className: "soft", textContent: "to" }), ...[0, 1, 2].map(a => gsNum(s.to[a], 0.1, x => { gsMark(tk); s.to[a] = gsR3(x); gsEditSoon(c.hash, i); }, { key: `${tk}${a}` }))));
  if (!s.attach_hash) {
    const fv = s.facing === undefined ? 0 : s.facing, fk = `${c.hash}#${i}:facing`;
    const slide = el("input", { type: "range", min: "0", max: "360", step: "1", value: String(fv), style: "flex:1" });
    const num = gsNum(gsF1(fv), 1, x => { gsMark(fk); s.facing = gsWrap(x); slide.value = String(s.facing); gsEditSoon(c.hash, i); }, { cls: "gs-facing", key: fk, done: n => { n.value = String(gsF1(s.facing)); } });
    slide.addEventListener("input", () => { gsMark(fk); s.facing = gsWrap(+slide.value); num.value = String(gsF1(s.facing)); gsEditSoon(c.hash, i); });
    card.append(el("div", { className: "row" }, el("span", { className: "soft", textContent: "facing" }), slide, num));
  }
  const rot = el("input", { type: "text", placeholder: "rotate: x, y, z radians (optional)", value: s.rotate ? s.rotate.join(", ") : "", style: "flex:1" });
  rot.dataset.gsf = `${c.hash}#${i}:rot`;
  rot.addEventListener("change", () => {
    const v = rot.value.split(",").map(t => parseFloat(t.trim()));
    if (rot.value.trim() && !(v.length === 3 && v.every(Number.isFinite))) { gsSay("rotate needs three numbers", true); return; }
    gsMark();
    if (!rot.value.trim()) delete s.rotate; else s.rotate = v.map(gsR3);
    gsEdited(c.hash, i); gsFootPaint();
  });
  card.append(el("div", { className: "row" }, rot));
  gsObstacles(c, s, i, card);
  const acts = el("div", { className: "row" });
  const btn = (t, f, title, cls) => { const b = el("button", { textContent: t, title: title || "", className: cls || "" }); b.addEventListener("click", f); acts.append(b); };
  btn("Focus", () => { GS.spotSel = i; gsFocus(s.to); gsShow(); });
  btn("Warp Link here", () => gsWarp(s.to), "Needs a running game in this map", "warpbtn");
  btn("Check", () => gsCheck(c.hash, i), "Run the spot rules on this spot");
  btn("Duplicate", () => {
    gsMark();
    const e = gsEntry(c.hash);
    gsShiftChecks(c.hash, i + 1, 1);
    e.spots.splice(i + 1, 0, JSON.parse(JSON.stringify(s))); GS.spotSel = i + 1;
    gsBadge(); gsShow(); gsCheck(c.hash, i + 1); touch();
  });
  btn("Delete", () => {
    gsMark();
    const e = gsEntry(c.hash);
    gsShiftChecks(c.hash, i, -1);
    e.spots.splice(i, 1); gsPrune(c.hash); GS.spotSel = -1;
    gsBadge(); gsShow(); touch();
  });
  card.append(acts);
  card.append(el("div", { className: "gs-detail" }, ...gsDetail(c, s, i)));
  return card;
}

function gsSetMode(k) {
  const c = gsClass(GS.sel);
  if (k !== "off") {
    if (!c) { gsSay("Pick a Skulltula first.", true); return; }
    if (gsBlocked(c)) { gsSay(GS_BLOCKED_NOTE, true); return; }
    if (!gsHere(c)) { gsSay("Open this Skulltula's map to add spots.", true); return; }
  }
  GS.mode = k; GS.repick = -1; gsShow(); touch();
}

function gsModeBar(c, box) {
  const blocked = gsBlocked(c), here = gsHere(c);
  const bar = el("div", { className: "row gs-modes" });
  for (const [k, label, key] of GS_MODES) {
    const b = el("button", { className: "dt-chip" + (GS.mode === k ? " on" : ""), textContent: label, disabled: k !== "off" && (blocked || !here), title: `Shortcut: ${key}` });
    b.addEventListener("click", () => gsSetMode(k));
    bar.append(b);
  }
  box.append(el("h3", { textContent: "Placement", style: "margin-top:10px" }), bar);
  if (!blocked && !here) box.append(el("div", { className: "soft", textContent: "Open this Skulltula's map to add spots." }));
  else if (!blocked && GS.mode !== "off") box.append(el("div", { className: "soft", textContent: GS.repick >= 0 ? `Click a ${GS.mode} for spot #${GS.repick + 1}. Esc stops.` : `Click the map to add a ${GS.mode} spot. Shift+click selects a Skulltula. Esc stops.` }));
  const opt = (text, on, set, title) => { const cb = el("input", { type: "checkbox", checked: on }); cb.addEventListener("change", () => { set(cb.checked); gsShow(); touch(); }); return el("label", { title: title || "" }, cb, el("span", { textContent: text })); };
  const opts = el("div", { className: "gs-opts" });
  if (GS.mode === "crate" || GS.mode === "tree") opts.append(opt(`Auto-attach existing nearby (<= ${GS_NEAR} m)`, GS.autoAttach, v => { GS.autoAttach = v; }, "A click near a free crate or tree attaches to it, a click in the open adds a new one"));
  opts.append(opt("Highlight containers", GS.glow, v => { GS.glow = v; }, "Ring every crate (orange, C) and tree (green, T) on the map. Grey rings are already used."));
  opts.append(opt("Auto-add locking obstacle", GS.autoLock, v => { GS.autoLock = v; }, "bombable adds a boulder and hammer adds a hammer rock on each new spot"));
  box.append(opts);
}

function gsNeedsBox(c, box) {
  const now = gsNeedsOf(c.hash), blocked = gsBlocked(c);
  const row = el("div", { className: "gs-needs" });
  for (const n of GS_NEEDS) {
    const b = el("button", { className: "dt-chip" + (now.includes(n) ? " on" : ""), textContent: n, disabled: blocked });
    b.addEventListener("click", () => gsSetNeed(c.hash, n, !now.includes(n)));
    row.append(b);
  }
  const same = c.needs && JSON.stringify(c.needs) === JSON.stringify(now);
  const label = blocked ? `needs (locked for a ${c.status} class)` : same ? "needs (from the class table)" : "needs (edited, the class table says " + ((c.needs || []).join("+") || "none") + ")";
  box.append(el("div", { className: "soft", textContent: label }), row);
  const skip = el("input", { type: "checkbox", checked: gsSkippedSet().has(c.name) });
  skip.addEventListener("change", () => gsToggleSkip(c, skip.checked));
  box.append(el("label", { style: "margin-top:4px" }, skip, el("span", { textContent: "Mark skipped" })));
}

function gsNavBar(box) {
  const left = gsNavList().length;
  const prev = el("button", { textContent: "◀ Prev", disabled: !left, title: "Previous unplaced movable, stay or gimmick Skulltula (shortcut: [)" });
  prev.addEventListener("click", () => gsNav(-1));
  const next = el("button", { textContent: "Next Unplaced ▶", disabled: !left, title: "Next unplaced movable, stay or gimmick Skulltula (shortcut: ])" });
  next.addEventListener("click", () => gsNav(1));
  box.append(el("div", { className: "row gs-nav" }, prev, el("span", { className: "soft", textContent: `${left} unplaced left` }), next));
}

function gsInspector(box) {
  gsNavBar(box);
  const c = gsClass(GS.sel);
  if (!c) { box.append(el("div", { className: "soft", textContent: "Pick a Skulltula in the list, or Shift+click a gold marker on the map." })); return; }
  box.append(el("h3", { textContent: "Selected", style: "margin-top:10px" }));
  const copyBtn = el("button", { textContent: c.hash, title: "Copy the hash" });
  copyBtn.addEventListener("click", () => copy(c.hash, copyBtn));
  const dl = el("dl", { className: "gs-dl" });
  const put = (k, v) => { if (v !== null && v !== undefined && v !== "") dl.append(el("dt", { textContent: k }), typeof v === "string" ? el("dd", { textContent: v }) : el("dd", {}, v)); };
  put("Name", c.name); put("Hash", copyBtn); put("Map", c.map_name ? `${c.map_name} (${c.file})` : c.file || "not found in the open game");
  put("Room", c.room === null || c.room === undefined ? "" : String(c.room)); put("Region", c.region);
  put("Status", gsPill(c.status, "st-" + c.status)); put("Needs", (c.needs || []).join("+") || "none (see note)"); put("Strict", (c.strict || []).join("+"));
  if (c.trickless) put("Trickless", c.trickless.join(" or "));
  if (c.tricks && c.tricks.length) put("Tricks", c.tricks.join(", "));
  if (c.nocturnal) put("Night", "comes out only at night");
  if (c.decoy === false) put("Decoy", "peaceful area: no decoy Skullwalltula is left behind");
  if (c.sub_area) put("Sub-area", "sits in a sub-area of its region");
  put("Note", c.note);
  box.append(dl);
  gsNeedsBox(c, box);
  gsModeBar(c, box);
  box.append(el("h3", { textContent: "Spots", style: "margin-top:10px" }));
  const van = el("div", { className: "gs-spot gs-van" }, el("div", { className: "row" }, el("b", { textContent: "[0] Vanilla" }), el("span", { className: "soft", textContent: "always in the pool" }), c.pos ? el("span", { textContent: two(c.pos) }) : el("span", { className: "soft", textContent: "position not known" })));
  if (c.pos) {
    const acts = el("div", { className: "row" });
    const f = el("button", { textContent: "Focus" }); f.addEventListener("click", () => gsGo(c.hash));
    const w = el("button", { textContent: "Warp Link here", className: "warpbtn" }); w.addEventListener("click", () => gsWarp(c.pos));
    acts.append(f, w);
    if (c.status === "stay") acts.append(el("span", { className: "soft", textContent: `new spots must stay within ${GS_STAY} m` }));
    van.append(acts);
  }
  box.append(van);
  gsSpots(c.hash).forEach((s, i) => box.append(gsSpotCard(c, s, i)));
  if (gsBlocked(c)) box.append(el("div", { className: "warn", textContent: GS_BLOCKED_NOTE }));
  else if (!gsSpots(c.hash).length) box.append(el("div", { className: "soft", textContent: "No candidate spots yet: pick a placement mode and click the map." }));
}

function gsRevertClick() {
  if (GS.busy || !gsDirty()) return;
  if (!GS.armed) {
    GS.armed = true; clearTimeout(GS.armTimer);
    GS.armTimer = setTimeout(() => { GS.armed = false; GS.armTimer = 0; gsFootPaint(); }, GS_ARM_MS);
    gsFootPaint();
    return;
  }
  gsDisarm();
  gsMark();
  GS.work = JSON.parse(GS.base); GS.spotSel = -1; GS.repick = -1; GS.markKey = "";
  gsBadge(); gsSay("Reverted to the saved file. Ctrl+Z brings the changes back."); touch();
  gsAutoCheck(GS.sel);
}

function gsFoot() {
  const dirty = gsDirty(), foot = el("div", { className: "gs-foot" });
  if (GS.said) foot.append(el("div", { className: (GS.said.bad ? "warn" : "soft") + " gs-said", textContent: GS.said.text }));
  const save = el("button", { className: "on", textContent: `Save to gs_positions.json${dirty ? " *" : ""}`, disabled: GS.busy || !GS.work, title: "Save (Ctrl+S)" });
  save.addEventListener("click", gsSave);
  const undo = el("button", { textContent: "Undo", disabled: GS.busy || !GS.undo.length, title: `Undo (Ctrl+Z), ${GS.undo.length} step${GS.undo.length === 1 ? "" : "s"}` });
  undo.addEventListener("click", gsUndo);
  const redo = el("button", { textContent: "Redo", disabled: GS.busy || !GS.redo.length, title: `Redo (Ctrl+Y or Ctrl+Shift+Z), ${GS.redo.length} step${GS.redo.length === 1 ? "" : "s"}` });
  redo.addEventListener("click", gsRedo);
  const rev = el("button", { className: GS.armed ? "gs-arm" : "", textContent: GS.armed ? "Confirm Revert?" : "Revert", disabled: GS.busy || !dirty, title: GS.armed ? "Click again within 4 seconds to drop every unsaved change" : "Drop every unsaved change (asks to confirm)" });
  rev.addEventListener("click", gsRevertClick);
  const reload = el("button", { textContent: "Reload", disabled: GS.busy || dirty, title: "Read the files again" });
  reload.addEventListener("click", () => { GS.work = null; gsLoad(); });
  foot.append(el("div", { className: "row" }, save, undo, redo, rev, reload));
  const keys = el("details", { className: "gs-keys", open: GS.keysOpen }, el("summary", { textContent: "Shortcuts" }),
    el("div", { textContent: "1 Wall, 2 Ground, 3 Crate, 4 Tree, 0 or Esc Off. [ Prev, ] Next unplaced. Ctrl+S Save, Ctrl+Z Undo, Ctrl+Y or Ctrl+Shift+Z Redo. They work while no text field has focus (Ctrl+S works anywhere)." }));
  keys.addEventListener("toggle", () => { GS.keysOpen = keys.open; });
  foot.append(keys);
  return foot;
}

async function gsSave() {
  if (GS.busy || !GS.work) return;
  gsDisarm();
  GS.busy = true; gsSay("Saving...");
  try {
    const r = await post("/api/gs/save", { version: GS.version, note: GS.work.note, entries: GS.work.entries, skipped: GS.work.skipped });
    GS.work = JSON.parse(JSON.stringify(r.positions)); GS.base = JSON.stringify(GS.work); GS.version = r.version; GS.markKey = "";
    const w = r.warnings || [];
    toast(`Saved to ${r.saved_path}${w.length ? `, ${w.length} warning${w.length > 1 ? "s" : ""}` : ""}`);
    GS.said = { text: w.length ? "Saved with warnings:\n" + w.join("\n") : `Saved to ${r.saved_path}.`, bad: w.length > 0 };
    GS.mapName = ""; gsMapLoad();
  } catch (e) {
    GS.said = { text: "Not saved: " + e.message, bad: true };
  }
  GS.busy = false;
  gsBadge(); gsShow();
}

function gsShow() {
  const btn = $("gs-btn"), panel = $("gs-panel");
  if (!btn || !panel) return;
  btn.classList.toggle("on", GS.open);
  panel.className = GS.open ? "open" : "";
  gsBadge();
  if (!GS.open) return;
  const act = document.activeElement, keep = panel.scrollTop, q = !!act && act.id === "gs-q";
  const fk = act && panel.contains(act) && act.dataset ? act.dataset.gsf || "" : "";
  panel.replaceChildren();
  if (GS.why) { panel.append(el("div", { className: GS.why.startsWith("loading") ? "soft" : "warn", textContent: GS.why })); return; }
  if (!GS.st) return;
  gsHeader(panel);
  const list = el("div", { id: "gs-list" });
  panel.append(list); gsList(list);
  if (GS.mapWhy) panel.append(el("div", { className: "warn", textContent: GS.mapWhy }));
  gsInspector(panel);
  panel.append(gsFoot());
  panel.scrollTop = keep;
  if (GS.scrollSel) {
    GS.scrollSel = false;
    const it = list.querySelector(".gs-item.on");
    if (it) list.scrollTop += it.getBoundingClientRect().top - list.getBoundingClientRect().top - (list.clientHeight - it.offsetHeight) / 2;
  }
  if (q) { const i = $("gs-q"); i.focus(); i.setSelectionRange(i.value.length, i.value.length); }
  else if (fk) { const f = Array.from(panel.querySelectorAll("[data-gsf]")).find(x => x.dataset.gsf === fk); if (f) f.focus(); }
}

function gsRing(F, g, at, r, colour, dash) {
  const k = devicePixelRatio, pts = [];
  for (let i = 0; i <= 48; i++) { const a = i / 48 * Math.PI * 2, p = project(F, [at[0] + Math.sin(a) * r, at[1] + 0.1, at[2] + Math.cos(a) * r]); if (!p) return; pts.push(p); }
  g.setLineDash(dash ? [6 * k, 4 * k] : []); g.strokeStyle = colour; g.lineWidth = 2 * k;
  g.beginPath(); pts.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1])); g.stroke(); g.setLineDash([]);
}

function gsDiamond(g, p, s, colour) {
  g.fillStyle = colour; g.strokeStyle = "#000"; g.lineWidth = devicePixelRatio;
  g.beginPath(); g.moveTo(p[0], p[1] - s); g.lineTo(p[0] + s, p[1]); g.lineTo(p[0], p[1] + s); g.lineTo(p[0] - s, p[1]); g.closePath(); g.fill(); g.stroke();
}

function gsText(g, p, t, colour, boxes) {
  const k = devicePixelRatio, x = p[0] + 10 * k, h = 14 * k;
  g.font = `${11 * k}px system-ui, sans-serif`; g.textAlign = "left"; g.textBaseline = "middle";
  const w = g.measureText(t).width + 4 * k;
  let y = p[1];
  if (boxes) {
    for (let n = 0; n < 12 && boxes.some(b => x < b.x + b.w && b.x < x + w && Math.abs(b.y - y) < h); n++) y += 16 * k;
    boxes.push({ x, y, w });
    if (y !== p[1]) { g.strokeStyle = colour; g.lineWidth = k; g.beginPath(); g.moveTo(p[0] + 5 * k, p[1]); g.lineTo(x - 2 * k, y); g.stroke(); }
  }
  g.lineWidth = 3 * k; g.strokeStyle = "#000"; g.fillStyle = colour;
  g.strokeText(t, x, y); g.fillText(t, x, y);
}

function gsGlyph(g, p, t, colour, r) {
  const k = devicePixelRatio, size = Math.max(9 * k, Math.min(r * 1.1, 16 * k));
  g.font = `bold ${size}px system-ui, sans-serif`; g.textAlign = "center"; g.textBaseline = "middle";
  g.lineWidth = 3 * k; g.strokeStyle = "#000"; g.fillStyle = colour;
  g.strokeText(t, p[0], p[1]); g.fillText(t, p[0], p[1]);
}

function gsBoxR(F, b, p) {
  const k = devicePixelRatio;
  return Math.min(Math.max((GS_BOX_R[b.kind] || 0.8) * F.k * F.h / (2 * p[2]), 10 * k), 48 * k);
}

function gsArrow(F, g, at, deg, colour) {
  const k = devicePixelRatio, f = gsRad(deg), s = Math.sin(f), c = Math.cos(f), up = at[1] + 0.2;
  const a = project(F, [at[0], up, at[2]]), b = project(F, [at[0] + s * 1.6, up, at[2] + c * 1.6]);
  const l = project(F, [at[0] + s * 1.15 - c * 0.35, up, at[2] + c * 1.15 + s * 0.35]), r = project(F, [at[0] + s * 1.15 + c * 0.35, up, at[2] + c * 1.15 - s * 0.35]);
  if (!a || !b) return;
  g.strokeStyle = colour; g.lineWidth = 2.5 * k; g.beginPath(); g.moveTo(a[0], a[1]); g.lineTo(b[0], b[1]); g.stroke();
  if (l && r) { g.beginPath(); g.moveTo(l[0], l[1]); g.lineTo(b[0], b[1]); g.lineTo(r[0], r[1]); g.stroke(); }
}

function drawGs(F, g) {
  if (!GS.open || !S.map) return;
  if (GS.mapName !== S.map.name) { gsMapLoad(); return; }
  const md = GS.mapData; if (!md || md.map !== S.map.name) return;
  const k = devicePixelRatio, sel = GS.sel, boxes = [];
  if (GS.glow || GS.mode === "crate" || GS.mode === "tree") {
    for (const b of md.containers) {
      if ((GS.mode === "crate" || GS.mode === "tree") && b.kind !== GS.mode) continue;
      if (!inCut(b.pos[1])) continue;
      const p = project(F, b.pos); if (!p) continue;
      const r = gsBoxR(F, b, p), kc = GS_COLOUR[b.kind] || "#fff";
      g.strokeStyle = gsClaimedFor(b, sel, GS.repick) ? "#8a8f99" : kc; g.lineWidth = 2.5 * k;
      g.beginPath(); g.arc(p[0], p[1], r, 0, 7); g.stroke();
      gsGlyph(g, p, b.kind === "tree" ? "T" : "C", kc, r);
    }
  }
  for (const sk of md.skulltulas) {
    if (!inCut(sk.pos[1]) && sk.hash !== sel) continue;
    const p = project(F, sk.pos); if (!p) continue;
    const on = sk.hash === sel, n = gsSpots(sk.hash).length;
    g.globalAlpha = sel && !on ? 0.55 : 1;
    g.fillStyle = GS_GOLD; g.strokeStyle = "#000"; g.lineWidth = k;
    g.beginPath(); g.arc(p[0], p[1], (on ? 7 : 5.5) * k, 0, 7); g.fill(); g.stroke();
    if (on) { g.strokeStyle = GS_GOLD; g.lineWidth = 2.5 * k; g.beginPath(); g.arc(p[0], p[1], 12 * k, 0, 7); g.stroke(); g.strokeStyle = "#fff8"; g.lineWidth = 1 * k; g.beginPath(); g.arc(p[0], p[1], 16 * k, 0, 7); g.stroke(); }
    if (p[2] < 120 || on) gsText(g, p, `${sk.name || sk.hash} (${n})`, on ? "#fff" : GS_GOLD, boxes);
    g.globalAlpha = 1;
  }
  const sk = gsSkull(sel), c = gsClass(sel);
  if (!sk || !c) return;
  if (c.status === "stay") gsRing(F, g, sk.pos, GS_STAY, GS_GOLD, true);
  const vp = project(F, sk.pos);
  gsSpots(sel).forEach((s, i) => {
    const colour = gsColourOf(s), p = project(F, s.to);
    if (vp && p) { g.setLineDash(s.container ? [7 * k, 5 * k] : []); g.strokeStyle = colour; g.lineWidth = 2 * k; g.beginPath(); g.moveTo(vp[0], vp[1]); g.lineTo(p[0], p[1]); g.stroke(); g.setLineDash([]); }
    for (const o of s.obstacles || []) { const q = project(F, o.at); if (q) gsDiamond(g, q, 7 * k, GS_ROCK); }
    if (!p) return;
    if (s.facing !== undefined && !s.attach_hash) gsArrow(F, g, s.to, s.facing, colour);
    gsDiamond(g, p, (GS.spotSel === i ? 8 : 6) * k, colour);
    if (GS.spotSel === i) { g.strokeStyle = "#fff"; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 12 * k, 0, 7); g.stroke(); }
    gsText(g, p, `#${i + 1} ${gsTypeLabel(s)}`, colour, boxes);
  });
}

function gsPickMarker(x, y) {
  const md = GS.mapData; if (!md || !S.map || md.map !== S.map.name) return null;
  const F = frame(); let best = null, bd = 12 * devicePixelRatio;
  for (const sk of md.skulltulas) { const p = project(F, sk.pos); if (!p) continue; const d = Math.hypot(p[0] - x, p[1] - y); if (d < bd) { bd = d; best = { hash: sk.hash }; } }
  gsSpots(GS.sel).forEach((s, i) => { const p = project(F, s.to); if (!p) return; const d = Math.hypot(p[0] - x, p[1] - y); if (d < bd) { bd = d; best = { spot: i }; } });
  return best;
}

function gsPickBox(x, y, kind) {
  const md = GS.mapData; if (!md) return null;
  const F = frame(); let best = null, bd = Infinity;
  for (const b of md.containers) {
    if (b.kind !== kind) continue;
    const p = project(F, b.pos); if (!p) continue;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d <= Math.max(14 * devicePixelRatio, gsBoxR(F, b, p)) && d < bd) { bd = d; best = b; }
  }
  return best;
}

function gsClick(x, y, shift) {
  if (!GS.open || !S.map) return false;
  const c = gsClass(GS.sel), placing = GS.mode !== "off" && !!c && !gsBlocked(c) && gsHere(c);
  if (placing && !shift && !GS.busy) {
    if (GS.mode === "crate" || GS.mode === "tree") {
      const b = gsPickBox(x, y, GS.mode);
      if (b && !gsClaimedFor(b, c.hash, GS.repick)) { gsPlace({ at: b.pos, normal: [0, 1, 0] }, b); return true; }
      if (b) { gsSay(`That ${b.kind} is already used by ${gsUsers(b, c.hash).join(", ")}.`, true); return true; }
    }
    const h = pickHit(x, y);
    if (!h) { gsSay("No ground under that click (the Collision layer must be on).", true); return true; }
    gsPlace(h);
    return true;
  }
  const m = gsPickMarker(x, y);
  if (!m) return false;
  if (m.hash) { gsPick(m.hash); GS.scrollSel = true; gsAutoCheck(m.hash); }
  else GS.spotSel = m.spot;
  gsShow(); touch();
  return true;
}

document.addEventListener("keydown", e => {
  if (!GS.open || (document.body.dataset.tab || "map") !== "map") return;
  const k = (e.key || "").toLowerCase(), mod = e.ctrlKey || e.metaKey;
  if (mod && !e.altKey && k === "s") {
    e.preventDefault();
    const a = document.activeElement;
    if (a && gsTyping(a)) a.blur();
    if (gsDirty()) gsSave(); else gsSay("Nothing to save: there are no unsaved changes.");
    return;
  }
  if (gsTyping(e.target)) return;
  if (mod && !e.altKey && (k === "z" || k === "y")) {
    e.preventDefault();
    if (k === "y" || e.shiftKey) gsRedo(); else gsUndo();
    return;
  }
  if (mod || e.altKey) return;
  if (e.key === "Escape") { if (GS.mode !== "off" || GS.repick >= 0) gsSetMode("off"); return; }
  if (e.repeat) return;
  if (Object.prototype.hasOwnProperty.call(GS_MODE_KEYS, e.key)) { e.preventDefault(); gsSetMode(GS_MODE_KEYS[e.key]); }
  else if (e.key === "[") { e.preventDefault(); gsNav(-1); }
  else if (e.key === "]") { e.preventDefault(); gsNav(1); }
});
window.addEventListener("beforeunload", e => { if (gsDirty()) { e.preventDefault(); e.returnValue = ""; } });
$("gs-btn").addEventListener("click", gsToggle);
