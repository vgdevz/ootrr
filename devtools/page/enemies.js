"use strict";
const EM_COLOUR = { vanilla: "#ff9db0", special: "#ffd800", hand: "#3cff9a", generated: "#3fd0ff", fill: "#d17bff", preview: "#5eead4" };
const EM_SPARE = ["#6ee7ff", "#ff7b72", "#ffffff"];
const EM_GUARD = "#ff9f1a", EM_LIGHT = "#ff4df0";
const EM = { open: false, helpOpen: false, name: "", placementsFor: "", loadingFor: "", loadPromise: null, baseRows: [], fill: "", fillRows: [], fills: [], fillsLoaded: false, fillsWhy: "", previewRows: [], previewDrop: new Set(), rows: [], seq: 0, off: new Set(), guards: true, why: "", hover: null, kinds: [], loads: {}, max: 0, kwhy: "", sel: new Set(), hi: "", allOpen: false, sort: "name", dir: 1, gates: [], gshow: true, gsel: "", gwhy: "", said: null, busy: false, target: "", goal: null, goalFor: "" };
function emSyncRows() { EM.rows = EM.baseRows.filter(r => !EM.previewDrop.has(r.id)).concat(EM.fillRows, EM.previewRows); }
const EM_GATE = "#c58bff", EM_HELD = "#8a8f99";
const EM_COLS = [
  ["name", "Kind"], ["type", "Type"], ["size", "Size r x h"], ["hp", "HP"], ["rank", "Rank"], ["count", "On map"],
];
const emLoads = k => EM.loads[k] || [k];
const emSortVal = (k, c, key) => {
  if (key === "name") return (k.name || k.kind).toLowerCase();
  if (key === "type") return k.type || "";
  if (key === "size") return k.radius == null ? null : k.radius * 1000 + (k.height || 0);
  if (key === "count") return c;
  return k[key] == null ? null : k[key];
};
function emSorted(list, counts) {
  const key = EM.sort, dir = EM.dir;
  return [...list].sort((a, b) => {
    const x = emSortVal(a, counts.get(a.kind) || 0, key), y = emSortVal(b, counts.get(b.kind) || 0, key);
    if (x === y) return a.kind < b.kind ? -1 : 1;
    if (x === null) return 1;
    if (y === null) return -1;
    return (x < y ? -1 : 1) * dir;
  });
}
const emFix = v => v == null ? "?" : String(+v.toFixed(2));

async function emLoadKinds() {
  try {
    const j = await get("/api/enemies/kinds");
    EM.kinds = Array.isArray(j.kinds) ? j.kinds : []; EM.loads = j.loads || {}; EM.max = j.max_kinds || 0; EM.kwhy = "";
  } catch (e) {
    EM.kinds = []; EM.kwhy = `Enemy kinds can't be read: ${e.message}`;
  }
  emShow(); if (S.look.boxes) rebuild();
}

function emPick1(k, ev) {
  if (ev.ctrlKey || ev.metaKey) { if (EM.sel.has(k)) EM.sel.delete(k); else EM.sel.add(k); }
  else EM.sel = new Set([k]);
  emShow();
}

function emLight(k) {
  EM.hi = EM.hi === k ? "" : k;
  emShow(); touch();
}

function emRow(k, counts, onMap) {
  const tr = el("tr", { className: (EM.sel.has(k.kind) ? "sel" : "") + (onMap && EM.hi === k.kind ? " hi" : "") });
  const n = counts.get(k.kind) || 0;
  const bar = k.rank == null ? el("span", { className: "soft", textContent: "-" })
    : el("span", { className: "bar", title: `rank ${k.rank} of 10` }, el("span", { style: `width:${Math.min(10, k.rank) * 10}%` }));
  tr.append(
    el("td", { title: k.kind }, el("div", { textContent: k.name || k.kind }), el("div", { className: "soft kid", textContent: k.kind })),
    el("td", {}, el("span", { className: "pill " + (k.type || ""), textContent: k.type || "?" })),
    el("td", { textContent: `${emFix(k.radius)} x ${emFix(k.height)}` }),
    el("td", { textContent: k.hp == null ? "?" : String(k.hp) }),
    el("td", {}, bar),
    el("td", { textContent: String(n) }),
  );
  if (onMap) {
    const b = el("button", { className: "em-place", textContent: "Place", title: "Place this kind (Ctrl+click adds kinds)" });
    b.addEventListener("click", ev => { ev.stopPropagation(); emPick1(k.kind, ev); });
    tr.append(el("td", {}, b));
    tr.title = EM.hi === k.kind ? "Click to stop highlighting this kind" : "Click to highlight every placement of this kind";
    tr.addEventListener("click", () => emLight(k.kind));
  } else tr.addEventListener("click", ev => emPick1(k.kind, ev));
  return tr;
}

function emTable(list, counts, onMap) {
  const t = el("table", { className: "em-pal" });
  const head = el("tr", {});
  for (const [key, label] of EM_COLS) {
    const th = el("th", { textContent: label + (EM.sort === key ? (EM.dir > 0 ? " ▲" : " ▼") : ""), title: "sort by " + label });
    th.dataset.sort = key;
    th.addEventListener("click", () => { if (EM.sort === key) EM.dir = -EM.dir; else { EM.sort = key; EM.dir = key === "hp" || key === "rank" || key === "count" ? -1 : 1; } emShow(); });
    head.append(th);
  }
  if (onMap) head.append(el("th", { textContent: "", style: "cursor:default" }));
  t.append(el("thead", {}, head));
  const body = el("tbody", {});
  for (const k of emSorted(list, counts)) body.append(emRow(k, counts, onMap));
  t.append(body);
  return t;
}

