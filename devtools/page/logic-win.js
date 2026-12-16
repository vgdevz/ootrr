"use strict";
const LW_PILLS = [
  ["Age and time", ["is_child", "is_adult", "can_get_night_gs"]],
  ["Reach", ["can_use(Boomerang)", "can_use(Hookshot)", "can_use(Longshot)", "can_use_projectile", "can_use(Bow)", "can_use(Slingshot)", "can_use(Scarecrow)"]],
  ["Break and burn", ["can_blast_or_smash", "Bombs", "can_use(Megaton_Hammer)", "has_fire_source", "can_use(Dins_Fire)", "can_break_crate", "can_bonk"]],
  ["Boots, lens and tunics", ["can_use(Hover_Boots)", "can_use(Iron_Boots)", "can_use(Lens_of_Truth)", "can_use(Zora_Tunic)", "can_use(Goron_Tunic)"]],
  ["Songs", ["can_play(Song_of_Time)", "can_play(Zeldas_Lullaby)", "can_play(Song_of_Storms)"]],
  ["Other", ["can_plant_bean", "can_plant_bugs", "Progressive_Strength_Upgrade", "has_bottle", "armed_any"]]
];
const LW_PRESETS = [
  ["Boomerang / Hookshot", ["can_use(Boomerang)", "can_use(Hookshot)"]],
  ["Explosives / Hammer", ["can_blast_or_smash"]],
  ["Night", ["can_get_night_gs"]],
  ["Hover / Hookshot", ["can_use(Hover_Boots)", "can_use(Hookshot)"]],
  ["Fire", ["has_fire_source"]],
  ["Crate", ["can_break_crate"]],
  ["Tree", ["can_bonk"]]
];
const LW_KIND_LABEL = { gs_pool: "GS pool spot", location: "location", remake: "remake check" };
const LW_CUSTOM = "__custom__";
const LW = { open: false, min: false, want: null, pending: null, t: null, why: "", busy: false, loading: false, seq: 0,
  rows: [], raw: "True", cnf: true, region: "", said: null, custom: -1, pool: null, poolBusy: false, drag: null };

const lwNorm = t => String(t || "").trim().replace(/\s+/g, " ");
const lwSame = (a, b) => !!a && !!b && a.kind === b.kind && a.id === b.id;

function lwTokens(text) {
  const out = [], re = /'[^']*'|"[^"]*"|[()]|[^\s()'"]+/g;
  let m;
  while ((m = re.exec(text)) !== null) out.push({ v: m[0], s: m.index, e: m.index + m[0].length });
  return out;
}

function lwSplit(text, word) {
  const toks = lwTokens(text), parts = [];
  let depth = 0, from = 0;
  for (const t of toks) {
    if (t.v === "(") depth++;
    else if (t.v === ")") depth--;
    else if (depth === 0 && t.v === word) { parts.push(text.slice(from, t.s).trim()); from = t.e; }
    if (depth < 0) return null;
  }
  if (depth !== 0) return null;
  parts.push(text.slice(from).trim());
  return parts.some(p => !p) ? null : parts;
}

function lwUnwrap(text) {
  const t = text.trim();
  if (!t.startsWith("(") || !t.endsWith(")")) return t;
  const toks = lwTokens(t);
  let depth = 0;
  for (let i = 0; i < toks.length; i++) {
    if (toks[i].v === "(") depth++;
    else if (toks[i].v === ")") depth--;
    if (depth === 0 && i < toks.length - 1) return t;
  }
  return t.slice(1, -1).trim();
}

function lwAtomOk(text) {
  const a = lwSplit(text, "and"), o = lwSplit(text, "or");
  return !!a && !!o && a.length === 1 && o.length === 1;
}

function lwParse(text) {
  const t = lwNorm(text);
  if (!t || t === "True") return [];
  const ors = lwSplit(t, "or");
  if (!ors) return null;
  if (ors.length > 1) return ors.every(lwAtomOk) ? [ors] : null;
  const ands = lwSplit(t, "and");
  if (!ands) return null;
  const rows = [];
  for (const term of ands) {
    const inner = lwUnwrap(term);
    const parts = inner !== term ? lwSplit(inner, "or") : [term];
    if (!parts) return null;
    if (parts.length > 1) { if (!parts.every(lwAtomOk)) return null; rows.push(parts); }
    else rows.push([term]);
  }
  return rows;
}

