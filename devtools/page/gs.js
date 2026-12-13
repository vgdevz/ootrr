"use strict";
const GS_GOLD = "#ffd23f", GS_COLOUR = { wall: "#22d3ee", ground: "#a3e635", crate: "#fb923c", tree: "#10b981" }, GS_ROCK = "#c2410c";
const GS_NEAR = 4.0, GS_LOCK = 1.4, GS_UNDO_MAX = 50, GS_WAIT = 250, GS_ARM_MS = 4000, GS_MARK_MS = 1500, GS_RULE_CUT = 42;
const GS_BOX_R = { crate: 0.7, tree: 1.2 };
const GS_ROCKS = [["boulder", "Boulder", true], ["hammer_rock", "Hammer Rock", true], ["rock", "Lift Rock", false], ["silver", "Silver Rock", false]];
const GS_ACTOR = { boulder: "Obj_BrokenRock_A_01", hammer_rock: "Obj_BrokenRock_A_02", rock: "Obj_LiftRock_A_01", silver: "Obj_LiftRock_B_01", crate: "Obj_BrokenBox_A_01", tree: "Obj_Tree_A_01" };
const GS_LOCK_KINDS = ["boulder", "hammer_rock"];
const GS_SKULL = "Enemy_Skulltula_Gold";
const GS_MODES = [["off", "Off", "0/Esc"], ["wall", "Wall", "1"], ["ground", "Ground", "2"], ["crate", "Crate", "3"], ["tree", "Tree", "4"]];
const GS_MODE_KEYS = { "0": "off", "1": "wall", "2": "ground", "3": "crate", "4": "tree" };
const GS = { open: false, st: null, why: "", busy: false, mapName: "", mapData: null, mapWhy: "", mapBusy: false,
  mode: "off", autoAttach: true, glow: false, placeArea: "",
  work: null, base: "", version: "", checks: {}, autoRegions: new Set(), manualRegions: new Set(), allRegions: [], sel: "", vsel: "", repick: false, said: null, seq: 0,
  statePromise: null, undo: [], redo: [], markKey: "", markAt: 0, timers: {}, armed: false, armTimer: 0, keysOpen: false, helpOpen: false, scrollSel: false, mapChecking: false, spawning: false };

const gsR3 = v => Math.round(v * 1000) / 1000;
const gsF1 = v => Math.round((v || 0) * 10) / 10;
const gsWrap = d => gsR3(((d % 360) + 360) % 360);
const gsDeg = r => gsWrap(r * 180 / Math.PI);
const gsRad = d => (d || 0) * Math.PI / 180;
const gsDist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const gsPool = () => GS.work ? GS.work.pool : [];
const gsSpot = id => gsPool().find(s => s.id === id) || null;
const gsOut = () => new Set((GS.work ? GS.work.excluded_vanilla : []).map(x => x.hash));
const gsClass = h => GS.st ? GS.st.classes.find(c => c.hash === h) || null : null;
const gsDirty = () => !!GS.work && JSON.stringify(GS.work) !== GS.base;
const gsKind = s => s.container || (s.surface === "wall" ? "wall" : "ground");
const gsColourOf = s => GS_COLOUR[gsKind(s)];
const gsMapReady = () => !!GS.st && !!GS.st.game && !!S.map && !!GS.mapData && GS.mapData.map === S.map.name;
const gsOnMap = s => gsMapReady() && GS.mapData.files.includes(s.file);
const gsMapOfFile = f => (f || "").split("/").pop().replace(/_(Static|Dynamic)\.bcett\.byml\.zs$/, "");
const gsSlug = t => (t || "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
const gsPlural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const gsTyping = t => !!t && (!!t.isContentEditable || /^(TEXTAREA|SELECT)$/.test(t.tagName || "") || (t.tagName === "INPUT" && !/^(checkbox|radio|range|button|submit|reset)$/.test(t.type || "")));
function gsTypeLabel(s) {
  if (s.container) return `${s.container === "crate" ? "Crate" : "Tree"} (${s.attach_hash ? "attach" : "new"})`;
  return s.surface === "wall" ? "Wall" : "Ground";
}

function gsSay(text, bad) { GS.said = text ? { text, bad: !!bad } : null; gsShow(); }

function gsArea(name) { return GS.st ? GS.st.areas.find(a => a.area === name) || null : null; }

function gsTally(name) {
  const a = gsArea(name); if (!a) return null;
  const out = gsOut();
  const excluded = GS.st.classes.filter(c => c.area === name && out.has(c.hash)).length;
  const custom = gsPool().filter(s => s.area === name).length;
  return { area: name, quota: a.quota, vanilla: a.vanilla_count, excluded, custom, pool: a.vanilla_count - excluded + custom };
}

function gsTallyPill(t) {
  if (!t) return gsPill("no area", "dim");
  if (t.pool < t.quota) return gsPill(`below quota by ${t.quota - t.pool}`, "bad", "Save is refused until this area holds at least as many spots as it has vanilla Skulltulas");
  if (t.pool === t.quota) return t.custom > 0 ? gsPill("at quota", "warn", "Custom spots replace excluded vanilla ones, with none to spare: every pick is forced") : gsPill("vanilla only", "warn", "No spare spots: every pick is forced");
  return gsPill(`+${t.pool - t.quota} spare`, "ok", `${t.pool} spots, ${t.quota} picked per seed`);
}

function gsMapArea() {
  if (GS.placeArea) return GS.placeArea;
  return gsMapReady() ? GS.mapData.area || "" : "";
}

function gsSnapText() { return JSON.stringify({ pool: GS.work.pool, excluded_vanilla: GS.work.excluded_vanilla }); }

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
  GS.work.pool = d.pool; GS.work.excluded_vanilla = d.excluded_vanilla;
  GS.markKey = ""; GS.repick = false;
  for (const k of Object.keys(GS.timers)) clearTimeout(GS.timers[k]);
  GS.timers = {};
  if (GS.sel && !gsSpot(GS.sel)) GS.sel = "";
  gsBadge(); touch();
  gsSay(`${what === "undo" ? "Undone" : "Redone"}: ${GS.undo.length} undo and ${gsPlural(GS.redo.length, "redo step")} left.`);
  gsAutoCheck();
}

function gsUndo() { gsRestore(GS.undo, GS.redo, "undo"); }
function gsRedo() { gsRestore(GS.redo, GS.undo, "redo"); }

function gsLoad() {
  if (!GS.statePromise) {
    const p = gsLoadRun().finally(() => { if (GS.statePromise === p) GS.statePromise = null; });
    GS.statePromise = p;
  }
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
      GS.work = JSON.parse(JSON.stringify(st.positions));
      GS.base = st.migrated ? "" : JSON.stringify(GS.work);
      GS.version = st.version; GS.checks = {}; GS.autoRegions.clear(); GS.manualRegions.clear();
      GS.undo = []; GS.redo = []; GS.markKey = "";
      if (GS.sel && !gsSpot(GS.sel)) GS.sel = "";
    }
  } catch (e) {
    if (seq !== GS.seq) return;
    GS.why = `The Gold Skulltula data can't be read: ${e.message}`;
  }
  if (typeof lwPoolLoad === "function") lwPoolLoad();
  gsBadge(); gsShow(); GS.mapName = ""; gsMapLoad(); touch();
}

async function gsMapLoad() {
  if (!GS.open || !S.map || !GS.st || !GS.st.game || GS.mapBusy || GS.mapName === S.map.name) return;
  const name = S.map.name, seq = GS.seq;
  GS.mapName = name; GS.mapBusy = true; GS.mapWhy = "";
  if (!GS.mapData || GS.mapData.map !== name) GS.placeArea = "";
  try {
    const j = await get("/api/gs/map?name=" + encodeURIComponent(name));
    if (seq !== GS.seq) return;
    if (S.map && S.map.name === name) {
      GS.mapData = j;
      if (j && Array.isArray(j.all_regions) && j.all_regions.length) GS.allRegions = j.all_regions;
    }
  } catch (e) {
    if (seq !== GS.seq) return;
    GS.mapData = null; GS.mapWhy = `Skulltulas of ${name} can't be read: ${e.message}`;
  }
  if (seq === GS.seq) GS.mapBusy = false;
  gsShow(); touch();
  gsAutoCheck();
}

function gsBadge() {
  const b = $("gs-badge"); if (!b) return;
  b.textContent = GS.st ? `+${gsPool().length}${gsDirty() ? "*" : ""}` : "";
}

function gsDisarm() { GS.armed = false; clearTimeout(GS.armTimer); GS.armTimer = 0; }

