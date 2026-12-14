"use strict";
const P = { checks: [], byName: new Map(), seed: null, body: { preset: "" }, reached: null, held: new Map(), major: new Set() };
const button = (text, run) => { const b = el("button", { textContent: text }); b.addEventListener("click", () => { b.blur(); run(b); }); return b; };
const para = (text, className = "") => el("div", { textContent: text, className });

function showGame(info) {
  const box = $("game");
  if (HOSTED) { hostedGame(box, info); return; }

  const initGame = info.game_path || localStorage.getItem("game") || "";
  const initUpdate = info.update_path || localStorage.getItem("update") || "";
  const initMods = (info.mod_paths && info.mod_paths.length ? info.mod_paths.join(";") : "") || localStorage.getItem("mods") || "";
  const initModkit = info.modkit_path || localStorage.getItem("modkit") || "";
  const initData = info.data_dir || localStorage.getItem("data_dir") || "";

  const fields = {};
  const why = para(info.why || "", "warn");

  function makeField(cfg) {
    const inp = el("input", { type: "text", value: cfg.init, placeholder: cfg.placeholder || "" });
    const chk = el("span", { className: "set-chk", textContent: "" });
    const msg = el("div", { className: "soft" });
    const f = { cfg, inp, chk, msg, seq: 0 };
    fields[cfg.key] = f;

    const runVal = async () => {
      const seq = ++f.seq;
      const val = inp.value.trim();
      if (!val && cfg.optional && cfg.key !== "data_dir") {
        chk.textContent = "";
        msg.className = "soft";
        msg.textContent = "";
        return { ok: true, empty: true };
      }
      chk.textContent = "";
      msg.className = "soft";
      msg.textContent = "Checking...";
      try {
        const gVal = fields.game ? fields.game.inp.value.trim() : "";
        const uVal = fields.update ? fields.update.inp.value.trim() : "";
        const res = await validatePath(cfg.key, val, gVal, uVal);
        if (seq !== f.seq) return res;
        if (res.ok) {
          chk.textContent = (!res.empty || cfg.key === "data_dir") ? "✓" : "";
          chk.title = res.detail || "Valid";
          msg.className = res.empty ? "soft" : "set-okmsg";
          msg.textContent = res.detail || "";
        } else {
          chk.textContent = "";
          msg.className = "set-err";
          msg.textContent = res.error || "Invalid path.";
        }
        return res;
      } catch (e) {
        if (seq !== f.seq) return { ok: false };
        chk.textContent = "";
        msg.className = "set-err";
        msg.textContent = e.message || String(e);
        return { ok: false };
      }
    };
    f.validate = runVal;

    const pick = (label, title, isFile, append) => button(label, async () => {
      try {
        const start = append ? "" : inp.value.trim();
        const p = await pickPath(start, title, isFile);
        if (p) {
          inp.value = append && inp.value.trim() ? `${inp.value.trim()};${p}` : p;
          await runVal();
          if (cfg.key === "game" && fields.update && fields.update.inp.value.trim()) await fields.update.validate();
          if (cfg.key === "update" && fields.game && fields.game.inp.value.trim()) await fields.game.validate();
        }
      } catch (e) {
        msg.className = "set-err";
        msg.textContent = e.message || String(e);
      }
    });

    inp.addEventListener("change", () => {
      runVal();
      if (cfg.key === "game" && fields.update && fields.update.inp.value.trim()) fields.update.validate();
      if (cfg.key === "update" && fields.game && fields.game.inp.value.trim()) fields.game.validate();
    });

    const btns = [];
    if (cfg.pickFolder) btns.push(pick(cfg.append ? "Add folder..." : "Browse folder...", cfg.folderTitle || `Choose ${cfg.label}`, false, !!cfg.append));
    if (cfg.pickFile) btns.push(pick("Browse file...", cfg.fileTitle || `Choose ${cfg.label} file`, true, false));
    if (cfg.optional) btns.push(button("Clear", () => { inp.value = ""; runVal(); }));

    return el("div", { className: "set-field" },
      el("div", { className: "set-flabel", textContent: cfg.label }),
      el("div", { className: "set-fdesc", textContent: cfg.desc }),
      el("div", { className: "set-fexpect", textContent: "Looking for: " + cfg.expect }),
      el("div", { className: "set-inprow" }, inp, chk),
      el("div", { className: "row" }, ...btns),
      msg
    );
  }

  const sGame = makeField({
    key: "game", label: "Game source (romfs_dir)", init: initGame, optional: false,
    pickFolder: true, pickFile: true,
    folderTitle: "Choose extracted romfs folder", fileTitle: "Choose .nup or .nx game package",
    desc: "Base game files used for 3D maps, actors, graphs, flags, and base-game vanilla drop inspection.",
    expect: "Extracted romfs folder (containing Pack/ZsDic.pack.zs, Banc/, Phive/StaticCompoundBody/) or a .nup / .nx package."
  });
  const sUpdate = makeField({
    key: "update", label: "v1.1.1 Update (optional)", init: initUpdate, optional: true,
    pickFolder: true, pickFile: true,
    folderTitle: "Choose v1.1.1 update folder", fileTitle: "Choose v1.1.1 update .nup or .nx file",
    desc: "Optional separate v1.1.1 update layered over a v1.0.0 base game.",
    expect: "v1.1.1 update folder (containing romfs/, Banc/, or Pack/) or a .nup / .nx update package."
  });
  const sMods = makeField({
    key: "mods", label: "Mod overlay folder(s) (mod_dir, optional)", init: initMods, optional: true,
    pickFolder: true, append: true,
    folderTitle: "Choose a built mod folder",
    desc: "One or more built mod overlays (separated by ;) for live Map and Graph diff comparisons.",
    expect: "A built mod folder containing romfs/, a folder named romfs, or a folder with stage/<mod>/romfs."
  });
  const sModkit = makeField({
    key: "modkit", label: "Enemy Rando Modkit folder (modkit_dir, optional)", init: initModkit, optional: true,
    pickFolder: true,
    folderTitle: "Choose modkit folder",
    desc: "Optional Enemy Rando modkit metadata that enriches the Data tab (Enemy Kinds, Kill Tracker, Placements, and Gates & AiGroups).",
    expect: "Folder containing data/ with enemy_kinds.json, enemy_placements.json, gates.json, or goal-rules.json."
  });
  const sData = makeField({
    key: "data_dir", label: "Logic Editor data folder (ootrr_data_dir)", init: initData, optional: true,
    pickFolder: true,
    folderTitle: "Choose ootrr data/ folder",
    desc: "Explicit OOTRR data/ directory read and written by Logic Editor, Cross-Map Hashes, and Vanilla Drops (leave blank to use the repo default).",
    expect: "Folder containing locations.json, pots_catalog.json, pots_remake.json, free_remake.json, or rocks_catalog.json."
  });

  const applyAll = async () => {
    why.className = "soft";
    why.textContent = "Validating and opening...";
    try {
      const gVal = fields.game.inp.value.trim();
      const uVal = fields.update.inp.value.trim();
      const mVal = fields.mods.inp.value.trim();
      const mkVal = fields.modkit.inp.value.trim();
      const ddVal = fields.data_dir.inp.value.trim();
      const checks = await Promise.all([
        fields.game.validate(),
        fields.update.validate(),
        fields.mods.validate(),
        fields.modkit.validate(),
        fields.data_dir.validate()
      ]);
      if (checks.some(c => !c.ok)) {
        why.className = "set-err";
        why.textContent = "Fix the highlighted path error(s) above before applying.";
        return;
      }
      await openGame(gVal, uVal, mVal.split(";").map(m => m.trim()).filter(Boolean), mkVal, ddVal);
      localStorage.setItem("game", gVal);
      localStorage.setItem("update", uVal);
      localStorage.setItem("mods", mVal);
      localStorage.setItem("modkit", mkVal);
      localStorage.setItem("data_dir", ddVal);
      why.className = "set-okmsg";
      why.textContent = "Applied game, mod, modkit, and data paths.";
      if (window.DataStudio && window.DataStudio.reload) window.DataStudio.reload();
      if (window.LogicEditor && window.LogicEditor.reload) window.LogicEditor.reload();
      await begin();
    } catch (e) {
      why.className = "set-err";
      why.textContent = e.message || String(e);
    }
  };

  const applyExtraOnly = async () => {
    why.className = "soft";
    why.textContent = "Applying modkit and data paths...";
    try {
      const mkVal = fields.modkit.inp.value.trim();
      const ddVal = fields.data_dir.inp.value.trim();
      const [r1, r2] = await Promise.all([fields.modkit.validate(), fields.data_dir.validate()]);
      if (!r1.ok || !r2.ok) {
        why.className = "set-err";
        why.textContent = "Fix the modkit or data folder error(s) above before saving.";
        return;
      }
      await saveExtraPaths(mkVal, ddVal);
      localStorage.setItem("modkit", mkVal);
      localStorage.setItem("data_dir", ddVal);
      why.className = "set-okmsg";
      why.textContent = "Saved modkit_dir and ootrr_data_dir.";
      if (window.DataStudio && window.DataStudio.reload) window.DataStudio.reload();
      if (window.LogicEditor && window.LogicEditor.reload) window.LogicEditor.reload();
      if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.refreshMapActors) {
        await window.mapview.refreshMapActors();
      }
    } catch (e) {
      why.className = "set-err";
      why.textContent = e.message || String(e);
    }
  };

  box.replaceChildren(
    para(info.open ? `Currently open: ${info.game}` : "Configure game files, optional overlays/modkit, and the Logic Editor data/ folder.", "soft"),
    sGame, sUpdate, sMods, sModkit, sData,
    el("div", { className: "row" }, button("Open / Apply All", applyAll), button("Apply Modkit & Data Only", applyExtraOnly)),
    why
  );

  if (initGame) fields.game.validate();
  if (initUpdate) fields.update.validate();
  if (initMods) fields.mods.validate();
  if (initModkit) fields.modkit.validate();
  fields.data_dir.validate();
}