function emPalette() {
  const box = $("em-pal");
  box.replaceChildren();
  if (EM.kwhy) { box.append(el("div", { className: "warn", textContent: EM.kwhy })); return; }
  if (!EM.kinds.length) { box.append(el("div", { className: "soft", textContent: "loading kinds..." })); return; }
  const counts = new Map(), seen = new Set();
  const here = S.map && S.map.name === EM.name && !EM.why;
  if (here) for (const r of EM.baseRows) {
    counts.set(r.kind, (counts.get(r.kind) || 0) + 1);
    for (const c of emLoads(r.kind)) seen.add(c);
  }
  const on = EM.kinds.filter(k => counts.has(k.kind));
  if (EM.hi && !counts.has(EM.hi)) EM.hi = "";
  if (here) {
    box.append(el("h3", { textContent: "On this map" }));
    emReshuffleRow(box);
    box.append(el("div", { id: "em-limit", title: "Distinct kinds on this map and age, the enemies they make counted too", textContent: `${seen.size} kinds` }));
    const hidden = [...seen].filter(c => !on.some(k => k.kind === c)).length;
    if (hidden) box.append(el("div", { className: "soft", textContent: `${hidden} of them are not placeable kinds (vanilla kinds and the enemies others make)` }));
    if (on.length) box.append(emTable(on, counts, true));
  }
  const all = el("details", { id: "em-all", open: EM.allOpen });
  all.addEventListener("toggle", () => { EM.allOpen = all.open; });
  all.append(el("summary", { id: "em-all-h", textContent: `All placeable (${EM.kinds.length} kinds)`, style: "margin-top:10px; font-weight:600; cursor:pointer" }));
  all.append(emTable(EM.kinds, counts, false));
  box.append(all);
}

const emOrigin = r => r.origin || "unknown";
const emWatchHas = (gt, id) => !!id && Array.isArray(gt.watches) && gt.watches.some(w => (typeof w === "string" ? w : w && w.placement) === id);
function emGuardOf(r) {
  const gs = new Set(r.gate ? [r.gate] : []);
  if (r.id && !r.draft && r.fill === undefined) for (const gt of EM.gates) if (emWatchHas(gt, r.id)) gs.add(gt.id);
  return [...gs];
}
const emGuard = r => !!r.gate || (!!r.id && !r.draft && r.fill === undefined && EM.gates.some(gt => emWatchHas(gt, r.id)));
function emOrigins() {
  const seen = new Set([...Object.keys(EM_COLOUR), ...EM.rows.map(emOrigin)]);
  return [...seen];
}
function emColour(o) {
  if (EM_COLOUR[o]) return EM_COLOUR[o];
  const extra = emOrigins().filter(x => !EM_COLOUR[x]).indexOf(o);
  return EM_SPARE[Math.max(0, extra) % EM_SPARE.length];
}
const emHex = h => { try { return BigInt(h).toString(16).padStart(16, "0"); } catch (e) { return ""; } };
const emPosKey = (n, p) => n + "|" + p.map(v => v.toFixed(1)).join(",");
function emIndex() {
  if (EM.idxFor !== EM.rows) {
    EM.idxFor = EM.rows; EM.byHash = new Map(); EM.byPos = new Map();
    for (const r of EM.rows) { EM.byHash.set(r.hash, r); EM.byPos.set(emPosKey(r.kind, r.pos), r); }
  }
}
function emBuiltHidden(r, tags) {
  if (!EM.off.size || !S.map || !(isEnemy(r.n) || tags.includes("enemy") || tags.includes("vanilla"))) return false;
  if (EM.name !== S.map.name || EM.placementsFor !== S.map.name) { emLoad(); return false; }
  if (EM.why) return false;
  emIndex();
  const m = EM.byHash.get(emHex(r.h)) || EM.byPos.get(emPosKey(r.n, r.p));
  return !!m && EM.off.has(emOrigin(m));
}
const emShown = r => !EM.off.has(emOrigin(r)) && (EM.guards || !emGuard(r)) && inCut(r.pos[1]);

function emRenderFillBar() {
  const sel = $("em-fill"), note = $("em-fill-note");
  if (!sel) return;
  const keep = EM.fill;
  const key = EM.fills.map(f => `${f.index}:${f.count}`).join(",");
  if (sel.dataset.key !== key) {
    sel.dataset.key = key;
    sel.replaceChildren(el("option", { value: "", textContent: "None" }));
    for (const f of EM.fills) sel.append(el("option", { value: String(f.index), textContent: `Fill ${f.index} (${f.count})` }));
  }
  sel.value = EM.fills.some(f => String(f.index) === keep) ? keep : "";
  if (sel.value !== keep) { EM.fill = ""; EM.fillRows = []; emSyncRows(); }
  if (note) note.textContent = EM.fillsWhy || (EM.fillRows.length ? `${EM.fillRows.length} shown` : "");
}

async function emLoadFills() {
  try {
    const j = await get("/api/enemies/fills");
    EM.fills = j.fills || [];
    EM.fillsWhy = "";
    EM.fillsLoaded = true;
  } catch (e) {
    EM.fills = [];
    EM.fillsWhy = `Fills unavailable: ${e.message}`;
  }
  emRenderFillBar();
}