function gsClose() {
  if (!GS.open) return;
  GS.open = false; GS.mode = "off"; GS.repick = false; gsDisarm();
  gsBadge(); gsShow();
  if (typeof touch === "function") touch();
}

function gsToggle() {
  const next = !GS.open;
  if (next) {
    if (typeof EM !== "undefined" && EM.open && $("em-btn")) $("em-btn").click();
    if (typeof svClose === "function") svClose();
    GS.open = true;
    if (!GS.st) gsLoad(); else { GS.mapName = ""; gsMapLoad(); }
    gsShow();
    if (typeof touch === "function") touch();
  } else {
    gsClose();
  }
}

function gsReload() {
  gsDisarm();
  for (const k of Object.keys(GS.timers)) clearTimeout(GS.timers[k]);
  GS.timers = {};
  GS.seq++;
  GS.statePromise = null;
  GS.st = null;
  GS.why = "";
  GS.busy = false;
  GS.mapName = "";
  GS.mapData = null;
  GS.mapWhy = "";
  GS.mapBusy = false;
  GS.mode = "off";
  GS.placeArea = "";
  GS.work = null;
  GS.base = "";
  GS.version = "";
  GS.checks = {};
  GS.autoRegions.clear();
  GS.manualRegions.clear();
  GS.allRegions = [];
  GS.sel = "";
  GS.vsel = "";
  GS.repick = false;
  GS.said = null;
  GS.undo = [];
  GS.redo = [];
  GS.markKey = "";
  GS.markAt = 0;
  GS.mapChecking = false;
  if (GS.open) return gsLoad();
  gsBadge(); gsShow();
  if (typeof touch === "function") touch();
  return Promise.resolve();
}

function gsPill(text, cls, title) { return el("span", { className: "gs-pill " + (cls || ""), textContent: text, title: title || "" }); }

function gsHelpBox() {
  const sec = (title, listTag, ...items) => [
    el("h4", { textContent: title }),
    el(listTag, {}, ...items.map(parts => el("li", {}, ...parts)))
  ];
  const b = (text, style) => el("b", style ? { textContent: text, style } : { textContent: text });
  const c = text => el("code", { textContent: text });
  const k = text => el("kbd", { textContent: text });
  const s = (text, color) => el("span", { textContent: text, style: `color:${color}` });
  return el("div", { className: "gs-help", id: "gs-help" },
    ...sec("Sources", "ul",
      [b("Reads from: "), c("RomFS"), ", ", c("gs_classes.json"), ", ", c("gs_positions.json"), ", ", c("logic/World/*.json")],
      [b("Writes to: "), c("gs_positions.json")]
    ),
    ...sec("How the pool works", "ul",
      ["Every area (KF, Lost Woods, Dodongos Cavern, ...) keeps its vanilla count: a seed picks that many Gold Skulltulas from the area's ", b("pool"), "."],
      ["The pool holds every vanilla Skulltula (unless excluded) plus the ", b("custom spots"), " you drop here. More spots in an area means more variety."],
      ["An area may never hold fewer spots than it picks, so a vanilla Skulltula can be excluded only once the area has a custom spot to spare."]
    ),
    ...sec("This panel is the open map", "ul",
      ["It lists the custom spots and vanilla Skulltulas of the map you are looking at. Use the map's own ", b("Map ▾"), " to go to another map, and its ", b("Warp"), " / ", b("Teleport"), " buttons to move Link."]
    ),
    ...sec("Drop spots fast", "ol",
      ["Pick a mode at the top (", k("1"), " Wall, ", k("2"), " Ground, ", k("3"), " Crate, ", k("4"), " Tree) and click the 3D map. Each click adds a new spot to the map's area at once."],
      ["Move it, turn it, add rocks on its card, then ", b("Save"), " (", k("Ctrl+S"), "). This writes positions only, to ", c("gs_positions.json"), "."]
    ),
    ...sec("Logic lives in the Rules window", "ul",
      ["Click a spot's ", b("rule badge"), " (or the ", b("Rules"), " button in the ribbon) to open the floating ", b("Logic Rules"), " window. It follows whatever you select: a custom spot, a vanilla Skulltula, a pot, a chest..."],
      ["There you pick the spot's OoTR region and build its rule from presets (Boomerang / Hookshot, Night, Explosives...) and ", b("Save Rule"), " (", k("Ctrl+Enter"), ") straight into ", c("data/logic/World"), "."]
    ),
    ...sec("Remove and test", "ul",
      ["Click the red ", b("×"), " on a card, or select a spot (click its marker) and press ", k("Delete"), ". ", k("Ctrl+Z"), " brings it back."],
      [b("Spawn in game"), " puts a Gold Skulltula at the spot in a running Longshot 4 game (open in the same map)."],
      [b("Crate"), "/", b("Tree"), " modes attach to a free crate (", b("C", `color:${GS_COLOUR.crate}`), ") or tree (", b("T", `color:${GS_COLOUR.tree}`), ") within 4 m, or add a new one in the open. Grey rings are already used."]
    ),
    ...sec("Map markers", "ul",
      [b("Gold circle", `color:${GS_GOLD}`), " = vanilla Skulltula (dimmed with × when excluded) · diamonds = custom spots (", s("Wall", GS_COLOUR.wall), ", ", s("Ground", GS_COLOUR.ground), ", ", s("Crate", GS_COLOUR.crate), ", ", s("Tree", GS_COLOUR.tree), ") · ", b("orange diamond", `color:${GS_ROCK}`), " = obstacle · white halo = selected."]
    ),
    ...sec("Shortcuts", "ul",
      [k("1"), "–", k("4"), " modes · ", k("0"), "/", k("Esc"), " off · ", k("Delete"), " remove the selected spot · ", k("["), "/", k("]"), " previous/next spot on this map · ", k("Ctrl+S"), " save · ", k("Ctrl+Z"), "/", k("Ctrl+Y"), " undo/redo · ", k("?"), " help."]
    )
  );
}

function gsGlobalLine() {
  const n = gsPool().length, out = gsOut().size, v = GS.st.classes.length, total = v - out + n;
  const t = `${v} vanilla${out ? ` (−${out} excluded)` : ""} · +${n} custom pool spot${n === 1 ? "" : "s"} (Total pool: ${total}) across ${GS.st.areas.length} areas`;
  const below = GS.st.areas.map(a => gsTally(a.area)).filter(x => x && x.pool < x.quota);
  const row = el("div", { className: "row gs-global" }, el("b", { textContent: t }));
  if (below.length) row.append(gsPill(`${below.length} below quota`, "bad", below.map(x => `${x.area}: ${x.pool}/${x.quota}`).join("\n")));
  return row;
}

function gsAreaBar() {
  if (!gsMapReady()) return null;
  const name = gsMapArea();
  if (!name) return el("div", { className: "gs-areabar soft", textContent: `${S.map.name} holds no vanilla Gold Skulltula, so it belongs to no area. Pick an area in the placement bar to drop spots here.` });
  const t = gsTally(name), a = gsArea(name);
  if (!t) return null;
  const nice = a && a.regions.length && a.regions[0] !== name ? `${a.regions[0]} (${name})` : name;
  const text = `${nice}: ${t.vanilla - t.excluded} vanilla + ${t.custom} custom = ${t.pool} in pool (picks ${t.quota} per seed)`;
  return el("div", { className: "gs-areabar" + (t.pool < t.quota ? " bad" : "") }, el("span", { textContent: text }), gsTallyPill(t));
}

function gsSetMode(k) {
  if (k !== "off") {
    if (!GS.st || !GS.st.game) { gsSay("Open a game to place spots on its maps.", true); return; }
    if (!gsMapReady()) { gsSay("Open a map first: spots are placed on the map you are looking at.", true); return; }
    if (!gsMapArea()) { gsSay("This map belongs to no area: pick an area in the placement bar first.", true); return; }
  }
  GS.mode = k; GS.repick = false;
  gsShow(); touch();
}

function gsAutoNight(name) {
  const cls = GS.st ? GS.st.classes.filter(c => c.area === name) : [];
  const night = cls.filter(c => c.nocturnal || (c.needs || []).includes("night")).length;
  return cls.length > 0 && night * 2 > cls.length;
}