const mapsOf = c => c.maps.filter(m => S.maps.some(x => x.name === m));
function showFound() {
  const q = $("checkq").value.trim().toLowerCase(), words = q.split(/\s+/).filter(Boolean);
  if (!words.length) { $("found").replaceChildren(); return; }
  const hit = P.checks.filter(c => c.h.includes(q) || words.every(w => (c.n + " " + c.area + " " + c.more.join(" ") + " " + placedItem(c.n)).toLowerCase().includes(w)));
  $("found").replaceChildren(...hit.slice(0, 60).map(c => {
    const d = el("div", {}, el("span", { textContent: c.n }), para([c.area, placedItem(c.n)].filter(Boolean).join(", "), "soft"));
    d.addEventListener("click", () => openCheck(c.n)); return d;
  }), para(hit.length > 60 ? `and ${hit.length - 60} more` : hit.length ? "" : "no check has that name, hash or item", "soft"));
}
async function openCheck(name, on) {
  const c = P.byName.get(name);
  if (!c) { fail(`No check is called ${name}.`); return; }
  S.check = name;
  const maps = on ? [on] : mapsOf(c), now = S.map && S.map.name;
  if (maps.length && !maps.includes(now)) await openMap(maps[0], undefined, true);
  if (S.check !== name) return;
  const i = S.rows.findIndex(r => c.h.includes(r.h) && r.h);
  if (i >= 0) {
    const shown = reveal(i);
    setMode("orbit"); S.t = S.rows[i].p.slice(); S.d = Math.min(S.d, 25); select(i); changed();
    toast(`Opened ${name} on ${S.map.name} at ${S.rows[i].p.map(v => v.toFixed(1)).join(", ")}${shown.length ? `. To show it: ${shown.join(", ")}` : ""}`);
    return;
  }
  let j;
  try { j = await get("/api/check?name=" + encodeURIComponent(name)); } catch (e) { fail(e.message); return; }
  const needs = el("div", { id: "needs" }, ...(j.l.length ? j.l.map((p, k) => pathBox(p, k, j.l.length)) : [para("No logic for this location.", "odd")]));
  const gone = button("Close", () => { $("card").style.display = "none"; S.check = ""; changed(); });
  $("card").replaceChildren(el("b", { textContent: name }), el("div", { className: "row" }, ...copies(name, c.h[0]), gone),
    para(`No actor of it is on ${maps.length ? "this map" : "any map"}, so it has no pin.`, "soft"), ...stateLines([name]), needs);
  $("card").style.display = "block"; changed();
}
let toastTimer = 0;
function toast(text) {
  const t = $("toast"); t.textContent = text; t.style.display = "block";
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { t.style.display = "none"; }, 8000);
}
function reveal(i) {
  const r = S.rows[i], did = [], lab = tagLabel;
  if (r.m !== undefined && !modOn(r.m)) { S.modon[r.m] = true; showMods(); did.push(`switched on the mod ${S.mods[r.m].name}`); }
  const tags = rowTags(r);
  if (tags.length && !tags.some(t => S.on[t])) { const t = tags[0], c = $("f_" + t); S.on[t] = true; if (c) c.checked = true; did.push(`switched on the filter "${lab(t)}"`); }
  if (!visibleY(r)) { S.cutOn = false; cutShow(); did.push("switched off the height cut"); }
  rebuild();
  if (S.q.trim() && !S.shown.includes(i)) { S.q = ""; $("q").value = ""; rebuild(); did.push("cleared the name filter"); }
  return did;
}
function copies(name, hash, place) {
  const out = [];
  if (name) { const b = el("button", { textContent: "Copy name" }); b.addEventListener("click", () => copy(name, b)); out.push(b, button("What it depends on", () => depShow("check:" + name))); }
  if (hash) {
    const b = el("button", { textContent: "Copy hash" }); b.addEventListener("click", () => copy(hash, b)); out.push(b);
  }
  if (hash && place && S.map) {
    const m = S.map.body || S.map.name, hex = "0x" + BigInt(hash).toString(16).padStart(16, "0");
    const url = `https://objmap-oot.zeldamods.org/#/map/${S.map.area}/${m}/${/_(Child|Adult)$/.test(m) ? "00/" : ""}z7,${place[0].toFixed(1)},${place[2].toFixed(1)}?id=${S.map.area},${m},${hex}`;
    const o = el("button", { textContent: "Copy objmap link" }); o.addEventListener("click", () => copy(url, o)); out.push(o);
  }
  return out;
}
const placedItem = n => P.seed && P.seed.items[n] || "";
const NOT_SHUFFLED = "This location exists in the data, but these settings keep its vanilla item, so no seed puts anything else here.";
const notShuffled = cls => [Object.assign(para("Not shuffled with these settings", cls), { title: NOT_SHUFFLED }), para(NOT_SHUFFLED, "soft")];
function stateLines(all) {
  const out = [], names = [...new Set(all)];
  if (P.seed && names.length && !names.some(n => P.seedChecks.has(n))) out.push(...notShuffled(""));
  for (const n of names) {
    if (P.seed && P.seedChecks.has(n)) out.push(para(`Shuffled with these settings${placedItem(n) ? `. It holds ${placedItem(n)}` : ""}`));
    if (P.seed && P.seed.race) out.push(para("A race seed: its items aren't shown", "soft"));
    if (P.reached) out.push(para(P.reached.has(n) ? "Can be reached with the chosen items" : "Can't be reached with the chosen items"));
    if (S.foundChecks && S.foundChecks.has(n)) out.push(para("Collected in the running game"));
  }
  return out;
}