function lwGen(rows) {
  const live = rows.filter(r => r.length);
  return live.map(r => r.length > 1 ? `(${r.join(" or ")})` : r[0]).join(" and ") || "True";
}

function lwDirty() {
  return !!LW.t && (lwNorm(LW.raw) !== lwNorm(LW.t.rule) || LW.region !== LW.t.region);
}

function lwRuleOf(id) {
  if (!LW.pool) return null;
  const r = LW.pool.get(id);
  return r ? r.rule : "True";
}

async function lwPoolLoad() {
  if (LW.poolBusy) return;
  LW.poolBusy = true;
  try {
    const j = await get("/api/logic-win/pool");
    LW.pool = new Map((j.rules || []).map(r => [r.id, r]));
  } catch (e) {
    LW.pool = null;
  }
  LW.poolBusy = false;
  if (typeof gsShow === "function") gsShow();
}

function lwSelect(target) {
  if (!target || !target.id) return;
  if (LW.t && lwSame(target, LW.t) && !LW.loading) {
    if (Array.isArray(target.room_regions)) {
      LW.t.room_regions = target.room_regions.slice();
      if (LW.want && lwSame(target, LW.want)) LW.want.room_regions = target.room_regions.slice();
    }
    LW.pending = null; lwShow(); return;
  }
  if (lwDirty()) { LW.pending = target; lwShow(); return; }
  LW.want = target; LW.pending = null;
  if (LW.open) lwLoad(); else lwShow();
}

function lwOpenFor(target) {
  LW.open = true; LW.min = false;
  if (target && lwSame(target, LW.t) && !LW.loading) {
    if (Array.isArray(target.room_regions)) {
      LW.t.room_regions = target.room_regions.slice();
      if (LW.want && lwSame(target, LW.want)) LW.want.room_regions = target.room_regions.slice();
    }
    LW.pending = null; lwShow(); return;
  }
  if (lwDirty() && target) { LW.pending = target; lwShow(); return; }
  LW.want = target; LW.pending = null;
  lwLoad();
}

function lwToggle() {
  LW.open = !LW.open;
  if (LW.open) { LW.min = false; if (LW.want && !lwSame(LW.want, LW.t)) { lwLoad(); return; } }
  lwShow();
}

async function lwLoad() {
  const want = LW.want; if (!want) { lwShow(); return; }
  const seq = ++LW.seq;
  LW.loading = true; LW.why = ""; LW.said = null; lwShow();
  const q = new URLSearchParams({ kind: want.kind === "remake" ? "location" : want.kind, id: want.id });
  if (want.region) q.set("region", want.region);
  try {
    const j = await get("/api/logic-win/target?" + q.toString());
    if (seq !== LW.seq) return;
    LW.t = Object.assign(j, { label: want.label || j.id }, Array.isArray(want.room_regions) ? { room_regions: want.room_regions.slice() } : {});
    lwReset();
  } catch (e) {
    if (seq !== LW.seq) return;
    LW.t = null; LW.why = `${want.label || want.id}: ${e.message}`;
  }
  LW.loading = false;
  lwShow();
}

function lwReset() {
  LW.raw = LW.t ? LW.t.rule : "True";
  LW.region = LW.t ? LW.t.region : "";
  const rows = lwParse(LW.raw);
  LW.cnf = rows !== null; LW.rows = rows || []; LW.custom = -1;
}

function lwSetRows(rows) {
  LW.rows = rows; LW.cnf = true; LW.raw = lwGen(rows); LW.said = null;
  lwShow();
}

function lwAddAtom(i, atom) {
  const a = lwNorm(atom); if (!a) return;
  const rows = LW.rows.map(r => r.slice());
  while (rows.length <= i) rows.push([]);
  if (!rows[i].includes(a)) rows[i].push(a);
  LW.custom = -1;
  lwSetRows(rows);
}

function lwPreset(atoms) {
  const rows = LW.rows.map(r => r.slice());
  if (rows.some(r => r.length === atoms.length && atoms.every(a => r.includes(a)))) { LW.said = { text: "That row is already there.", bad: false }; lwShow(); return; }
  const empty = rows.findIndex(r => !r.length);
  if (empty >= 0) rows[empty] = atoms.slice(); else rows.push(atoms.slice());
  lwSetRows(rows);
}

function lwSwitch() {
  const t = LW.pending; LW.pending = null;
  LW.t = null; LW.want = t;
  lwLoad();
}