function gsPlaceBar(box) {
  const ready = gsMapReady(), name = gsMapArea();
  const bar = el("div", { className: "row gs-modes" });
  for (const [k, label, key] of GS_MODES) {
    const b = el("button", { className: "dt-chip" + (GS.mode === k ? " on" : "") + (k === "off" ? "" : " k-" + k), textContent: `${label} (${key})`, disabled: k !== "off" && (!ready || !name), title: k === "off" ? "Browse: clicks select markers (0 or Esc)" : !ready ? "Open a map of the open game first" : !name ? "Pick an area for this map first" : `Click the map to drop a ${label} spot (${key})` });
    b.addEventListener("click", () => gsSetMode(k));
    bar.append(b);
  }
  const wrap = el("div", { className: "gs-place" }, bar);
  if (ready) {
    const sel = el("select", { title: "The area new spots join (from the map's vanilla Skulltulas)" });
    const own = GS.mapData.area || "";
    sel.append(el("option", { value: "", textContent: own ? `Area: ${own} (this map)` : "Area: pick one" }));
    for (const a of GS.st.areas) if (a.area !== own) sel.append(el("option", { value: a.area, textContent: `Area: ${a.area}` }));
    sel.value = GS.placeArea;
    sel.addEventListener("change", () => { GS.placeArea = sel.value; gsShow(); touch(); });
    wrap.append(el("div", { className: "row" }, sel));
  }
  const opt = (text, on, set, title) => { const cb = el("input", { type: "checkbox", checked: on }); cb.addEventListener("change", () => { set(cb.checked); gsShow(); touch(); }); return el("label", { title: title || "" }, cb, el("span", { textContent: text })); };
  wrap.append(el("div", { className: "gs-opts row" },
    opt(`Auto-attach nearby (<= ${GS_NEAR} m)`, GS.autoAttach, v => { GS.autoAttach = v; }, "In Crate or Tree mode a click near a free crate or tree attaches to it; a click in the open adds a new one"),
    opt("Highlight containers", GS.glow, v => { GS.glow = v; }, "Ring every crate (C) and tree (T) on the map; grey rings are already used")));
  if (GS.mode !== "off") wrap.append(el("div", { className: "gs-hint", textContent: GS.repick ? `Click a ${GS.mode} for the selected spot. Esc stops.` : `Click the map to drop a ${GS.mode} spot in ${name}. Shift+click selects a marker. Esc stops.` }));
  box.append(wrap);
}

function gsHeader(box) {
  const hbtn = el("button", {
    type: "button",
    id: "gs-help-btn",
    className: "gs-help-btn" + (GS.helpOpen ? " on" : ""),
    textContent: GS.helpOpen ? "? Hide" : "?",
    title: "Reads from: RomFS, gs_classes.json, gs_positions.json, logic/World/*.json; Writes to: gs_positions.json"
  });
  hbtn.addEventListener("click", () => { GS.helpOpen = !GS.helpOpen; gsShow(); });
  box.append(el("div", { className: "gs-head" }, el("h3", { textContent: "Gold Skulltula Pool" }), hbtn));
  if (GS.helpOpen) box.append(gsHelpBox());
  box.append(gsGlobalLine());
  const p = GS.st.paths;
  box.append(el("div", { className: "soft gs-path", textContent: `Saves to ${p.positions_path}`, title: `Classes from ${p.classes_path}` }));
  for (const w of GS.st.notes || []) box.append(el("div", { className: "warn", textContent: w }));
  if (GS.mapWhy) box.append(el("div", { className: "warn", textContent: GS.mapWhy }));
  const ab = gsAreaBar(); if (ab) box.append(ab);
  gsPlaceBar(box);
}

function gsBody(box) {
  if (!box || !GS.st) return;
  box.replaceChildren();
  if (!GS.st.game) { box.append(el("div", { className: "soft", textContent: "Open a game to see and place the Skulltulas of its maps." })); return; }
  if (!S.map) { box.append(el("div", { className: "soft", textContent: "Open a map with Map ▾ to see and place its Skulltulas." })); return; }
  if (!gsMapReady()) { box.append(el("div", { className: "soft", textContent: GS.mapBusy ? "Reading this map's Skulltulas..." : "This map's Skulltulas are not loaded." })); return; }
  const mine = gsPool().filter(gsOnMap);
  const chk = el("button", { className: "gs-checkmap", textContent: GS.mapChecking ? "Checking..." : "Check Map", disabled: GS.mapChecking || !mine.length, title: "Run the spot rules on every custom spot of the open map" });
  chk.addEventListener("click", gsCheckMap);
  box.append(el("h4", { className: "gs-sub" }, el("span", { textContent: `Custom spots on ${S.map.name} (${mine.length})` }), chk));
  if (!mine.length) box.append(el("div", { className: "soft", textContent: gsMapArea() ? "None yet: pick Wall, Ground, Crate or Tree above and click the map." : "None yet." }));
  for (const s of mine) box.append(gsSpotCard(s));
  const van = GS.mapData.skulltulas;
  box.append(el("h4", { className: "gs-sub", textContent: `Vanilla on ${S.map.name} (${van.length})` }));
  if (!van.length) box.append(el("div", { className: "soft", textContent: "No vanilla Gold Skulltula on this map." }));
  for (const k of van) box.append(gsVanillaCard(gsClass(k.hash) || Object.assign({ area: k.area, region: k.region }, k)));
}

function gsFocus(p) {
  if (!p) return;
  S.t = p.slice(); if (S.mode !== "orbit") { S.mode = "orbit"; modeShow(); } S.d = Math.min(S.d, 14); changed();
}

function gsRoomRegions(s) {
  const chk = gsCheckOf(s);
  if (chk && chk.res && Array.isArray(chk.res.room_regions)) return chk.res.room_regions.slice();
  const rr = gsOnMap(s) && GS.mapData && GS.mapData.room_regions;
  if (!rr) return [];
  if (s.room !== undefined && s.room !== null) return Array.isArray(rr[String(s.room)]) ? rr[String(s.room)].slice() : [];
  const keys = Object.keys(rr);
  if (keys.length === 1 && keys[0] === "null" && Array.isArray(rr["null"])) return rr["null"].slice();
  return [];
}

function gsLogicFor(s) {
  return { kind: "gs_pool", id: s.id, label: s.label || s.id, region: s.region || "", room_regions: gsRoomRegions(s) };
}

function gsGoSpot(s) {
  GS.sel = s.id; GS.vsel = ""; GS.scrollSel = true;
  if (typeof lwSelect === "function") lwSelect(gsLogicFor(s));
  if (gsOnMap(s)) { gsFocus(s.to); gsShow(); touch(); gsCheck(s.id); }
  else { gsSay(`${s.label} is on ${gsMapOfFile(s.file)}: open it with Map ▾.`); }
}

function gsGoVanilla(c) {
  GS.vsel = c.hash; GS.sel = ""; GS.scrollSel = true;
  if (typeof lwSelect === "function" && c.name) lwSelect({ kind: "location", id: c.name, label: c.name });
  if (c.pos && S.map && (!c.map_name || S.map.name === c.map_name)) { gsFocus(c.pos); gsShow(); touch(); }
  else gsSay(c.map_name ? `${c.name} is on ${c.map_name}: open it with Map ▾.` : `${c.name} was not found on any map of the open game.`, !c.map_name);
}

function gsGameWhy() { return typeof warpWhy === "function" ? warpWhy() : "the live game panel is not loaded"; }

async function gsSpawn(kind, at) {
  if (!at || GS.spawning) return;
  const why = gsGameWhy();
  if (why) { gsSay("Can't spawn: " + why, true); return; }
  GS.spawning = true; W.running = true; warpShow();
  gsSay(`Spawning ${kind} at ${two(at)}...`);
  let text = "", bad = false;
  try {
    const j = await post("/api/game/spawn", { kind, at: at.slice() });
    gsSay(`Spawn started (${kind}). Waiting for the game...`);
    await warpWatch(j.id);
    text = W.text; bad = !/^Spawned/.test(text);
  } catch (e) { text = "Not spawned: " + e.message; bad = true; W.text = text; }
  GS.spawning = false; W.running = false; warpShow();
  gsSay(text, bad);
}

function gsGameButton(text, cls, act, title) {
  const why = gsGameWhy();
  const b = el("button", { className: cls, textContent: text, disabled: !!why || GS.spawning, title: why ? `No game to use: ${why}` : title });
  b.addEventListener("click", act);
  return b;
}

function gsNewId(area) {
  const base = gsSlug(area) || "gs", used = new Set(gsPool().map(s => s.id));
  let n = gsPool().filter(s => s.area === area).length + 1;
  while (used.has(`${base}-${n}`)) n++;
  return `${base}-${n}`;
}