async function useSeed(body) {
  const j = await post("/api/settings", body);
  P.body = body; P.seed = j; P.seedChecks = new Set(j.checks); P.major = new Set(j.major); P.reached = null;
  for (const n of [...P.held.keys()]) if (!j.pool.some(p => p[0] === n)) P.held.delete(n);
  showSeed(); showFound(); rebuild(); if (S.sel >= 0) select(S.sel); depSeed();
}
async function reach(body) {
  const j = await post("/api/reach", { ...P.body, ...body });
  P.reached = new Set(j.reached); P.reachItems = j.items;
  showSeed(); rebuild(); if (S.sel >= 0) select(S.sel);
}
async function showSeed() {
  if (!P.presets) { try { P.presets = await get("/api/presets"); } catch (e) { P.presets = []; fail(e.message); } }
  const why = para("", "warn"), guard = f => async () => { why.textContent = ""; try { await f(); } catch (e) { why.textContent = e.message; } };
  const sel = el("select", {}, el("option", { value: "", textContent: "Default settings" }), ...P.presets.map(p => el("option", { value: p.id, textContent: p.name, title: p.tip })));
  sel.value = P.body.preset || "";
  sel.addEventListener("change", guard(() => useSeed({ preset: sel.value })));
  const text = el("textarea", { rows: 2, placeholder: "settings string" });
  if (P.seed) text.value = P.seed.settings_string;
  const file = el("input", { type: "file", accept: ".ootrr,.json" }); file.style.display = "none";
  file.addEventListener("change", guard(async () => { if (file.files[0]) await useSeed({ seed_text: await file.files[0].text() }); }));
  const s = P.seed, out = [para("The map shows what is shuffled with these settings.", "soft"), sel, text,
    el("div", { className: "row" }, button("Use this string", guard(() => useSeed({ settings_string: text.value }))), button("Seed file...", () => file.click()),
      ...S.mods.map((m, i) => button(`Seed of ${m.name}`, guard(async () => { const t = await readModSeed(i); if (!t) throw new Error(`${m.name} holds no seed file`); await useSeed(t); })))), file];
  if (s) out.push(para(`${s.checks.length} checks${s.seed ? `, seed ${s.seed}` : ""}${s.race ? ", a race seed: its items aren't shown" : ""}`), ...s.warnings.map(w => para(w, "warn")));
  if (s) {
    const list = el("div", { id: "reachlist" }, ...s.pool.map(([n, most]) => {
      const i = el("input", { type: "number", min: 0, max: most, value: P.held.get(n) || 0 }); i.style.width = "48px";
      i.addEventListener("change", () => { const v = Math.max(0, Math.min(most, +i.value || 0)); if (v) P.held.set(n, v); else P.held.delete(n); });
      return el("label", {}, i, el("span", { textContent: `${n} (of ${most})` }));
    }));
    const items = () => [...P.held].flatMap(([n, k]) => Array(k).fill(n));
    out.push(el("details", { open: P.reachOpen || false, ontoggle: e => { P.reachOpen = e.target.open; } }, el("summary", { textContent: "What can be reached" }), list, el("div", { className: "row" },
      button("With these items", guard(() => reach({ items: items() }))), button("All items", () => { for (const [n, k] of s.pool) P.held.set(n, k); showSeed(); }), button("None", () => { P.held.clear(); P.reached = null; showSeed(); rebuild(); }),
      ...(S.foundChecks ? [button("With the running game's", guard(() => reach({ found: [...S.foundChecks] })))] : [])),
      para(P.reached ? `${[...P.reached].filter(n => P.seedChecks.has(n)).length} of ${s.checks.length} checks can be reached with ${P.reachItems} items` : "Choose items, then press a button.", "soft"),
      ...(P.reached ? [para(missed(s), "soft")] : [])));
  }
  out.push(why);
  $("seed").replaceChildren(...out);
}