async function emFillSelect(val) {
  const want = String(val || "");
  EM.fill = want;
  mvClear();
  if (EM.hover && EM.hover.fill !== undefined) EM.hover = null;
  if (!want || !S.map || S.map.name !== EM.name) {
    EM.fillRows = [];
    EM.fillsWhy = "";
    emSyncRows();
    emRenderFillBar();
    emShow();
    if (S.look.boxes) rebuild();
    touch();
    return;
  }
  const name = S.map.name, seq = EM.seq, base = name.replace(/_(Adult|Child).*$/, ""), me = (S.maps || []).find(m => m.name === name), age = me ? me.age : "";
  try {
    const fj = await get(`/api/enemies/fill?index=${encodeURIComponent(want)}&map=${encodeURIComponent(base)}`);
    if (seq !== EM.seq || EM.name !== name || EM.fill !== want) return;
    EM.fillRows = fj.rows.filter(r => !age || r.age === "both" || r.age === age);
    EM.fillsWhy = "";
  } catch (e) {
    if (seq !== EM.seq || EM.name !== name || EM.fill !== want) return;
    EM.fillRows = [];
    EM.fillsWhy = `Fill ${want} failed: ${e.message}`;
  }
  emSyncRows();
  emRenderFillBar();
  emShow();
  if (S.look.boxes) rebuild();
  touch();
}

async function emLoad() {
  const name = S.map ? S.map.name : "";
  if ((!EM.open && !EM.off.size) || !name || (name === EM.name && name === EM.placementsFor)) return;
  if (EM.loadingFor === name && EM.loadPromise) return EM.loadPromise;
  const seq = ++EM.seq;
  if (typeof GED !== "undefined") GED.loadSeq++;
  const sameGates = name === EM.name && (EM.gates.length > 0 || (typeof GED !== "undefined" && !!GED.ver));
  const keepGsel = sameGates ? EM.gsel : "";
  EM.name = name; EM.placementsFor = ""; EM.target = ""; EM.goal = null; EM.goalFor = ""; emGoalLoad(name); EM.hi = ""; EM.baseRows = []; EM.fillRows = []; EM.previewRows = []; EM.previewDrop = new Set(); emSyncRows();
  if (!sameGates) { EM.gates = []; EM.gsel = ""; EM.gwhy = ""; }
  EM.why = "loading..."; emShow();
  const p = (async () => {
    const base = name.replace(/_(Adult|Child).*$/, ""), me = (S.maps || []).find(m => m.name === name), age = me ? me.age : "";
    try {
      const j = await get("/api/enemies/placements?map=" + encodeURIComponent(base));
      if (seq !== EM.seq || EM.name !== name) return;
      EM.baseRows = j.rows.filter(r => !age || r.age === "both" || r.age === age); EM.placementsFor = name; EM.why = "";
      const wantFill = EM.fill;
      if (wantFill !== "") {
        try {
          const fj = await get(`/api/enemies/fill?index=${encodeURIComponent(wantFill)}&map=${encodeURIComponent(base)}`);
          if (seq !== EM.seq || EM.name !== name) return;
          if (EM.fill === wantFill) {
            EM.fillRows = fj.rows.filter(r => !age || r.age === "both" || r.age === age);
            EM.fillsWhy = "";
          }
        } catch (fe) {
          if (seq !== EM.seq || EM.name !== name) return;
          if (EM.fill === wantFill) {
            EM.fillRows = [];
            EM.fillsWhy = `Fill ${wantFill} failed: ${fe.message}`;
          }
        }
      }
      emSyncRows();
      try {
        const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(name));
        if (seq !== EM.seq || EM.name !== name) return;
        EM.gates = gj.rows || []; EM.gwhy = "";
        await gedLoad(base);
        if (seq !== EM.seq || EM.name !== name) return;
        if (keepGsel) {
          const all = typeof gedAllGates === "function" ? gedAllGates() : EM.gates;
          if (all.some(g => g.id === keepGsel)) EM.gsel = keepGsel;
        }
      } catch (e) {
        if (seq !== EM.seq || EM.name !== name) return;
        EM.gates = []; EM.gwhy = `Gates can't be read: ${e.message}`;
      }
    } catch (e) {
      if (seq !== EM.seq || EM.name !== name) return;
      EM.placementsFor = "";
      EM.baseRows = []; EM.fillRows = []; EM.previewRows = []; EM.previewDrop = new Set(); emSyncRows(); EM.why = `Enemy placements can't be read: ${e.message}`;
    }
    if (seq !== EM.seq || EM.name !== name) return;
    emShow(); emInfo(); rebuild();
  })().finally(() => {
    if (EM.loadPromise === p) { EM.loadPromise = null; EM.loadingFor = ""; }
  });
  EM.loadingFor = name;
  EM.loadPromise = p;
  return p;
}

function emCheck(box, colour, text, count, on, flip, guard) {
  const cb = el("input", { type: "checkbox", checked: on });
  cb.addEventListener("change", () => { flip(cb.checked); emShow(); touch(); });
  const d = el("span", { className: "dot" + (guard ? " guard" : "") });
  if (!guard) d.style.background = colour;
  box.append(el("label", {}, cb, d, el("span", { textContent: text }), el("span", { className: "n", textContent: String(count) })));
}

function emPlaceLine() {
  const box = $("em-place");
  box.replaceChildren();
  if (EM.sel.size) {
    const names = [...EM.sel].map(k => { const r = EM.kinds.find(x => x.kind === k); return r && r.name ? r.name : k; });
    box.append(el("div", { textContent: `Placing: ${names.join(", ")}. Click the floor to put one there, or press and drag to aim it; Ctrl+click adds kinds (one is picked at random each time); Esc stops.` }));
  }
  const hint = mvHint();
  if (hint) box.append(el("div", { textContent: hint }));
  mvPlaceOpt(box);
  cpButtons(box);
  if (EM.said) box.append(el("div", { className: EM.said.bad ? "warn" : "soft", textContent: EM.said.text }));
}