function gsNearRegion(area, at) {
  let best = "", bd = Infinity;
  if (GS.mapData && Array.isArray(GS.mapData.region_points) && GS.mapData.region_points.length) {
    for (const p of GS.mapData.region_points) {
      if (!p || !p.region || !Array.isArray(p.pos)) continue;
      const d = gsDist(p.pos, at);
      if (d < bd) { bd = d; best = p.region; }
    }
    if (best) return best;
  }
  if (GS.mapData) for (const k of GS.mapData.skulltulas || []) if (k.area === area && k.region) { const d = gsDist(k.pos, at); if (d < bd) { bd = d; best = k.region; } }
  if (best) return best;
  const a = gsArea(area);
  return a && a.regions.length ? a.regions[0] : "";
}

function gsCamFacing(at) {
  const e = eye();
  return gsDeg(Math.atan2(e[0] - at[0], e[2] - at[2]));
}

function gsClaimed(box, own) {
  if (box.groups.length) return true;
  return gsPool().some(s => s.attach_hash === box.hash && s.id !== own);
}

function gsUsers(box, own) {
  return box.groups.map(g => g.logic + (g.gs.length ? ` (vanilla GS ${g.gs.join(", ")})` : "")).concat(gsPool().filter(s => s.attach_hash === box.hash && s.id !== own).map(s => s.label || s.id));
}

function gsNearBox(at, kind, own) {
  if (!GS.mapData) return null;
  let best = null, bd = GS_NEAR;
  for (const b of GS.mapData.containers) {
    if (b.kind !== kind || gsClaimed(b, own)) continue;
    const d = gsDist(b.pos, at);
    if (d <= bd) { bd = d; best = b; }
  }
  return best;
}

function gsSnapBox(s) {
  if (!gsMapReady() || !s.container) return null;
  let best = null, bd = Infinity;
  for (const b of GS.mapData.containers) {
    if (b.kind !== s.container || gsClaimed(b, s.id)) continue;
    const d = gsDist(b.pos, s.to);
    if (d < bd) { bd = d; best = b; }
  }
  return best ? { b: best, d: bd } : null;
}

function gsSnapTo(s, b) {
  gsMark();
  const old = s.to.slice();
  s.attach_hash = b.hash; s.to = b.pos.slice(); if (b.file) s.file = b.file; delete s.facing; delete s.surface;
  for (const o of s.obstacles || []) if (GS_LOCK_KINDS.includes(o.kind) && gsDist(o.at, old) <= GS_LOCK) o.at = s.to.slice();
  gsSay(`${s.label} snapped to ${b.kind} ${b.hash}.`);
  gsEdited(s); gsShow();
}

function gsPlace(h, box) {
  if (!gsMapReady()) return;
  const area = gsMapArea(); if (!area) { gsSay("Pick an area for this map first.", true); return; }
  const at = h.at.map(gsR3), mode = GS.mode, cur = GS.repick ? gsSpot(GS.sel) : null;
  let place;
  if (mode === "wall") place = { to: at, surface: "wall", facing: gsDeg(Math.atan2(h.normal[0], h.normal[2])) };
  else if (mode === "ground") place = { to: at, surface: "ground", facing: gsCamFacing(at) };
  else {
    const b = box || (GS.autoAttach ? gsNearBox(at, mode, cur ? cur.id : "") : null);
    place = b ? Object.assign({ to: b.pos.slice(), container: mode, attach_hash: b.hash }, b.file ? { file: b.file } : {}) : { to: at, container: mode, facing: gsCamFacing(at) };
  }
  gsMark();
  if (cur) {
    for (const k of ["to", "surface", "facing", "container", "attach_hash"]) delete cur[k];
    Object.assign(cur, place);
    if (!GS.mapData.files.includes(cur.file)) { cur.file = GS.mapData.default_file; cur.area = area; delete cur.room; }
    for (const o of cur.obstacles || []) if (GS_LOCK_KINDS.includes(o.kind)) o.at = cur.to.slice();
    if (!GS.manualRegions.has(cur.id)) GS.autoRegions.add(cur.id);
    GS.repick = false;
    gsSay(`Moved ${cur.label} to ${two(cur.to)}.`);
    gsEdited(cur); gsShow();
    return;
  }
  const id = gsNewId(area);
  const n = gsPool().filter(s => s.area === area).length + 1;
  const s = { id, area, label: `${area} ${gsTypeLabel(place).replace(/ \(.*\)$/, "")} ${n}`, file: GS.mapData.default_file, region: gsNearRegion(area, place.to) };
  Object.assign(s, place);
  if (!s.region) delete s.region;
  if (gsAutoNight(area)) s.nocturnal = true;
  GS.work.pool.push(s);
  GS.autoRegions.add(s.id);
  GS.sel = s.id; GS.vsel = ""; GS.scrollSel = true;
  if (typeof lwSelect === "function") lwSelect(gsLogicFor(s));
  gsSay(`Added ${s.label} (${gsTypeLabel(s)}) at ${two(s.to)}. Delete removes it; its rule badge opens Logic.`);
  gsEdited(s); gsShow();
}

function gsDelete(id) {
  const s = gsSpot(id); if (!s) return;
  gsMark();
  GS.work.pool = GS.work.pool.filter(x => x.id !== id);
  GS.autoRegions.delete(id);
  GS.manualRegions.delete(id);
  delete GS.checks[id]; clearTimeout(GS.timers[id]); delete GS.timers[id];
  if (GS.sel === id) { GS.sel = ""; GS.repick = false; }
  const t = gsTally(s.area);
  const tail = t && t.pool < t.quota ? ` ${s.area} is now below its quota (${t.pool}/${t.quota}): include a vanilla Skulltula again or add a spot before saving.` : "";
  gsSay(`Removed ${s.label}. Ctrl+Z brings it back.${tail}`, !!tail);
  gsBadge(); touch();
}

function gsDuplicate(s) {
  gsMark();
  const c = JSON.parse(JSON.stringify(s));
  c.id = gsNewId(s.area); c.label = `${s.label} copy`; delete c.attach_hash;
  if (c.container) c.facing = c.facing || 0;
  GS.work.pool.splice(GS.work.pool.indexOf(s) + 1, 0, c);
  GS.sel = c.id;
  gsSay(`Duplicated as ${c.label}: move it, it sits on the same spot. Its logic rule starts as True.`);
  gsEdited(c); gsShow();
}

function gsToggleOut(c) {
  const out = gsOut();
  if (out.has(c.hash)) {
    gsMark();
    GS.work.excluded_vanilla = GS.work.excluded_vanilla.filter(x => x.hash !== c.hash);
    gsSay(`${c.name} is back in the pool.`);
  } else {
    const why = gsOutWhy(c);
    if (why) { gsSay(why, true); return; }
    gsMark();
    GS.work.excluded_vanilla.push({ hash: c.hash, name: c.name });
    gsSay(`${c.name} is excluded from the pool.`);
  }
  gsBadge(); gsShow(); touch();
}

function gsOutWhy(c) {
  const t = gsTally(c.area);
  if (!t) return "";
  if (t.pool - 1 < t.quota) return `Can't exclude ${c.name}: ${c.area} picks ${t.quota} per seed and would keep only ${t.pool - 1} spots. Add a custom spot in ${c.area} first.`;
  return "";
}

const gsSig = s => { const c = Object.assign({}, s); delete c.room; delete c.label; return JSON.stringify(c); };

function gsBaseRoom(id, sig, room) {
  if (!GS.base) return;
  let base;
  try { base = JSON.parse(GS.base); } catch { return; }
  const b = (base.pool || []).find(x => x.id === id);
  if (!b || gsSig(b) !== sig) return;
  if (room === null) delete b.room; else b.room = room;
  GS.base = JSON.stringify(base);
}

async function gsCheck(id) {
  const s = gsSpot(id); if (!s || !gsOnMap(s)) return null;
  const sig = gsSig(s);
  const hadRes = !!(GS.checks[id] && GS.checks[id].res);
  clearTimeout(GS.timers[id]); delete GS.timers[id];
  GS.checks[id] = { sig, busy: true };
  gsPaintSpot(id);
  const ask = Object.assign({}, s);
  delete ask.room;
  if (!(ask.region || "").trim()) delete ask.region;
  let res;
  try { res = await post("/api/gs/check-spot", { map: S.map.name, spot: ask }); }
  catch (e) { res = { ok: false, errors: [e.message], warnings: [] }; }
  if (!GS.checks[id] || GS.checks[id].sig !== sig) return res;
  if (res && Array.isArray(res.all_regions) && res.all_regions.length) GS.allRegions = res.all_regions;
  GS.checks[id] = { sig, res };
  const now = gsSpot(id);
  if (now && gsSig(now) === sig) {
    let changedRoom = false, changedRegion = false;
    if (res.room !== undefined) {
      if (res.room === null) { if (now.room !== undefined) { delete now.room; gsBaseRoom(id, sig, null); changedRoom = true; } }
      else if (now.room !== res.room) { now.room = res.room; gsBaseRoom(id, sig, res.room); changedRoom = true; }
    }
    const inf = typeof res.inferred_region === "string" ? res.inferred_region.trim() : "";
    if (inf && (!(now.region || "").trim() || GS.autoRegions.has(now.id))) {
      if (now.region !== inf) { now.region = inf; changedRegion = true; }
      GS.autoRegions.delete(now.id);
      GS.checks[id] = { sig: gsSig(now), res };
    }
    if (changedRegion) {
      if (GS.sel === now.id && typeof lwSelect === "function") lwSelect(gsLogicFor(now));
      gsBadge(); gsShow();
      if (typeof touch === "function") touch();
      return res;
    }
    if (changedRoom || (GS.sel === now.id && !hadRes)) {
      if (GS.sel === now.id && typeof lwSelect === "function") lwSelect(gsLogicFor(now));
      gsBadge();
      if (GS.sel === now.id) { gsShow(); return res; }
      gsFootPaint();
    }
  }
  gsPaintSpot(id);
  return res;
}