async function lwSave() {
  if (!LW.t || LW.busy) return;
  const rule = lwNorm(LW.raw) || "True";
  if (!LW.region) { LW.said = { text: "Pick a region first.", bad: true }; lwShow(); return; }
  LW.busy = true; LW.said = { text: "Saving...", bad: false }; lwShow();
  const t = LW.t;
  try {
    const r = await post("/api/logic-win/save", { kind: t.kind, id: t.id, region: LW.region, rule, old_region: t.region || "" });
    if (LW.t === t) {
      t.rule = r.rule; t.region = r.region; t.world_file = r.file; t.found = true;
      lwReset();
      const moved = (r.moved_from || []).length ? ` (moved from ${r.moved_from.join(", ")})` : "";
      LW.said = { text: `Saved to ${r.file}${moved}.`, bad: false };
    }
    toast(`Saved ${t.label || t.id} to ${r.file}`);
    if (typeof window !== "undefined" && window.LogicEditor && typeof window.LogicEditor.onLogicWinSaved === "function") {
      window.LogicEditor.onLogicWinSaved(r);
    }
    if (t.kind === "gs_pool") {
      if (LW.pool) LW.pool.set(t.id, { id: t.id, region: r.region, rule: r.rule, file: r.file });
      if (typeof gsRuleSaved === "function") gsRuleSaved(t.id, r.region);
    }
  } catch (e) {
    LW.said = { text: "Not saved: " + e.message, bad: true };
  }
  LW.busy = false;
  lwShow();
}

function lwRegionSelect() {
  const sel = el("select", { className: "lw-region", title: "The OoTR region this check is in (from data/logic/World)" });
  const regions = (LW.t && LW.t.regions) || [];
  const rawCands = (LW.t && Array.isArray(LW.t.room_regions) && LW.t.room_regions.length)
    ? LW.t.room_regions
    : (LW.want && Array.isArray(LW.want.room_regions) ? LW.want.room_regions : []);
  const cands = [];
  for (const c of rawCands) {
    if (typeof c === "string" && c.trim() && !cands.includes(c)) cands.push(c);
  }
  if (!regions.some(r => r.region === LW.region) && !cands.includes(LW.region)) {
    sel.append(el("option", { value: LW.region, textContent: LW.region ? `${LW.region} (not in World)` : "pick a region" }));
  }
  if (cands.length) {
    const cg = el("optgroup", { label: "Room candidates" });
    for (const c of cands) cg.append(el("option", { value: c, textContent: c }));
    sel.append(cg);
  }
  let group = null, file = "";
  for (const r of regions) {
    if (r.file !== file) { file = r.file; group = el("optgroup", { label: file.replace(/\.json$/, "") }); sel.append(group); }
    group.append(el("option", { value: r.region, textContent: r.region }));
  }
  sel.value = LW.region;
  sel.addEventListener("change", () => { LW.region = sel.value; LW.said = null; lwShow(); });
  return sel;
}

function lwPicker(i) {
  if (LW.custom === i) {
    const inp = el("input", { type: "text", className: "lw-custom", placeholder: "any OoTR condition, Enter adds" });
    inp.addEventListener("keydown", e => {
      if (e.key === "Enter" && !e.ctrlKey && !e.metaKey) { e.preventDefault(); lwAddAtom(i, inp.value); }
      else if (e.key === "Escape") { e.stopPropagation(); LW.custom = -1; lwShow(); }
    });
    setTimeout(() => inp.focus(), 0);
    return inp;
  }
  const sel = el("select", { className: "lw-pick", title: "Add a condition to this row (any one of the row is enough)" });
  sel.append(el("option", { value: "", textContent: (LW.rows[i] || []).length ? "+ or..." : "+ condition..." }));
  for (const [cat, list] of LW_PILLS) sel.append(el("optgroup", { label: cat }, ...list.map(p => el("option", { value: p, textContent: p }))));
  sel.append(el("option", { value: LW_CUSTOM, textContent: "Other (type it)..." }));
  sel.addEventListener("change", () => {
    if (sel.value === LW_CUSTOM) { LW.custom = i; lwShow(); }
    else if (sel.value) lwAddAtom(i, sel.value);
  });
  return sel;
}