function emHelpShow() {
  const btn = $("em-help-btn"), box = $("em-help");
  if (!btn || !box) return;
  btn.classList.toggle("on", EM.helpOpen);
  box.hidden = !EM.helpOpen;
  if (!EM.helpOpen) { box.replaceChildren(); return; }
  box.replaceChildren(
    el("h4", { textContent: "Sources" }),
    el("ul", {},
      el("li", {},
        el("b", { textContent: "Reads from: " }),
        el("code", { textContent: "RomFS" }),
        el("span", { textContent: ", " }),
        el("code", { textContent: "<longshot_mod>/data/{enemy_kinds,enemy_placements,gates,goal-rules}.json" }),
        el("span", { textContent: ", " }),
        el("code", { textContent: "enemy_extras/*.tsv.zs" })
      ),
      el("li", {},
        el("b", { textContent: "Writes to: " }),
        el("code", { textContent: "<longshot_mod>/data/{enemy_placements,gates}.json" }),
        el("span", { textContent: " (+ Export to " }),
        el("code", { textContent: "ootrr/data/" }),
        el("span", { textContent: ")" })
      )
    )
  );
}

function emShow() {
  if ($("em-btn")) $("em-btn").className = EM.open ? "on" : "";
  if ($("em-panel")) $("em-panel").className = EM.open ? "open" : "";
  if (EM.open) {
    if ($("em-panel") && typeof gedMount === "function") gedMount($("em-panel"), { mode: "enemies" });
    else if (typeof gedRefresh === "function") gedRefresh();
  } else if ((typeof GED === "undefined" || GED.mode !== "silver") && typeof gedMount === "function") {
    gedMount(null);
  }
  emHelpShow();
  emRenderFillBar();
  if ($("em-place")) emPlaceLine();
  if ($("em-pal")) emPalette();
  const org = $("em-origins"), marks = $("em-marks");
  if (!org || !marks) return;
  org.replaceChildren(); marks.replaceChildren();
  if (EM.why) { org.append(el("div", { className: EM.why.startsWith("loading") ? "soft" : "warn", textContent: EM.why })); return; }
  if (!S.map) { org.append(el("div", { className: "soft", textContent: "pick a map" })); return; }
  const count = o => EM.rows.filter(r => emOrigin(r) === o).length;
  for (const o of emOrigins()) emCheck(org, emColour(o), o, count(o), !EM.off.has(o), on => { if (on) EM.off.delete(o); else EM.off.add(o); rebuild(); });
  emCheck(marks, EM_GUARD, "guards (ringed)", EM.rows.filter(emGuard).length, EM.guards, on => { EM.guards = on; if (S.look.boxes) rebuild(); }, true);
  if (EM.gwhy) marks.append(el("div", { className: "warn", textContent: EM.gwhy }));
  else emCheck(marks, EM_GATE, "gates (walls, zone, lines)", EM.gates.length, EM.gshow, on => { EM.gshow = on; }, false);
  org.append(el("div", { className: "soft", textContent: `${EM.rows.length} placements, ${EM.rows.filter(emShown).length} drawn` }));
}

function emZone(z) {
  const c = z.yaw ? Math.cos(z.yaw) : 1, s = z.yaw ? Math.sin(z.yaw) : 0, [cx, cy, cz] = z.center, [hw, hd] = z.half;
  return [[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]].map(([x, d]) => [cx + x * c + d * s, cy, cz - x * s + d * c]);
}
const emUp = (p, h) => [p[0], p[1] + h, p[2]];
function emAnchor(gt) {
  if (gt.zone) return [gt.zone.center[0], gt.zone.center[1] + gt.zone.height / 2, gt.zone.center[2]];
  const w = gt.walls && gt.walls[0];
  return w ? [(w[0][0] + w[1][0]) / 2, (w[0][1] + w[1][1]) / 2 + 2, (w[0][2] + w[1][2]) / 2] : null;
}
function emLine(F, g, a, b) {
  const p = project(F, a), q = project(F, b);
  if (!p || !q) return;
  g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(q[0], q[1]); g.stroke();
}
function emGateOn(gt) { return inCut((emAnchor(gt) || [0, 0, 0])[1]); }
function emSegDist(x, y, p, q) {
  const dx = q[0] - p[0], dy = q[1] - p[1], l = dx * dx + dy * dy;
  const t = l ? Math.max(0, Math.min(1, ((x - p[0]) * dx + (y - p[1]) * dy) / l)) : 0;
  return Math.hypot(x - p[0] - t * dx, y - p[1] - t * dy);
}
function emGateEdges(gt) {
  const out = [];
  for (const w of gt.walls || []) out.push([w[0], w[1]], [emUp(w[0], 3), emUp(w[1], 3)]);
  if (gt.zone) { const z = emZone(gt.zone), h = gt.zone.height; for (let i = 0; i < 4; i++) out.push([z[i], z[(i + 1) % 4]], [emUp(z[i], h), emUp(z[(i + 1) % 4], h)]); }
  return out;
}
function emGuards(gt) { return EM.rows.filter(r => r.gate === gt.id || (!r.draft && r.fill === undefined && emWatchHas(gt, r.id))); }