function gsAutoCheck() {
  if (!gsMapReady()) return;
  for (const s of gsPool()) {
    if (!gsOnMap(s)) continue;
    const k = GS.checks[s.id];
    if ((!k || k.sig !== gsSig(s)) && !GS.timers[s.id]) gsCheck(s.id);
  }
}

async function gsCheckMap() {
  if (GS.mapChecking || !gsMapReady()) return;
  const name = S.map.name, jobs = gsPool().filter(gsOnMap).map(s => s.id);
  if (!jobs.length) { gsSay(`No custom spots on ${name} yet.`); return; }
  GS.mapChecking = true;
  gsSay(`Checking ${gsPlural(jobs.length, "spot")} on ${name}...`);
  const tally = { ok: 0, warn: 0, bad: 0 };
  let next = 0;
  const run = async () => {
    while (next < jobs.length) {
      const r = await gsCheck(jobs[next++]);
      if (!r || (r.errors && r.errors.length)) tally.bad++;
      else if (r.warnings && r.warnings.length) tally.warn++;
      else tally.ok++;
    }
  };
  await Promise.all([run(), run(), run(), run()]);
  GS.mapChecking = false;
  gsSay(`Check Map ${name}: ${gsPlural(jobs.length, "spot")}: ${tally.ok} OK, ${gsPlural(tally.warn, "warning")}, ${gsPlural(tally.bad, "error")}.`, tally.bad > 0);
}

function gsRuleSaved(id, region) {
  const s = gsSpot(id); if (!s) return;
  GS.autoRegions.delete(id);
  GS.manualRegions.add(id);
  if (region && s.region !== region) {
    gsMark(); s.region = region;
    gsSay(`${s.label} is now in region ${region}. Save to write it to gs_positions.json too.`);
  }
  delete GS.checks[id];
  gsBadge(); gsShow(); touch();
  gsCheck(id);
}

function gsCheckOf(s) {
  const c = GS.checks[s.id];
  return c && c.sig === gsSig(s) ? c : null;
}

function gsCheckBadge(s) {
  if (!gsOnMap(s)) return gsPill("other map", "dim", "Open this spot's map to check it");
  const c = gsCheckOf(s);
  if (!c) return gsPill("not checked", "dim", "Click Check to run the spot rules");
  if (c.busy) return gsPill("checking...", "dim");
  const r = c.res;
  if (r.errors && r.errors.length) return gsPill(gsPlural(r.errors.length, "error"), "bad", r.errors.join("\n"));
  if (r.warnings && r.warnings.length) return gsPill(gsPlural(r.warnings.length, "warning"), "warn", r.warnings.join("\n"));
  return gsPill("OK", "ok");
}

function gsRuleBadge(s) {
  const rule = typeof lwRuleOf === "function" ? lwRuleOf(s.id) : null;
  const text = rule === null ? "Logic" : rule || "True";
  const short = text.length > GS_RULE_CUT ? text.slice(0, GS_RULE_CUT - 1) + "…" : text;
  const b = el("button", { className: "gs-rule" + (rule === "True" || rule === "" ? " free" : ""), textContent: short, title: `Logic rule: ${text}\nClick to edit it in the Logic window` });
  b.addEventListener("click", ev => { ev.stopPropagation(); if (typeof lwOpenFor === "function") lwOpenFor(gsLogicFor(s)); });
  return b;
}

function gsPaintSpot(id) {
  const panel = $("gs-panel"), s = gsSpot(id);
  if (!panel || !GS.open || !s) return;
  const card = Array.from(panel.querySelectorAll(".gs-spot[data-id]")).find(x => x.dataset.id === id);
  if (!card) return;
  const b = card.querySelector(".gs-badge-slot"), d = card.querySelector(".gs-detail");
  if (b) b.replaceChildren(gsCheckBadge(s));
  if (d) d.replaceChildren(...gsDetail(s));
}

function gsFootPaint() {
  const panel = $("gs-panel"), f = panel && panel.querySelector(".gs-foot");
  if (f) f.replaceWith(gsFoot());
}

function gsEdited(s) { gsCheck(s.id); gsBadge(); touch(); }