function lwRowsBox() {
  const box = el("div", { className: "lw-rows", id: "lw-rows" });
  if (!LW.cnf) {
    box.append(el("div", { className: "warn", textContent: "This rule is not a plain AND of ORs, so edit it as text below." }));
    return box;
  }
  if (!LW.rows.length) box.append(el("div", { className: "soft", textContent: "No requirement (True). Add a preset or an AND row." }));
  LW.rows.forEach((row, i) => {
    if (i > 0) box.append(el("div", { className: "lw-and", textContent: "AND" }));
    const line = el("div", { className: "lw-row" });
    row.forEach((atom, k) => {
      if (k > 0) line.append(el("span", { className: "lw-or", textContent: "or" }));
      const x = el("button", { className: "lw-x", textContent: "×", title: "Remove this condition" });
      x.addEventListener("click", () => { const rows = LW.rows.map(r => r.slice()); rows[i].splice(k, 1); lwSetRows(rows); });
      line.append(el("span", { className: "lw-pill", title: atom }, el("span", { textContent: atom }), x));
    });
    line.append(lwPicker(i));
    const rm = el("button", { className: "lw-rm", textContent: "×", title: "Remove this AND row" });
    rm.addEventListener("click", () => { const rows = LW.rows.map(r => r.slice()); rows.splice(i, 1); LW.custom = -1; lwSetRows(rows); });
    line.append(rm);
    box.append(line);
  });
  return box;
}

function lwRawInput(e) {
  LW.raw = e.target.value; LW.said = null;
  const rows = lwParse(LW.raw);
  LW.cnf = rows !== null;
  if (rows) LW.rows = rows;
  const old = $("lw-rows"); if (old) old.replaceWith(lwRowsBox());
  const sv = $("lw-save"); if (sv) { sv.disabled = LW.busy || !lwDirty(); sv.textContent = lwDirty() ? "Save Rule *" : "Save Rule"; }
}

function lwBody(box) {
  if (LW.pending) {
    const sw = el("button", { textContent: "Switch (drop changes)" }); sw.addEventListener("click", lwSwitch);
    const keep = el("button", { textContent: "Keep editing" }); keep.addEventListener("click", () => { LW.pending = null; lwShow(); });
    box.append(el("div", { className: "lw-pending" }, el("span", { textContent: `${LW.pending.label || LW.pending.id} is selected, but this rule has unsaved changes.` }), sw, keep));
  }
  if (LW.loading) { box.append(el("div", { className: "soft", textContent: "Reading its logic..." })); return; }
  if (LW.why) { box.append(el("div", { className: "warn", textContent: LW.why })); return; }
  if (!LW.t) { box.append(el("div", { className: "soft", textContent: "Click a custom Skulltula spot, a vanilla Skulltula, a pot, a chest or any check on the map to edit its logic here." })); return; }
  const t = LW.t;
  const where = t.world_file ? t.world_file : "no World file yet";
  box.append(el("div", { className: "lw-target" }, el("span", { className: "lw-kind", textContent: LW_KIND_LABEL[t.kind] || t.kind }), el("b", { textContent: t.label || t.id, title: t.id }), el("span", { className: "soft", textContent: where + (t.found ? "" : " (new rule)") })));
  box.append(el("div", { className: "row lw-regionrow" }, el("span", { className: "soft", textContent: "Region" }), lwRegionSelect()));
  if ((t.also_in || []).length) box.append(el("div", { className: "soft", textContent: `Also listed in ${t.also_in.join(", ")}: each region keeps its own rule, and this one edits ${t.region} only.` }));
  const pre = el("div", { className: "lw-presets" });
  for (const [label, atoms] of LW_PRESETS) {
    const b = el("button", { className: "dt-chip", textContent: label, title: "Adds the row: " + atoms.join(" or "), disabled: !LW.cnf });
    b.addEventListener("click", () => lwPreset(atoms));
    pre.append(b);
  }
  box.append(pre);
  box.append(lwRowsBox());
  const add = el("button", { textContent: "+ AND row", disabled: !LW.cnf, title: "Add another requirement: every row is needed" });
  add.addEventListener("click", () => { const rows = LW.rows.map(r => r.slice()); rows.push([]); lwSetRows(rows); });
  const clr = el("button", { textContent: "Clear (True)", title: "No requirement at all" });
  clr.addEventListener("click", () => { LW.custom = -1; lwSetRows([]); });
  box.append(el("div", { className: "row lw-tools" }, add, clr));
  const raw = el("textarea", { className: "lw-raw", id: "lw-raw", spellcheck: false, rows: 3, value: LW.raw, title: "The OoTR logic expression. Edit it directly for rare rules; an AND of ORs comes back as rows." });
  raw.addEventListener("input", lwRawInput);
  box.append(raw);
  const dirty = lwDirty();
  const save = el("button", { id: "lw-save", className: "on", textContent: dirty ? "Save Rule *" : "Save Rule", disabled: LW.busy || !dirty, title: "Save the rule and region (Ctrl+Enter)" });
  save.addEventListener("click", lwSave);
  const rev = el("button", { textContent: "Revert", disabled: LW.busy || !dirty, title: "Drop the unsaved changes to this rule" });
  rev.addEventListener("click", () => { lwReset(); LW.said = null; lwShow(); });
  box.append(el("div", { className: "row lw-foot" }, save, rev));
  if (LW.said) box.append(el("div", { className: (LW.said.bad ? "warn" : "soft") + " lw-said", textContent: LW.said.text }));
}