function drawGates(F, g) {
  const k = devicePixelRatio;
  for (const gt of EM.gates) {
    if (!emGateOn(gt)) continue;
    const held = !!gt.held, colour = held ? EM_HELD : EM_GATE, sel = EM.gsel === gt.id;
    g.setLineDash(held ? [8 * k, 6 * k] : []);
    g.strokeStyle = colour; g.lineWidth = (sel ? 4 : 2.5) * k;
    for (const w of gt.walls || []) {
      emLine(F, g, w[0], w[1]);
      g.lineWidth = 1 * k; emLine(F, g, emUp(w[0], 3), emUp(w[1], 3)); emLine(F, g, w[0], emUp(w[0], 3)); emLine(F, g, w[1], emUp(w[1], 3));
      g.lineWidth = (sel ? 4 : 2.5) * k;
    }
    if (gt.zone) {
      const z = emZone(gt.zone), h = gt.zone.height, pb = z.map(v => project(F, v)), pt = z.map(v => project(F, emUp(v, h)));
      g.lineWidth = (sel ? 3 : 1.5) * k;
      if (pt.every(Boolean)) {
        g.fillStyle = held ? "#8a8f9922" : "#c58bff22";
        g.beginPath(); pt.forEach((q, i) => i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])); g.closePath(); g.fill(); g.stroke();
      }
      if (pb.every(Boolean)) { g.lineWidth = 1 * k; g.beginPath(); pb.forEach((q, i) => i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])); g.closePath(); g.stroke(); }
      g.lineWidth = 1 * k;
      for (let i = 0; i < 4; i++) emLine(F, g, z[i], emUp(z[i], h));
    }
    g.setLineDash([6 * k, 5 * k]); g.lineWidth = 1.5 * k; g.strokeStyle = EM_GUARD;
    const a = emAnchor(gt);
    if (a && EM.open) for (const r of emGuards(gt)) if (emShown(r)) emLine(F, g, a, r.pos);
    g.setLineDash([]);
    const ap = a && project(F, a);
    if (ap) {
      g.fillStyle = colour; g.strokeStyle = "#000"; g.lineWidth = 1 * k;
      g.beginPath(); g.moveTo(ap[0], ap[1] - 8 * k); g.lineTo(ap[0] + 7 * k, ap[1]); g.lineTo(ap[0], ap[1] + 8 * k); g.lineTo(ap[0] - 7 * k, ap[1]); g.closePath(); g.fill(); g.stroke();
      g.font = `${11 * k}px system-ui, sans-serif`; g.textAlign = "left"; g.textBaseline = "middle"; g.fillStyle = "#fff"; g.strokeStyle = "#000"; g.lineWidth = 3 * k;
      const t = (held ? "held " : "") + gt.id.replace("extra/", "");
      g.strokeText(t, ap[0] + 11 * k, ap[1]); g.fillText(t, ap[0] + 11 * k, ap[1]);
    }
  }
  g.setLineDash([]);
}

function emPickGate(x, y) {
  const gatesOn = typeof gedGatesVisible === "function" ? gedGatesVisible() : (EM.open && EM.gshow && !!S.map && S.map.name === EM.name);
  if (!gatesOn) return null;
  const F = frame();
  let best = null, bd = 10 * devicePixelRatio;
  for (const gt of EM.gates) {
    if (!emGateOn(gt)) continue;
    const a = emAnchor(gt), ap = a && project(F, a);
    if (ap) { const d = Math.hypot(ap[0] - x, ap[1] - y); if (d < bd) { bd = d; best = gt; } }
    for (const [u, v] of emGateEdges(gt)) {
      const p = project(F, u), q = project(F, v); if (!p || !q) continue;
      const d = emSegDist(x, y, p, q);
      if (d < bd) { bd = d; best = gt; }
    }
  }
  return best;
}

function emOpens(o) {
  if (!o) return "nothing the logic names";
  const parts = [];
  if (o.locations && o.locations.length) parts.push("checks: " + o.locations.join(", "));
  if (o.exits && o.exits.length) parts.push("exits: " + o.exits.join(", "));
  if (o.entries && o.entries.length) parts.push("entries: " + o.entries.join(", "));
  return parts.length ? parts.join("; ") : "nothing the logic names";
}

function emHoverText(r) {
  if (!r) return "";
  const gids = emGuardOf(r);
  const tag = r.draft ? ", reshuffle preview" : r.fill !== undefined ? `, fill ${r.fill} preview` : "";
  return `Pointing at ${r.kind} (${emOrigin(r)}${gids.length ? ", guard of " + gids.join(", ") : ""}${tag})`;
}

function emGateInfo(gt) {
  const box = $("em-info");
  if (box) {
    box.replaceChildren();
    box.append(el("div", { textContent: `Gate ${gt.id.replace("extra/", "")}${gt.held ? " (held: not built yet)" : ""}`, style: "font-weight:600" }));
    if (typeof GED === "undefined" || GED.off || !GED.recs[gt.id]) {
      box.append(el("div", { textContent: "Place: " + (gt.name || "(no name in the gate record)") }));
    }
    box.append(el("div", { textContent: "Opens: " + emOpens(gt.opens) }));
    box.append(el("div", { textContent: `Guards: ${emGuards(gt).length}` }));
    const hv = el("div", { id: "em-gate-hover", className: "soft", textContent: emHoverText(EM.hover), style: EM.hover ? "margin-top:4px" : "display:none;margin-top:4px" });
    hv.dataset.gid = gt.id;
    box.append(hv);
  }
  if (typeof gedRefresh === "function") gedRefresh();
}