function missed(s) {
  const left = s.checks.filter(n => !P.reached.has(n));
  return "Only this seed's checks are counted: events and places that hold no item are left out." + (left.length ? ` Not reached: ${left.slice(0, 6).join(", ")}${left.length > 6 ? ` and ${left.length - 6} more` : ""}.` : "");
}

async function showMismatch() {
  const box = $("sheet"); box.style.display = "block"; box.replaceChildren(para("reading every map..."));
  const close = button("Close", () => { box.style.display = "none"; });
  let j;
  try { j = await get("/api/mismatch"); } catch (e) { box.replaceChildren(close, para(e.message, "warn")); return; }
  const go = (text, run) => { const a = el("a", { textContent: text }); a.addEventListener("click", () => { box.style.display = "none"; run(); }); return el("div", {}, a); };
  const part = (title, p, row) => el("details", {}, el("summary", { textContent: `${title} (${p.total})` }), ...p.rows.map(row), ...(p.total > p.rows.length ? [para(`and ${p.total - p.rows.length} more`, "soft")] : []));
  const at = r => async () => { await openMap(r.map); const i = S.rows.findIndex(x => x.h === r.h); if (i >= 0) { S.t = S.rows[i].p.slice(); select(i); changed(); } };
  box.replaceChildren(close, part("Checks with no logic", j.no_logic, r => go(`${r.n} [${r.k}, ${r.f}]`, () => openCheck(r.n))),
    part("Data rows with no actor on any map", j.no_actor, r => go(`${r.n} [${r.k}, ${r.f}] ${r.h.join(", ")}`, () => openCheck(r.n))),
    part("Actors of a kind that checks use, which no check uses", j.no_check, r => go(`${r.a} ${r.h} on ${r.map}`, at(r))),
    part("Actors that two data rows name differently", j.two_names, r => go(`${r.names.join(" / ")}: ${r.a} ${r.h} on ${r.map}`, at(r))),
    ...j.unread.map(t => para(`Not read: ${t}`, "warn")));
}
const V = { mod: null, major: false };
function versionRow(r, go) {
  const item = placedItem(r.n), box = el("div", { className: "version" }, go);
  box.append(para(`On ${r.has.join(", ")}. Not on ${r.not.join(", ")}.`));
  box.append(para(r.other.length ? `Also on ${r.other.join(", ")}. That only helps if that map can be reached at the same point.` : "On no other map", "soft"));
  if (item) box.append(para(`This seed put ${item} there${P.major.has(r.n) ? ", a major item" : ""}`, "warn"));
  else if (P.seed && !P.seedChecks.has(r.n)) box.append(...notShuffled("soft"));
  if (r.twin.length) box.append(para(`An actor of the same name is on ${r.twin.join(", ")}. No data row gives it this check, so whether it is the same one isn't known.`, "soft"));
  for (const s of r.same) box.append(para(s.n ? `On ${s.map}, an actor of the same name stands at the same spot (within 0.5), and it is the check ${s.n}.` : `On ${s.map}, an unnamed actor of the same name stands at the same spot: no check names it.`, "soft"));
  if (r.told.length) box.append(para(`Its rule names ${r.told.join(", ")}`, "soft"));
  box.append(r.l.length ? el("details", {}, el("summary", { textContent: `Rule: ${r.l.map(p => p.rule).join(" / ")}` }), ...r.l.map((p, k) => pathBox(p, k, r.l.length))) : para("No logic for this location.", "odd"));
  return box;
}
async function showVersions() {
  const box = $("sheet"), seq = V.seq = (V.seq || 0) + 1; box.style.display = "block"; box.replaceChildren(para("reading every map..."));
  const hide = () => { box.style.display = "none"; }, close = button("Close", hide);
  if (V.mod === null || V.mod >= S.mods.length) V.mod = S.mods.findIndex((m, i) => modOn(i));
  const pick = el("select", {}, el("option", { value: -1, textContent: "The game's own files" }), ...S.mods.map((m, i) => el("option", { value: i, textContent: `With ${m.name}` })));
  pick.value = V.mod;
  pick.addEventListener("change", () => { V.mod = +pick.value; showVersions(); });
  let j;
  try { j = await get("/api/versions" + (V.mod >= 0 ? `?mod=${V.mod}` : "")); } catch (e) { if (seq === V.seq) box.replaceChildren(close, pick, para(e.message, "warn")); return; }
  if (seq !== V.seq) return;
  const placed = !!(P.seed && Object.keys(P.seed.items).length), out = el("div");
  const list = () => {
    const rows = j.rows.filter(r => !(placed && V.major) || P.major.has(r.n));
    out.replaceChildren(para(`${rows.length} of ${j.rows.length} checks`), ...rows.map(r => {
      const a = el("a", { textContent: `${r.n} [${r.k.join(", ")}] ${r.area}` });
      a.addEventListener("click", () => { hide(); openCheck(r.n, r.has[0]); });
      return versionRow(r, a);
    }));
  };
  list();
  const only = check("vmajor", "only checks this seed put a major item on", placed && V.major, v => { V.major = v; list(); });
  box.replaceChildren(close, pick,
    para("Maps of one folder and one age are versions of each other. A check is listed when the placement files put it in some of them and not in all. What loads each version and what hides or removes an actor as the story goes on isn't read, so being listed isn't proof that a check can be missed, and not being listed isn't proof that it can't."),
    para("First come the checks whose rule, with its helpers, names no event and no medallion. Of those, first the ones with no person or gift of the same name in the version that lacks them, then the ones that another map has too. Another map having a check is safe only if that map can be reached at the same point, which isn't looked at. A name in the rule needn't be what brings the version. What the area needs isn't looked at.", "soft"),
    ...(placed ? [only] : [para(P.seed && P.seed.race ? "A race seed: its items aren't shown" : "No seed with placed items is loaded.", "soft")]),
    out, para(`${j.none} of ${j.checks} checks have no actor on any map that was read, and aren't judged.`, "soft"),
    ...j.groups.map(g => para(`${g.read ? "Judged" : "Not judged, a map of it can't be read"}: ${g.maps.join(", ")}`, g.read ? "soft" : "warn")),
    el("details", {}, el("summary", { textContent: `Where the data and the placement files disagree (${j.odd.length})` }), ...j.odd.map(o => para(`${o.n}: ${o.named ? `the data names ${o.map}, but no actor of it is there` : `an actor of it is on ${o.map}, which the data doesn't name`}`))),
    ...j.unread.map(t => para(`Not read: ${t}`, "warn")));
}
$("versions").addEventListener("click", showVersions);
if ($("cross-audit")) $("cross-audit").addEventListener("click", () => {
  if (window.DevTools) {
    window.DevTools.closeMapPops();
    window.DevTools.openLogic({ sub: "cross", crossArea: (S.map && S.map.area) || "" });
  }
});
$("checkq").addEventListener("input", showFound);
$("mismatch").addEventListener("click", showMismatch);