function lwShow() {
  const btn = $("lw-btn"), win = $("logic-win");
  if (btn) {
    btn.classList.toggle("on", LW.open);
    btn.title = LW.want ? `Logic window: ${LW.want.label || LW.want.id}` : "Floating logic rules editor for whatever you select on the map";
  }
  if (!win) return;
  win.className = (LW.open ? "open" : "") + (LW.min ? " min" : "");
  if (!LW.open) return;
  const act = document.activeElement, rawFocus = !!act && act.id === "lw-raw";
  const caret = rawFocus ? [act.selectionStart, act.selectionEnd] : null;
  const keep = win.querySelector(".lw-body") ? win.querySelector(".lw-body").scrollTop : 0;
  win.replaceChildren();
  const minb = el("button", { className: "lw-hbtn", textContent: LW.min ? "▸" : "▾", title: LW.min ? "Expand" : "Collapse" });
  minb.addEventListener("click", () => { LW.min = !LW.min; lwShow(); });
  const close = el("button", { className: "lw-hbtn", textContent: "×", title: "Close (the Rules button opens it again)" });
  close.addEventListener("click", () => { LW.open = false; lwShow(); });
  const title = LW.t ? `Logic Rules · ${LW.t.label || LW.t.id}` : "Logic Rules";
  const head = el("div", { className: "lw-head", title: "Drag to move" }, el("b", { textContent: title + (lwDirty() ? " *" : "") }), minb, close);
  head.addEventListener("pointerdown", lwDragStart);
  win.append(head);
  if (LW.min) return;
  const body = el("div", { className: "lw-body" });
  lwBody(body);
  win.append(body);
  body.scrollTop = keep;
  if (caret) { const r = $("lw-raw"); if (r) { r.focus(); r.setSelectionRange(caret[0], caret[1]); } }
}

function lwDragStart(e) {
  if (e.button !== 0 || e.target.tagName === "BUTTON") return;
  const win = $("logic-win"), view = $("view");
  if (!win || !view) return;
  const w = win.getBoundingClientRect(), v = view.getBoundingClientRect();
  LW.drag = { dx: e.clientX - w.left, dy: e.clientY - w.top, v };
  e.preventDefault();
  try { e.currentTarget.setPointerCapture(e.pointerId); } catch { LW.drag.free = true; }
  e.currentTarget.addEventListener("pointermove", lwDragMove);
  e.currentTarget.addEventListener("pointerup", lwDragEnd, { once: true });
}

function lwDragMove(e) {
  const d = LW.drag, win = $("logic-win"); if (!d || !win) return;
  const x = Math.max(0, Math.min(e.clientX - d.v.left - d.dx, d.v.width - 120));
  const y = Math.max(0, Math.min(e.clientY - d.v.top - d.dy, d.v.height - 30));
  win.style.left = x + "px"; win.style.top = y + "px"; win.style.bottom = "auto";
}

function lwDragEnd(e) {
  LW.drag = null;
  e.currentTarget.removeEventListener("pointermove", lwDragMove);
}

if (typeof document !== "undefined") {
  document.addEventListener("keydown", e => {
    const win = $("logic-win");
    if (!LW.open || !win || !win.contains(e.target)) return;
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") { e.preventDefault(); lwSave(); }
  });
}
if (typeof $ === "function" && $("lw-btn")) $("lw-btn").addEventListener("click", lwToggle);
if (typeof $ === "function") lwShow();
if (typeof window !== "undefined") window.LogicWindow = { openFor: lwOpenFor, select: lwSelect };