function drawEnemyDots(F, g) {
  if (!S.map) return;
  const gatesOn = typeof gedGatesVisible === "function" ? gedGatesVisible() : (EM.open && EM.gshow && S.map.name === EM.name);
  if (!EM.open && !gatesOn) return;
  if (EM.open && S.map.name !== EM.name) { emLoad(); return; }
  if (gatesOn) { drawGates(F, g); if (typeof gedDraw === "function") gedDraw(F, g); }
  if (!EM.open) return;
  const k = devicePixelRatio;
  for (const r of EM.rows) {
    if (!emShown(r)) continue;
    const p = project(F, r.pos);
    if (!p || p[0] < -20 || p[0] > F.w + 20 || p[1] < -20 || p[1] > F.h + 20) continue;
    const lit = EM.hi && r.kind === EM.hi;
    g.globalAlpha = EM.hi && !lit ? 0.18 : 1;
    g.fillStyle = emColour(emOrigin(r)); g.strokeStyle = "#000"; g.lineWidth = 1 * k;
    g.beginPath(); g.arc(p[0], p[1], 4.5 * k, 0, 7); g.fill(); g.stroke();
    if (emGuard(r)) { g.strokeStyle = EM_GUARD; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 8 * k, 0, 7); g.stroke(); }
    if (r.draft) { g.setLineDash([4 * k, 3 * k]); g.strokeStyle = "#3fd0ff"; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 8.5 * k, 0, 7); g.stroke(); g.setLineDash([]); }
    if (lit) { g.strokeStyle = EM_LIGHT; g.lineWidth = 2.5 * k; g.beginPath(); g.arc(p[0], p[1], 10 * k, 0, 7); g.stroke(); }
    g.globalAlpha = 1;
  }
  mvDraw(F, g);
  emDrawAim(F, g);
  if (EM.hover) {
    const p = project(F, EM.hover.pos);
    if (p) { g.strokeStyle = "#fff"; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 11 * k, 0, 7); g.stroke(); }
  }
}

function emPick(x, y) {
  if (!EM.open || !S.map || S.map.name !== EM.name) return null;
  const F = frame();
  let best = null, bd = (10 * devicePixelRatio) ** 2;
  for (const r of EM.rows) {
    if (!emShown(r)) continue;
    const p = project(F, r.pos); if (!p) continue;
    const d = (p[0] - x) ** 2 + (p[1] - y) ** 2;
    if (d < bd) { bd = d; best = r; }
  }
  return best;
}

function emInfo() {
  const box = $("em-info");
  if (!EM.open) {
    if (box) box.textContent = "";
    if (typeof gedRefresh === "function") gedRefresh();
    return;
  }
  const r = EM.hover || mvOne();
  const gates = typeof gedAllGates === "function" ? gedAllGates() : EM.gates;
  if (!mvOne() && EM.gsel) { const gt = gates.find(x => x.id === EM.gsel); if (gt) { emGateInfo(gt); return; } }
  if (box) {
    const gids = r ? emGuardOf(r) : [];
    const tag = r ? (r.draft ? ", reshuffle preview" : r.fill !== undefined ? `, fill ${r.fill} preview` : "") : "";
    box.textContent = r ? `${r.kind} (${emOrigin(r)}${gids.length ? ", guard of " + gids.join(", ") : ""}${tag}) age ${r.age}, room ${r.room}, at ${r.pos.map(v => v.toFixed(1)).join(", ")}${r.behavior ? ", behaviour " + r.behavior : ""}` : "";
    mvControls(box);
  }
  if (typeof gedRefresh === "function") gedRefresh();
}

const EM_KEEP = ["id", "hash", "origin", "gate", "kind", "pos", "rot_y", "age", "room", "scope", "always", "behavior"];
const emRec = r => Object.fromEntries(EM_KEEP.filter(k => k in r).map(k => [k, r[k]]));
const emPlacing = () => EM.open && EM.sel.size > 0 && !!S.map && S.map.name === EM.name && !EM.why;
function emSay(text, bad) { EM.said = text ? { text, bad: !!bad } : null; emPlaceLine(); }

function emReshuffleRow(box) {
  const goal = EM.goalFor === EM.name ? EM.goal : null;
  const n = el("input", { id: "em-target", type: "number", min: "0", step: "1", value: EM.target !== "" ? EM.target : goal === null ? "" : String(10 * goal), placeholder: "10 x in goal", style: "width:6em", title: goal === null ? "How many enemies this map and age should hold in all. Empty: 10 x its vanilla enemies in the goal." : `How many enemies this map and age should hold in all. ${goal} of its vanilla enemies are in the goal, so the default is ${10 * goal}. Not saved.` });
  n.addEventListener("input", () => { EM.target = n.value; });
  const b = el("button", { id: "em-reshuffle-btn", textContent: "Reshuffle random", disabled: EM.busy || UNDO.busy, title: "Preview fresh random generated enemies for this map and age (read-only preview, does not write enemy_placements.json)." });
  b.addEventListener("click", emReshuffle);
  const row = el("div", { id: "em-reshuffle", style: "margin:4px 0 6px" }, b, el("span", { className: "soft", textContent: " target " }), n);
  if (EM.previewRows.length || EM.previewDrop.size) {
    const clr = el("button", { id: "em-clear-preview-btn", textContent: "Clear preview", style: "margin-left:6px" });
    clr.addEventListener("click", () => { EM.previewRows = []; EM.previewDrop = new Set(); emSyncRows(); mvClear(); if (EM.hover && EM.hover.draft) EM.hover = null; emSay(""); emShow(); touch(); });
    row.append(clr);
  }
  box.append(row);
}

async function emGoalLoad(name) {
  try {
    const j = await get("/api/enemies/goal?map=" + encodeURIComponent(name));
    if (EM.name !== name) return;
    EM.goal = j.in_goal === undefined ? null : j.in_goal; EM.goalFor = name; emPalette();
  } catch (e) { if (EM.name === name) { EM.goal = null; EM.goalFor = name; } }
}