function gsEditSoon(s) {
  const id = s.id;
  clearTimeout(GS.timers[id]);
  GS.timers[id] = setTimeout(() => { delete GS.timers[id]; gsCheck(id); }, GS_WAIT);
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

function gsObstacles(s, box) {
  const list = el("div", { className: "gs-obs" });
  (s.obstacles || []).forEach((o, k) => {
    const rm = el("button", { className: "gs-x-small", textContent: "×", title: "Remove this obstacle" });
    rm.addEventListener("click", () => { gsMark(); s.obstacles.splice(k, 1); if (!s.obstacles.length) delete s.obstacles; gsEdited(s); gsShow(); });
    const key = `${s.id}:obs${k}`;
    const coords = el("span", {}, ...[0, 1, 2].map(a => gsNum(o.at[a], 0.1, x => { gsMark(key); o.at[a] = gsR3(x); gsEditSoon(s); }, { w: "5.4em", key: `${key}:${a}` })));
    const actor = GS_ACTOR[o.kind] || o.kind;
    const sp = gsGameButton("Spawn", "gs-spawn-small", () => gsSpawn(actor, o.at), `Spawn ${actor} here in the running game`);
    list.append(el("div", { className: "row" }, el("span", { className: "gs-dia", style: `background:${GS_ROCK}` }), el("span", { textContent: o.kind }), coords, sp, rm));
  });
  const add = el("div", { className: "row" }, el("span", { className: "soft", textContent: "Add:" }));
  for (const [kind, label, locks] of GS_ROCKS) {
    const b = el("button", { textContent: label, title: locks ? "Locks the spot: placed on it (within 1.4 m). Give its logic rule Explosives / Hammer." : "Blocks the way: placed 3.5 m in front of the spot, keep it on a floor and away from doors" });
    b.addEventListener("click", () => {
      gsMark();
      const f = gsRad(s.facing), at = locks ? s.to.slice() : [gsR3(s.to[0] + Math.sin(f) * 3.5), s.to[1], gsR3(s.to[2] + Math.cos(f) * 3.5)];
      (s.obstacles = s.obstacles || []).push({ kind, at });
      gsEdited(s); gsShow();
    });
    add.append(b);
  }
  list.append(add);
  box.append(list);
}

function gsDetail(s) {
  const out = [], chk = gsCheckOf(s);
  if (chk && chk.res) {
    const r = chk.res, info = [];
    if (r.height !== undefined && r.height !== null) info.push(`${r.height} m above floor`);
    if (r.room !== undefined && r.room !== null) info.push(`room ${r.room}`);
    if (info.length) out.push(el("div", { className: "soft", textContent: info.join(", ") }));
    for (const m of r.errors || []) out.push(el("div", { className: "gs-err", textContent: m }));
    for (const m of r.warnings || []) out.push(el("div", { className: "warn", textContent: m }));
    const nb = r.nearest_container, mb = nb && GS.mapData ? GS.mapData.containers.find(b => b.hash === nb.hash) : null;
    if (nb && !s.container && !s.attach_hash && !nb.claimed && !(mb && gsClaimed(mb, s.id))) {
      const b = el("button", { textContent: `Attach to ${nb.kind} ${nb.dist} m away`, title: nb.hash });
      b.addEventListener("click", () => { gsMark(); s.container = nb.kind; s.attach_hash = nb.hash; s.to = nb.pos.slice(); if (mb && mb.file) s.file = mb.file; delete s.surface; delete s.facing; gsEdited(s); gsShow(); });
      out.push(el("div", { className: "row" }, b));
    }
  }
  return out;
}

function gsCardHead(s, open) {
  const x = el("button", { className: "gs-x", textContent: "×", title: "Remove this Skulltula from the map (Delete)" });
  x.addEventListener("click", ev => { ev.stopPropagation(); gsDelete(s.id); });
  const name = el("b", { className: "gs-label", textContent: s.label || s.id });
  const head = el("div", { className: "gs-card-head" }, el("span", { className: "gs-dia", style: `background:${gsColourOf(s)}` }), name, gsPill(gsTypeLabel(s), "k-" + gsKind(s)), el("span", { className: "gs-badge-slot" }, gsCheckBadge(s)), x);
  head.title = open ? "" : "Click to select and edit";
  head.addEventListener("click", ev => { if (ev.target === x) return; if (GS.sel !== s.id) gsGoSpot(s); });
  return head;
}

function gsSpotCard(s) {
  const open = GS.sel === s.id;
  const card = el("div", { className: "gs-spot gs-custom" + (open ? " on" : "") });
  card.dataset.id = s.id;
  card.append(gsCardHead(s, open));
  const sum = `${s.area} · ${s.region || "no region"}${s.nocturnal ? " · night" : ""}${s.room !== undefined ? ` · room ${s.room}` : ""}`;
  card.append(el("div", { className: "row gs-sum" }, el("span", { className: "soft", textContent: sum }), gsRuleBadge(s)));
  const acts = el("div", { className: "row gs-acts" });
  const btn = (t, f, title, cls, off) => { const b = el("button", { textContent: t, title: title || "", className: cls || "", disabled: !!off }); b.addEventListener("click", f); acts.append(b); return b; };
  acts.append(gsGameButton("Spawn in game", "gs-spawn", () => gsSpawn(GS_SKULL, s.to), "Spawn a Gold Skulltula at this spot in the running Longshot 4 game"));
  if (s.container && !s.attach_hash) acts.append(gsGameButton(`Spawn ${s.container}`, "gs-spawn", () => gsSpawn(GS_ACTOR[s.container], s.to), `Spawn ${GS_ACTOR[s.container]} at this spot in the running game`));
  btn("Focus", () => gsGoSpot(s), "Center the 3D view on this spot");
  btn("Check", () => gsCheck(s.id), "Run the spot rules on this spot");
  btn("Duplicate", () => gsDuplicate(s), "Copy this spot as a new one");
  card.append(acts);
  if (!open) return card;
  const lk = `${s.id}:label`;
  const label = el("input", { type: "text", value: s.label || "", placeholder: "label", style: "flex:1" });
  label.dataset.gsf = lk;
  label.addEventListener("input", () => { gsMark(lk); s.label = label.value; const b = card.querySelector(".gs-label"); if (b) b.textContent = s.label || s.id; gsBadge(); gsFootPaint(); });
  label.addEventListener("change", () => { if (!s.label.trim()) { s.label = s.id; label.value = s.id; } gsShow(); });
  card.append(el("div", { className: "row" }, el("span", { className: "soft gs-k", textContent: "label" }), label));
  const areaSel = el("select", { title: "The area this spot belongs to" }, ...GS.st.areas.map(x => el("option", { value: x.area, textContent: x.area })));
  areaSel.value = s.area;
  areaSel.addEventListener("change", () => { gsMark(); s.area = areaSel.value; gsEdited(s); gsShow(); });
  const night = el("input", { type: "checkbox", checked: !!s.nocturnal });
  night.addEventListener("change", () => { gsMark(); if (night.checked) s.nocturnal = true; else delete s.nocturnal; gsEdited(s); gsShow(); });
  card.append(el("div", { className: "row" }, el("span", { className: "soft gs-k", textContent: "area" }), areaSel, el("label", { title: "Spawn the nocturnal Gold Skulltula (only out at night). Its logic rule should then need Night." }, night, el("span", { textContent: "nocturnal" }))));
  const a = gsArea(s.area);
  const chk = gsCheckOf(s);
  const roomRegs = gsRoomRegions(s);
  const allRegions = (chk && chk.res && Array.isArray(chk.res.all_regions) && chk.res.all_regions.length)
    ? chk.res.all_regions
    : (GS.mapData && Array.isArray(GS.mapData.all_regions) && GS.mapData.all_regions.length)
      ? GS.mapData.all_regions
      : (GS.allRegions || []);
  const curReg = (s.region || "").trim();
  const uniq = xs => { const out = []; for (const x of xs || []) if (typeof x === "string" && x.trim() && !out.includes(x)) out.push(x); return out; };
  const roomList = uniq(roomRegs), areaList = uniq(a ? a.regions : []), allList = uniq(allRegions);
  const knownOpts = new Set([...roomList, ...areaList, ...allList]);
  const regSel = el("select", { style: "flex:1; min-width:0", title: "The OoTR World region for this spot" });
  regSel.dataset.gsf = `${s.id}:region`;
  if (!curReg) regSel.append(el("option", { value: "", textContent: "pick a region" }));
  else if (!knownOpts.has(curReg)) regSel.append(el("option", { value: curReg, textContent: allList.length ? `${curReg} (not in World)` : curReg }));
  if (roomList.length) regSel.append(el("optgroup", { label: "This room" }, ...roomList.map(r => el("option", { value: r, textContent: r }))));
  if (areaList.length) regSel.append(el("optgroup", { label: `Area (${s.area})` }, ...areaList.map(r => el("option", { value: r, textContent: r }))));
  if (allList.length) regSel.append(el("optgroup", { label: "All World regions" }, ...allList.map(r => el("option", { value: r, textContent: r }))));
  regSel.value = curReg;
  regSel.addEventListener("change", () => {
    gsMark();
    s.region = regSel.value;
    GS.autoRegions.delete(s.id);
    GS.manualRegions.add(s.id);
    gsEdited(s);
    gsShow();
  });
  card.append(el("div", { className: "row" }, el("span", { className: "soft gs-k", textContent: "region" }), regSel));
  if (!curReg) {
    card.append(el("div", { className: "warn", textContent: "Pick a World region before saving" }));
  } else {
    const badReg = allList.length ? !allList.includes(curReg) : (a && !a.regions.includes(curReg));
    if (badReg) {
      const why = allList.length
        ? `${curReg} is not a region of World/*.json. Pick a valid region above or in the Logic window.`
        : `${curReg} is not one of ${s.area}'s regions (${a.regions.join(", ")}). Change it above or in the Logic window.`;
      card.append(el("div", { className: "warn", textContent: why }));
    }
    if (roomList.length > 1) card.append(el("div", { className: "soft", textContent: `${roomList.length} regions in room — override if needed` }));
  }
  if (s.attach_hash) {
    const clr = el("button", { textContent: "Clear attach", title: "Make this a new crate or tree at the same spot" });
    clr.addEventListener("click", () => { gsMark(); delete s.attach_hash; s.facing = s.facing || 0; gsEdited(s); gsShow(); });
    const re = el("button", { textContent: "Re-pick", title: "Click another crate or tree on the map for this spot" });
    re.addEventListener("click", () => { GS.repick = true; GS.mode = s.container; GS.glow = true; gsSay(`Click a ${s.container} on the map for ${s.label}.`); touch(); });
    card.append(el("div", { className: "row gs-attach" }, gsPill("attach " + s.attach_hash, "k-" + s.container, "attach_hash"), clr, re));
  } else if (s.container) {
    const near = gsSnapBox(s);
    const row = el("div", { className: "row gs-attach" }, gsPill(`new ${s.container}`, "k-" + s.container, "A new crate or tree is added at this spot"));
    if (near) {
      const b = el("button", { textContent: `Snap nearest (${near.d.toFixed(1)}m)`, title: `Attach this spot to the nearest free ${s.container} (${near.b.hash}) and move it there` });
      b.addEventListener("click", () => gsSnapTo(s, near.b));
      row.append(b);
    }
    card.append(row);
  }
  const tk = `${s.id}:to`;
  card.append(el("div", { className: "row" }, el("span", { className: "soft gs-k", textContent: "to" }), ...[0, 1, 2].map(i => gsNum(s.to[i], 0.1, x => { gsMark(tk); s.to[i] = gsR3(x); gsEditSoon(s); }, { key: `${tk}${i}` })),
    (() => { const b = el("button", { textContent: "Move", title: "Click the map to move this spot" }); b.addEventListener("click", () => { GS.repick = true; GS.mode = gsKind(s); gsSay(`Click the map to move ${s.label}. Esc stops.`); touch(); }); return b; })()));
  if (!s.attach_hash) {
    const fv = s.facing === undefined ? 0 : s.facing, fk = `${s.id}:facing`;
    const slide = el("input", { type: "range", min: "0", max: "360", step: "1", value: String(fv), style: "flex:1" });
    const num = gsNum(gsF1(fv), 0.1, x => { gsMark(fk); s.facing = gsWrap(x); slide.value = String(s.facing); gsEditSoon(s); }, { cls: "gs-facing", key: fk, done: n => { n.value = String(gsF1(s.facing)); } });
    slide.addEventListener("input", () => { gsMark(fk); s.facing = gsWrap(+slide.value); num.value = String(gsF1(s.facing)); gsEditSoon(s); });
    card.append(el("div", { className: "row" }, el("span", { className: "soft gs-k", textContent: "facing" }), slide, num));
  }
  const rot = el("input", { type: "text", placeholder: "rotate: x, y, z radians (optional)", value: s.rotate ? s.rotate.join(", ") : "", style: "flex:1" });
  rot.dataset.gsf = `${s.id}:rot`;
  rot.addEventListener("change", () => {
    const v = rot.value.split(",").map(t => parseFloat(t.trim()));
    if (rot.value.trim() && !(v.length === 3 && v.every(Number.isFinite))) { gsSay("rotate needs three numbers", true); return; }
    gsMark();
    if (!rot.value.trim()) delete s.rotate; else s.rotate = v.map(gsR3);
    gsEdited(s); gsFootPaint();
  });
  card.append(el("div", { className: "row" }, rot));
  gsObstacles(s, card);
  const id = el("button", { className: "gs-id", textContent: `id ${s.id}`, title: "Copy the id" });
  id.addEventListener("click", () => copy(s.id, id));
  card.append(el("div", { className: "row soft" }, id, el("span", { textContent: gsMapOfFile(s.file), title: s.file })));
  card.append(el("div", { className: "gs-detail" }, ...gsDetail(s)));
  return card;
}

function gsVanillaCard(c) {
  const out = gsOut().has(c.hash), open = GS.vsel === c.hash;
  const card = el("div", { className: "gs-spot gs-van" + (out ? " out" : "") + (open ? " on" : "") });
  const name = el("b", { className: "gs-label", textContent: c.name || c.hash });
  const tags = el("span", { className: "gs-tags" });
  if (c.nocturnal) tags.append(gsPill("night", "dim"));
  if (c.soil_fallback) tags.append(gsPill("soil-and-bugs → regular Skulltula if unpicked", "st-gimmick", "A bean patch: when the seed does not pick it, a regular Skulltula comes out of the soil instead"));
  if (c.status && !["movable", "stay"].includes(c.status)) tags.append(gsPill(c.status, "st-" + c.status));
  const head = el("div", { className: "gs-card-head" }, el("span", { className: "gs-dot", style: `background:${GS_GOLD}` }), name, tags);
  head.addEventListener("click", () => gsGoVanilla(c));
  card.append(head);
  card.append(el("div", { className: "soft gs-sum", textContent: `${c.area} · ${c.region || "no region"}${c.room !== null && c.room !== undefined ? ` · room ${c.room}` : ""}` }));
  const acts = el("div", { className: "row gs-acts" });
  const why = out ? "" : gsOutWhy(c);
  const tog = el("button", { className: out ? "gs-out" : "gs-in", textContent: out ? "Excluded: Include" : "In Pool: Exclude", disabled: !!why, title: why || (out ? "Put this vanilla Skulltula back in its area's pool" : "Drop this vanilla Skulltula from its area's pool") });
  tog.addEventListener("click", () => gsToggleOut(c));
  acts.append(tog);
  const f = el("button", { textContent: "Focus", disabled: !c.pos }); f.addEventListener("click", () => gsGoVanilla(c));
  const lg = el("button", { className: "gs-rule", textContent: "Logic", disabled: !c.name, title: "Open this Skulltula's logic rule in the Logic window" });
  lg.addEventListener("click", () => { if (typeof lwOpenFor === "function") lwOpenFor({ kind: "location", id: c.name, label: c.name }); });
  acts.append(f, lg);
  card.append(acts);
  if (why) card.append(el("div", { className: "soft gs-why", textContent: why }));
  if (open && c.note) card.append(el("div", { className: "soft", textContent: c.note }));
  return card;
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
  GS.work = JSON.parse(GS.base || JSON.stringify(GS.st.positions)); GS.repick = false; GS.markKey = ""; GS.autoRegions.clear(); GS.manualRegions.clear();
  if (GS.sel && !gsSpot(GS.sel)) GS.sel = "";
  gsBadge(); gsSay("Reverted to the saved file. Ctrl+Z brings the changes back."); touch();
  gsAutoCheck();
}

function gsFoot() {
  const dirty = gsDirty(), foot = el("div", { className: "gs-foot" });
  if (GS.said) foot.append(el("div", { className: (GS.said.bad ? "warn" : "soft") + " gs-said", textContent: GS.said.text }));
  const save = el("button", { className: "on", textContent: `Save${dirty ? " *" : ""}`, disabled: GS.busy || !GS.work, title: "Save positions to gs_positions.json (Ctrl+S). Logic rules are saved from the Logic window." });
  save.addEventListener("click", gsSave);
  const undo = el("button", { textContent: "Undo", disabled: GS.busy || !GS.undo.length, title: `Undo (Ctrl+Z), ${gsPlural(GS.undo.length, "step")}` });
  undo.addEventListener("click", gsUndo);
  const redo = el("button", { textContent: "Redo", disabled: GS.busy || !GS.redo.length, title: `Redo (Ctrl+Y or Ctrl+Shift+Z), ${gsPlural(GS.redo.length, "step")}` });
  redo.addEventListener("click", gsRedo);
  const rev = el("button", { className: GS.armed ? "gs-arm" : "", textContent: GS.armed ? "Confirm Revert?" : "Revert", disabled: GS.busy || !dirty, title: GS.armed ? "Click again within 4 seconds to drop every unsaved change" : "Drop every unsaved change (asks to confirm)" });
  rev.addEventListener("click", gsRevertClick);
  const reload = el("button", { textContent: "Reload", disabled: GS.busy || dirty, title: "Read the files again" });
  reload.addEventListener("click", () => { GS.work = null; gsLoad(); });
  foot.append(el("div", { className: "row" }, save, undo, redo, rev, reload));
  const keys = el("details", { className: "gs-keys", open: GS.keysOpen }, el("summary", { textContent: "Shortcuts" }),
    el("div", { textContent: "1 Wall, 2 Ground, 3 Crate, 4 Tree, 0 or Esc Off. Delete or Backspace removes the selected spot. [ and ] step through this map's spots. Ctrl+S Save, Ctrl+Z Undo, Ctrl+Y or Ctrl+Shift+Z Redo, ? Help. They work while no text field has focus (Ctrl+S works anywhere)." }));
  keys.addEventListener("toggle", () => { GS.keysOpen = keys.open; });
  foot.append(keys);
  return foot;
}

async function gsSave() {
  if (GS.busy || !GS.work) return;
  gsDisarm();
  const missing = gsPool().find(s => !(s.region || "").trim());
  if (missing) {
    GS.sel = missing.id;
    GS.vsel = "";
    GS.scrollSel = true;
    const where = !gsOnMap(missing) && missing.file ? ` on ${gsMapOfFile(missing.file)}` : "";
    const msg = `Cannot save: ${missing.label || missing.id}${where} has no region. Pick a World region first.`;
    GS.said = { text: msg, bad: true };
    if (typeof toast === "function") toast(msg);
    gsShow();
    if (typeof touch === "function") touch();
    return;
  }
  GS.busy = true; gsSay("Saving...");
  try {
    const r = await post("/api/gs/save", { version: GS.version, note: GS.work.note, pool: GS.work.pool, excluded_vanilla: GS.work.excluded_vanilla });
    GS.work = JSON.parse(JSON.stringify(r.positions)); GS.base = JSON.stringify(GS.work); GS.version = r.version; GS.markKey = "";
    GS.autoRegions.clear();
    if (GS.st) GS.st.migrated = false;
    const w = r.warnings || [];
    if (typeof toast === "function") toast(`Saved to ${r.saved_path}${w.length ? `, ${gsPlural(w.length, "warning")}` : ""}`);
    GS.said = { text: w.length ? "Saved with warnings:\n" + w.join("\n") : `Saved to ${r.saved_path}.`, bad: w.length > 0 };
    GS.mapName = ""; gsMapLoad();
  } catch (e) {
    GS.said = { text: "Not saved: " + e.message, bad: true };
  }
  GS.busy = false;
  gsBadge(); gsShow();
}

function gsShow() {
  gsBadge();
  const btn = $("gs-btn"), panel = $("gs-panel");
  if (!btn || !panel) return;
  btn.classList.toggle("on", GS.open);
  panel.className = GS.open ? "open" : "";
  if (!GS.open) return;
  const act = document.activeElement, keep = panel.scrollTop;
  const fk = act && panel.contains(act) && act.dataset ? act.dataset.gsf || "" : "";
  panel.replaceChildren();
  if (GS.why) { panel.append(el("div", { className: GS.why.startsWith("loading") ? "soft" : "warn", textContent: GS.why })); return; }
  if (!GS.st || !GS.work) return;
  gsHeader(panel);
  const body = el("div", { id: "gs-body" });
  panel.append(body); gsBody(body);
  panel.append(gsFoot());
  panel.scrollTop = keep;
  if (GS.scrollSel) {
    GS.scrollSel = false;
    const it = (GS.sel || GS.vsel) ? body.querySelector(".gs-spot.on") : null;
    if (it) it.scrollIntoView({ block: "nearest" });
  }
  if (fk) { const f = Array.from(panel.querySelectorAll("[data-gsf]")).find(x => x.dataset.gsf === fk); if (f) f.focus(); }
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

function gsHalo(g, p, r) {
  const k = devicePixelRatio;
  g.strokeStyle = "#fff"; g.lineWidth = 2.5 * k; g.beginPath(); g.arc(p[0], p[1], r * k, 0, 7); g.stroke();
  g.strokeStyle = "#fff6"; g.lineWidth = 1 * k; g.beginPath(); g.arc(p[0], p[1], (r + 4) * k, 0, 7); g.stroke();
}

function drawGs(F, g) {
  if (!GS.open || !S.map) return;
  if (GS.mapName !== S.map.name) { gsMapLoad(); return; }
  const md = GS.mapData; if (!md || md.map !== S.map.name) return;
  const k = devicePixelRatio, boxes = [], boxMode = GS.mode === "crate" || GS.mode === "tree";
  if (GS.glow || boxMode) {
    for (const b of md.containers) {
      if (boxMode && b.kind !== GS.mode) continue;
      if (!inCut(b.pos[1])) continue;
      const p = project(F, b.pos); if (!p) continue;
      const r = gsBoxR(F, b, p), kc = GS_COLOUR[b.kind] || "#fff";
      g.strokeStyle = gsClaimed(b, GS.repick ? GS.sel : "") ? "#8a8f99" : kc; g.lineWidth = 2.5 * k;
      g.beginPath(); g.arc(p[0], p[1], r, 0, 7); g.stroke();
      gsGlyph(g, p, b.kind === "tree" ? "T" : "C", kc, r);
    }
  }
  const out = gsOut();
  for (const sk of md.skulltulas) {
    const on = sk.hash === GS.vsel;
    if (!inCut(sk.pos[1]) && !on) continue;
    const p = project(F, sk.pos); if (!p) continue;
    const gone = out.has(sk.hash);
    g.globalAlpha = gone ? 0.4 : 1;
    g.fillStyle = GS_GOLD; g.strokeStyle = "#000"; g.lineWidth = k;
    g.beginPath(); g.arc(p[0], p[1], (on ? 7 : 5.5) * k, 0, 7); g.fill(); g.stroke();
    if (gone) { const r = 5 * k; g.strokeStyle = "#ff6b6b"; g.lineWidth = 2.5 * k; g.beginPath(); g.moveTo(p[0] - r, p[1] - r); g.lineTo(p[0] + r, p[1] + r); g.moveTo(p[0] + r, p[1] - r); g.lineTo(p[0] - r, p[1] + r); g.stroke(); }
    if (on) gsHalo(g, p, 12);
    if (p[2] < 120 || on) gsText(g, p, `${sk.name || sk.hash}${gone ? " (excluded)" : ""}`, on ? "#fff" : GS_GOLD, boxes);
    g.globalAlpha = 1;
  }
  for (const s of gsPool()) {
    if (!md.files.includes(s.file)) continue;
    const on = s.id === GS.sel;
    if (!inCut(s.to[1]) && !on) continue;
    const colour = gsColourOf(s), p = project(F, s.to);
    for (const o of s.obstacles || []) { const q = project(F, o.at); if (q) gsDiamond(g, q, 6 * k, GS_ROCK); }
    if (!p) continue;
    if (s.facing !== undefined && !s.attach_hash) gsArrow(F, g, s.to, s.facing, colour);
    gsDiamond(g, p, (on ? 9 : 7) * k, colour);
    if (on) gsHalo(g, p, 13);
    if (p[2] < 120 || on) gsText(g, p, s.label || s.id, on ? "#fff" : colour, boxes);
  }
}

function gsPickMarker(x, y) {
  const md = GS.mapData; if (!md || !S.map || md.map !== S.map.name) return null;
  const F = frame(); let best = null, bd = 12 * devicePixelRatio;
  for (const s of gsPool()) { if (!md.files.includes(s.file)) continue; const p = project(F, s.to); if (!p) continue; const d = Math.hypot(p[0] - x, p[1] - y); if (d < bd) { bd = d; best = { id: s.id }; } }
  if (best) return best;
  for (const sk of md.skulltulas) { const p = project(F, sk.pos); if (!p) continue; const d = Math.hypot(p[0] - x, p[1] - y); if (d < bd) { bd = d; best = { hash: sk.hash }; } }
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
  const placing = GS.mode !== "off" && gsMapReady() && !!gsMapArea();
  if (placing && !shift && !GS.busy) {
    const own = GS.repick ? GS.sel : "";
    if (GS.mode === "crate" || GS.mode === "tree") {
      const b = gsPickBox(x, y, GS.mode);
      if (b && !gsClaimed(b, own)) { gsPlace({ at: b.pos, normal: [0, 1, 0] }, b); return true; }
      if (b) { gsSay(`That ${b.kind} is already used by ${gsUsers(b, own).join(", ")}.`, true); return true; }
    }
    const h = pickHit(x, y);
    if (!h) { gsSay("No ground under that click (the Collision layer must be on).", true); return true; }
    gsPlace(h);
    return true;
  }
  const m = gsPickMarker(x, y);
  if (!m) return false;
  GS.scrollSel = true;
  if (m.id) {
    GS.sel = m.id; GS.vsel = ""; gsCheck(m.id);
    const s = gsSpot(m.id);
    if (s && typeof lwSelect === "function") lwSelect(gsLogicFor(s));
  } else {
    GS.vsel = m.hash; GS.sel = "";
    const c = gsClass(m.hash);
    if (c && c.name && typeof lwSelect === "function") lwSelect({ kind: "location", id: c.name, label: c.name });
  }
  gsShow(); touch();
  return true;
}

function gsStep(dir) {
  if (!gsMapReady()) return;
  const list = gsPool().filter(gsOnMap);
  if (!list.length) { gsSay(`No custom spots on ${S.map.name} yet.`); return; }
  const i = list.findIndex(s => s.id === GS.sel);
  const s = list[((i < 0 ? (dir > 0 ? -1 : 0) : i) + dir + list.length) % list.length];
  gsGoSpot(s);
}

if (typeof document !== "undefined") {
  document.addEventListener("keydown", e => {
    if (!GS.open || (document.body.dataset.tab || "map") !== "map") return;
    const lwin = $("logic-win");
    if (lwin && lwin.contains(e.target)) return;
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
    if (e.key === "Escape") { if (GS.mode !== "off" || GS.repick) gsSetMode("off"); return; }
    if ((e.key === "Delete" || e.key === "Backspace") && GS.sel && gsSpot(GS.sel)) { e.preventDefault(); gsDelete(GS.sel); return; }
    if (e.repeat) return;
    if (Object.prototype.hasOwnProperty.call(GS_MODE_KEYS, e.key)) { e.preventDefault(); gsSetMode(GS_MODE_KEYS[e.key]); }
    else if (e.key === "[") { e.preventDefault(); gsStep(-1); }
    else if (e.key === "]") { e.preventDefault(); gsStep(1); }
    else if (e.key === "?") { e.preventDefault(); GS.helpOpen = !GS.helpOpen; gsShow(); }
  });
}
if (typeof window !== "undefined") {
  window.addEventListener("beforeunload", e => { if (gsDirty()) { e.preventDefault(); e.returnValue = ""; } });
  window.GSStudio = { reload: gsReload };
}
if (typeof $ === "function" && $("gs-btn")) $("gs-btn").addEventListener("click", gsToggle);