async function emReshuffle() {
  if (EM.busy || UNDO.busy || !S.map) return;
  const name = S.map.name, seq = EM.seq, t = ($("em-target") || {}).value;
  const body = { map: name };
  if (t !== undefined && String(t).trim() !== "") body.target = Number(t);
  EM.busy = true; emSay(`Previewing reshuffle for ${name}...`); emPalette();
  try {
    const plan = await post("/api/enemies/reshuffle", body);
    if (seq !== EM.seq || EM.name !== name) return;
    const ops = (plan.batch && Array.isArray(plan.batch.ops)) ? plan.batch.ops : [];
    EM.previewDrop = new Set(ops.filter(o => o.op === "delete" && o.id).map(o => o.id));
    EM.previewRows = ops.filter(o => o.op === "add" && o.record).map(o => ({ ...emRec(o.record), origin: "preview", id: `preview:${o.record.id}`, draft: true }));
    mvClear();
    if (EM.hover && (EM.hover.draft || EM.previewDrop.has(EM.hover.id))) EM.hover = null;
    emSyncRows();
    const notes = plan.notes.length ? ` ${plan.notes.join(". ")}.` : "";
    emSay(`${plan.line}.${notes} Preview only (not saved to enemy_placements.json).`, plan.placed < plan.random);
  } catch (e) {
    if (seq === EM.seq && EM.name === name) emSay(`Preview failed: ${e.message}`, true);
  } finally {
    EM.busy = false;
    emShow();
    touch();
  }
}

const emPickKind = () => { const ks = [...EM.sel]; return ks[Math.floor(Math.random() * ks.length)]; };

async function emPlace(x, y, aim) {
  if (EM.busy) return;
  const h = aim ? aim.h : pickHit(x, y);
  if (!h) { emSay("No floor under that click (the Collision layer must be on).", true); return; }
  const kind = aim ? aim.kind : emPickKind(), name = S.map.name, body = { map: name, kind, pos: h.at, normal: h.normal };
  const turned = aim && aim.yaw !== null;
  if (turned) body.rot_y = Math.round(aim.yaw * 1000) / 1000;
  EM.busy = true; emSay(`Placing ${kind}...`);
  try {
    const j = await post("/api/enemies/place", body);
    if (EM.name === name) { EM.baseRows.push(emRec(j.record)); emSyncRows(); }
    undoPush(`placed ${kind}`, [{ kind: "placement", map: undoBase(name), id: j.record.id, before: null, after: j.record, rev: j.rev }]);
    const kept = turned && Math.abs(j.record.rot_y - body.rot_y) > 0.002;
    emSay(`Placed ${kind}, room ${j.record.room === null ? "none" : j.record.room}, at ${j.record.pos.map(v => v.toFixed(1)).join(", ")}.` + (kept ? " It faces out of the wall: a wall kind takes its facing from the wall, so the drag did not turn it." : "") + (j.warning ? " " + j.warning : ""), !!j.warning);
    emShow(); touch();
  } catch (e) { emSay(e.message, true); }
  EM.busy = false;
}

document.addEventListener("keydown", e => {
  if (e.key !== "Escape" || !EM.open || !(EM.sel.size || EM.hi) || /^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "")) return;
  if (EM.sel.size) { EM.sel = new Set(); EM.said = null; emShow(); }
  else { EM.hi = ""; emShow(); touch(); }
});

let emDown = null, emAim = null;
const emXY = e => { const b = $("gl").getBoundingClientRect(); return [(e.clientX - b.left) * $("gl").width / b.width, (e.clientY - b.top) * $("gl").height / b.height]; };
function emYaw(a, e) {
  const g = pickHit(...emXY(e));
  if (g && Math.hypot(g.at[0] - a.h.at[0], g.at[2] - a.h.at[2]) > 0.05) return Math.atan2(g.at[0] - a.h.at[0], g.at[2] - a.h.at[2]);
  const dx = e.clientX - a.x0, dy = e.clientY - a.y0, r = rightv(), f = fwd(), fl = Math.hypot(f[0], f[2]) || 1;
  return Math.atan2(r[0] * dx - f[0] / fl * dy, r[2] * dx - f[2] / fl * dy);
}
function emDrawAim(F, g) {
  if (!emAim || emAim.yaw === null) return;
  const k = devicePixelRatio, a = emAim.h.at, s = Math.sin(emAim.yaw), c = Math.cos(emAim.yaw);
  const at = d => [a[0] + s * d, a[1] + 0.3, a[2] + c * d], p = project(F, [a[0], a[1] + 0.3, a[2]]), q = project(F, at(3));
  if (!p || !q) return;
  g.strokeStyle = "#fff"; g.lineWidth = 3 * k; g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(q[0], q[1]); g.stroke();
  const l = project(F, [at(2.3)[0] - c * 0.5, a[1] + 0.3, at(2.3)[2] + s * 0.5]), r = project(F, [at(2.3)[0] + c * 0.5, a[1] + 0.3, at(2.3)[2] - s * 0.5]);
  if (l && r) { g.beginPath(); g.moveTo(l[0], l[1]); g.lineTo(q[0], q[1]); g.lineTo(r[0], r[1]); g.stroke(); }
}
$("gl").addEventListener("pointerdown", e => {
  if (e.button !== 0 || e.shiftKey || !EM.open || EM.busy || !emPlacing()) return;
  const h = pickHit(...emXY(e));
  if (!h) return;
  e.stopImmediatePropagation(); e.preventDefault(); emDown = null; $("gl").focus();
  try { $("gl").setPointerCapture(e.pointerId); } catch {}
  emAim = { h, kind: emPickKind(), x0: e.clientX, y0: e.clientY, yaw: null };
}, true);
$("gl").addEventListener("pointermove", e => {
  if (!emAim) return;
  e.stopImmediatePropagation();
  if (emAim.yaw === null && Math.abs(e.clientX - emAim.x0) + Math.abs(e.clientY - emAim.y0) < 4) return;
  emAim.yaw = emYaw(emAim, e); touch();
}, true);
$("gl").addEventListener("pointerup", e => {
  const a = emAim; if (!a) return;
  emAim = null; e.stopImmediatePropagation();
  if (a.yaw !== null) a.yaw = emYaw(a, e);
  emPlace(0, 0, a); touch();
}, true);
$("gl").addEventListener("pointercancel", () => { if (emAim) { emAim = null; touch(); } }, true);
$("gl").addEventListener("pointerdown", e => { emDown = [e.clientX, e.clientY, e.button]; });
$("gl").addEventListener("pointerup", e => {
  const gatesOn = typeof gedGatesVisible === "function" ? gedGatesVisible() : (EM.open && EM.gshow && !!S.map && S.map.name === EM.name);
  if ((!EM.open && !gatesOn) || !emDown || emDown[2] !== 0 || Math.abs(e.clientX - emDown[0]) + Math.abs(e.clientY - emDown[1]) >= 4) return;
  const b = $("gl").getBoundingClientRect(), x = (e.clientX - b.left) * $("gl").width / b.width, y = (e.clientY - b.top) * $("gl").height / b.height;
  if (EM.open && emPlacing()) { emPlace(x, y); return; }
  if (EM.open && emPick(x, y)) return;
  if (!EM.open && typeof SV !== "undefined" && SV.open && (SV.switchMode || (typeof svPickMarker === "function" && svPickMarker(x, y)))) return;
  if (EM.open && !e.shiftKey && typeof mvClear === "function") mvClear();
  const gt = emPickGate(x, y);
  EM.gsel = gt ? gt.id : ""; emInfo(); touch();
});
$("em-btn").addEventListener("click", () => {
  if (!EM.open) {
    if (typeof svClose === "function") svClose();
    gsClose();
  }
  EM.open = !EM.open;
  EM.hover = null;
  if (!EM.open) {
    if (typeof gedCancelTools === "function") gedCancelTools();
    EM.sel = new Set();
    EM.said = null;
    mvClear();
    emAim = null;
  }
  emInfo(); emShow(); emLoad();
  if (EM.open) { emLoadKinds(); if (!EM.fillsLoaded) emLoadFills(); }
  if (S.look.boxes) rebuild();
  touch();
});
if ($("em-help-btn")) $("em-help-btn").addEventListener("click", () => { EM.helpOpen = !EM.helpOpen; emHelpShow(); });
if ($("em-fill")) $("em-fill").addEventListener("change", e => emFillSelect(e.target.value));
async function emExport() {
  const btn = $("em-export-btn"), out = $("em-export-out"), st = $("em-export-state");
  btn.disabled = true; st.textContent = "running..."; out.textContent = "";
  try {
    const j = await post("/api/enemies/export", {});
    const part = (n, s) => `${n} (exit ${s.code === null ? "none" : s.code})\n${s.lines.join("\n")}\n`;
    out.textContent = `target ${j.target}\n\n${part("Export", j.export)}\n${part("Checker", j.check)}`;
    st.textContent = j.export.code === 0 && j.check.code === 0 ? "done" : "finished with errors, see below";
  } catch (e) {
    out.textContent = e.message; st.textContent = "not run";
  }
  btn.disabled = false;
}
$("em-export-btn").addEventListener("click", emExport);
$("gl").addEventListener("pointermove", e => {
  if (!EM.open) return;
  const b = $("gl").getBoundingClientRect(), r = emPick((e.clientX - b.left) * $("gl").width / b.width, (e.clientY - b.top) * $("gl").height / b.height);
  if (r !== EM.hover) {
    EM.hover = r;
    const hv = $("em-gate-hover");
    if (!mvOne() && EM.gsel && hv && hv.dataset.gid === EM.gsel) {
      hv.textContent = emHoverText(r);
      hv.style.display = r ? "" : "none";
    } else emInfo();
    touch();
  }
});
async function openMapGate(mapName, gateId) {
  const dt = typeof DevTools !== "undefined" ? DevTools : (typeof window !== "undefined" ? window.DevTools : null);
  if (dt && typeof dt.switchTab === "function") dt.switchTab("map", { push: true });
  if (mapName) {
    const maps = typeof S !== "undefined" && S && Array.isArray(S.maps) ? S.maps : [];
    const target = maps.find(m => m.name === mapName)
      || maps.find(m => m.area === mapName)
      || maps.find(m => m.name.replace(/_(Adult|Child).*$/, "") === mapName);
    const want = target ? target.name : mapName;
    const cur = typeof S !== "undefined" && S && S.map ? S.map : null;
    const already = cur && (cur.name === want || cur.name === mapName || cur.area === mapName || (!target && cur.name.replace(/_(Adult|Child).*$/, "") === mapName));
    if (!already) {
      if (typeof loadMap === "function") await loadMap(want);
      else if (typeof openMap === "function") await openMap(want, undefined, true);
      else if (typeof window !== "undefined" && window.mapview && typeof window.mapview.openMap === "function") await window.mapview.openMap(want, undefined, true);
    }
  }
  if (typeof svClose === "function") svClose();
  if (typeof gsClose === "function") gsClose();
  EM.open = true;
  EM.gshow = true;
  EM.hover = null;
  if (typeof mvClear === "function") mvClear();
  await emLoad();
  if (!EM.kinds.length) emLoadKinds();
  if (!EM.fillsLoaded) emLoadFills();
  EM.gsel = gateId || "";
  emShow();
  emInfo();
  if (typeof gedRefresh === "function") gedRefresh();
  if (typeof touch === "function") touch();
}
if (typeof window !== "undefined") window.openMapGate = openMapGate;
