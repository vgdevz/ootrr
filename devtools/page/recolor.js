"use strict";

const RC_PRESETS_KEY = "ootrr.recolor.presets";
const RC_DEBOUNCE_MS = 150;
const RC_LIVE_BTNS = ["rc-spawn-btn", "rc-nearby-btn", "rc-target-btn", "rc-freeze-btn", "rc-refresh-btn", "rc-reset-btn", "rc-noon-btn", "rc-preset-load"];
const RC_OFF_TEXT = "Longshot is not connected, so live recolor and spawning are off. Scale can still edit enemy_sizes.json.";

const RC = {
  loaded: false,
  kindsLoading: false,
  kinds: [],
  kindNames: {},
  selectedKind: "",
  key: "",
  doc: null,
  diffDoc: null,
  selectedMat: "*",
  showAll: false,
  search: "",
  uniformScale: true,
  liveInfo: null,
  games: [],
  targetPid: null,
  timers: {},
  pendingSets: {},
  setSending: false,
  recolorChain: Promise.resolve(),
  statusText: "idle",
  statusKind: "",
  comparePreset: null
};

const rcById = id => (typeof document !== "undefined" ? document.getElementById(id) : null);

function rcMk(tag, props, ...kids) {
  const e = document.createElement(tag);
  if (props) {
    for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (k === "value") e.value = v;
      else if (k === "checked") e.checked = !!v;
      else if (k === "disabled") e.disabled = !!v;
      else if (v !== null && v !== undefined) e.setAttribute(k, String(v));
    }
  }
  for (const c of kids) {
    if (c !== null && c !== undefined) {
      e.append(typeof c === "string" ? document.createTextNode(c) : c);
    }
  }
  return e;
}

function rcClear(el) {
  if (!el) return;
  while (el.firstChild) el.removeChild(el.firstChild);
}

function rcClamp01(x) {
  const n = Number(x);
  return Number.isFinite(n) ? Math.max(0, Math.min(1, n)) : 0;
}

function rcRound4(x) {
  const n = Number(x);
  if (!Number.isFinite(n)) return 0;
  const r = Math.round(n * 10000) / 10000;
  return r === 0 ? 0 : r;
}

function rcRgbToHex(r, g, b) {
  const h = v => Math.round(rcClamp01(v) * 255).toString(16).padStart(2, "0");
  return "#" + h(r) + h(g) + h(b);
}

function rcHexToRgb(hex) {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(String(hex || "#ffffff"));
  if (!m) return [1, 1, 1];
  return [parseInt(m[1], 16) / 255, parseInt(m[2], 16) / 255, parseInt(m[3], 16) / 255];
}

function rcColorToVec4(hex, boost, alpha, includeAlpha) {
  const rgb = rcHexToRgb(hex).map(v => rcRound4(v * (Number.isFinite(Number(boost)) ? Number(boost) : 1)));
  if (!includeAlpha) return rgb;
  const a = Number.isFinite(Number(alpha)) ? rcRound4(Number(alpha)) : 1;
  return [rgb[0], rgb[1], rgb[2], a];
}

function rcNiceName(file, namesMap) {
  if (!file) return "";
  const m = namesMap || RC.kindNames || {};
  const n = m[file];
  return n && n !== file ? `${n} (${file})` : file;
}

function rcErrText(doc, fallback) {
  if (!doc) return fallback || "request failed";
  if (typeof doc.error === "string") return doc.error;
  if (doc.error && typeof doc.error === "object") return doc.error.text || doc.error.message || doc.error.code || JSON.stringify(doc.error);
  if (doc.detail) return String(doc.detail);
  if (doc.why) return String(doc.why);
  return fallback || "request failed";
}

function rcParseHash(params) {
  const p = params instanceof URLSearchParams ? params : new URLSearchParams(String(params || ""));
  const rawKind = (p.get("kind") || "").trim();
  const kind = /^[A-Za-z0-9_]{1,80}$/.test(rawKind) ? rawKind : "";
  return { kind };
}

function rcGetHashParams() {
  const p = new URLSearchParams();
  if (RC.selectedKind) p.set("kind", RC.selectedKind);
  return p.toString();
}

function rcSyncHash(push) {
  if (typeof window !== "undefined" && window.DevTools && window.DevTools.currentTab() === "actor_mod" && window.DevTools.currentSub && window.DevTools.currentSub() === "color") {
    window.DevTools.syncHash(!!push);
  }
}

function rcFilterParams(materials, selectedMat, showAll, query) {
  const mats = Array.isArray(materials) ? materials : [];
  const chosen = selectedMat === "*" ? mats : mats.filter(m => m && m.name === selectedMat);
  const byName = new Map();
  for (const m of chosen) {
    for (const p of (m && m.params) || []) {
      if (!p || !p.name) continue;
      if (!byName.has(p.name)) {
        byName.set(p.name, p);
      } else if (p.changed && !byName.get(p.name).changed) {
        byName.set(p.name, p);
      }
    }
  }
  const q = String(query || "").trim().toLowerCase();
  let list = Array.from(byName.values());
  if (!showAll && !q) list = list.filter(p => !!p.curated || !!p.changed);
  if (q) list = list.filter(p => String(p.name).toLowerCase().includes(q));
  list.sort((a, b) => (Number(!!b.changed) - Number(!!a.changed)) || (Number(!!b.curated) - Number(!!a.curated)) || String(a.name).localeCompare(String(b.name)));
  return { list, total: byName.size };
}

function rcRustLiteral(v) {
  if (Array.isArray(v)) return "[" + v.map(x => `${Number(x).toFixed(4)}f32`).join(", ") + "]";
  return `${Number(v).toFixed(4)}f32`;
}

function rcRustSnippet(diffDoc) {
  const d = diffDoc || {};
  const lines = [];
  if (Array.isArray(d.scale) && d.scale.length === 3) {
    lines.push(`const SCALE: [f32; 3] = ${rcRustLiteral(d.scale)};`);
  }
  if (Array.isArray(d.extra_color) && d.extra_color.length === 4) {
    lines.push(`const EXTRA_COLOR: [f32; 4] = ${rcRustLiteral(d.extra_color)};`);
  }
  const entries = [];
  for (const [mat, params] of Object.entries(d.materials || {})) {
    for (const [param, val] of Object.entries(params || {})) {
      const slice = Array.isArray(val) ? val : [val];
      entries.push(`    ("${mat}", "${param}", &${rcRustLiteral(slice)})`);
    }
  }
  if (entries.length) {
    lines.push("const SHADER_PARAMS: &[(&str, &str, &[f32])] = &[");
    lines.push(entries.join(",\n"));
    lines.push("];");
  }
  return lines.join("\n");
}

function rcPresetCalls(key, diffDoc) {
  const d = diffDoc || {};
  const calls = [{ op: "reset", key }];
  if (Array.isArray(d.scale) && d.scale.length) {
    calls.push({ op: "set", key, param: "scale", value: d.scale.slice() });
  }
  if (Array.isArray(d.extra_color) && d.extra_color.length) {
    calls.push({ op: "set", key, param: "extra_color", value: d.extra_color.slice() });
  }
  for (const [mat, params] of Object.entries(d.materials || {})) {
    for (const [param, val] of Object.entries(params || {})) {
      calls.push({ op: "set", key, material: mat, param, value: Array.isArray(val) ? val.slice() : val });
    }
  }
  return calls;
}

function rcLoadPresets(storage) {
  const st = storage || (typeof localStorage !== "undefined" ? localStorage : null);
  if (!st) return {};
  try {
    const raw = st.getItem(RC_PRESETS_KEY);
    if (!raw) return {};
    const doc = JSON.parse(raw);
    return doc && typeof doc === "object" && !Array.isArray(doc) ? doc : {};
  } catch {
    return {};
  }
}

function rcSavePresets(presets, storage) {
  const st = storage || (typeof localStorage !== "undefined" ? localStorage : null);
  if (!st) return;
  try {
    st.setItem(RC_PRESETS_KEY, JSON.stringify(presets || {}));
  } catch {
  }
}

async function rcApiRaw(url, body) {
  const opts = body !== undefined
    ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), cache: "no-store" }
    : { method: "GET", cache: "no-store" };
  const r = await fetch(url, opts);
  let j = null;
  try { j = await r.json(); } catch { j = null; }
  if (!r.ok) {
    const err = new Error(rcErrText(j, `HTTP ${r.status}`));
    err.status = r.status;
    err.doc = j;
    throw err;
  }
  return j || {};
}

function rcRecolorCall(url, body) {
  const run = RC.recolorChain.then(async () => {
    for (let attempt = 0; attempt < 20; attempt++) {
      try {
        return await rcApiRaw(url, body);
      } catch (e) {
        if (e && e.status === 409 && /already running/i.test(String(e.message || "")) && attempt < 19) {
          await new Promise(r => setTimeout(r, 100));
          continue;
        }
        throw e;
      }
    }
    return {};
  });
  RC.recolorChain = run.catch(() => {});
  return run;
}

async function rcApiJson(url, body) {
  if (url === "/api/recolor/game") return rcRecolorCall(url, body);
  return rcApiRaw(url, body);
}

function rcSetStatus(text, cls) {
  RC.statusText = String(text || "");
  RC.statusKind = cls || "";
  const el = rcById("rc-status");
  if (!el) return;
  el.textContent = RC.statusText;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function rcUpdateConnBadge() {
  const dot = rcById("rc-dot");
  const info = rcById("rc-conn");
  const ctlBtn = rcById("rc-control-btn");
  const badge = rcById("rc-actor-badge");
  const st = RC.liveInfo;
  let needControl = false;
  if (st && st.live) {
    if (st.warp && st.warp.ok === false) {
      if (dot) dot.className = "rc-dot warn";
      if (info) info.textContent = `pid ${st.pid || "?"} · ${st.map || "?"} · ${st.warp.why || "not controllable"}`;
      needControl = !!(st.pid && (typeof HOSTED === "undefined" || !HOSTED));
    } else {
      if (dot) dot.className = "rc-dot ok";
      if (info) info.textContent = `pid ${st.pid || "?"} · ${st.map || "?"}`;
    }
  } else {
    if (dot) dot.className = "rc-dot bad";
    if (info) info.textContent = (st && st.why) ? String(st.why) : "no running game connected";
  }
  if (ctlBtn) {
    ctlBtn.style.display = needControl ? "" : "none";
    ctlBtn.textContent = st && st.pid ? `Control pid ${st.pid}` : "Control this game";
  }
  if (badge) {
    badge.textContent = RC.doc ? `${rcNiceName(RC.doc.file)} [${RC.doc.key}]` : "no actor selected";
  }
}

function rcRenderPidSelect() {
  const sel = rcById("rc-pid-select");
  if (!sel) return;
  if (typeof HOSTED !== "undefined" && HOSTED) {
    sel.style.display = "none";
    return;
  }
  sel.style.display = "";
  rcClear(sel);
  sel.appendChild(rcMk("option", { value: "", textContent: "Auto" }));
  const byPid = new Map();
  for (const g of RC.games) {
    if (g && g.pid) byPid.set(g.pid, g);
  }
  if (RC.liveInfo && RC.liveInfo.pid && !byPid.has(RC.liveInfo.pid)) {
    byPid.set(RC.liveInfo.pid, { pid: RC.liveInfo.pid, user: "", takeover: false, pipe: "" });
  }
  if (RC.targetPid && !byPid.has(RC.targetPid)) {
    byPid.set(RC.targetPid, { pid: RC.targetPid, user: "", takeover: false, pipe: "" });
  }
  const pids = Array.from(byPid.keys()).sort((a, b) => a - b);
  for (const pid of pids) {
    const g = byPid.get(pid);
    const tag = g.user ? ` (${g.user})` : g.takeover ? " (takeover)" : g.pipe ? " (pipe)" : "";
    const cur = RC.liveInfo && RC.liveInfo.pid === pid ? " *" : "";
    sel.appendChild(rcMk("option", { value: String(pid), textContent: `PID ${pid}${tag}${cur}` }));
  }
  sel.value = RC.targetPid ? String(RC.targetPid) : "";
}

async function rcRefreshGames() {
  if (typeof HOSTED !== "undefined" && HOSTED) {
    rcRenderPidSelect();
    return;
  }
  if (!rcById("rc-pid-select")) return;
  try {
    const res = await rcApiJson("/api/live/games");
    RC.games = Array.isArray(res.games) ? res.games : [];
    if ("target_pid" in res) RC.targetPid = res.target_pid;
  } catch {
  }
  rcRenderPidSelect();
}

async function rcPollLive() {
  try {
    RC.liveInfo = await rcApiJson("/api/live?probe=1");
    if (RC.liveInfo && "target_pid" in RC.liveInfo) RC.targetPid = RC.liveInfo.target_pid;
  } catch (e) {
    RC.liveInfo = { live: false, why: e.message || "live probe failed" };
  }
  rcUpdateConnBadge();
  rcRenderPidSelect();
  if (typeof window !== "undefined" && window.ScaleStudio && window.ScaleStudio.setLive) window.ScaleStudio.setLive(RC.liveInfo);
}

function rcApplyGate() {
  const off = typeof window !== "undefined" && window.LONGSHOT_MOD === false;
  for (const id of RC_LIVE_BTNS) {
    const b = rcById(id);
    if (!b) continue;
    b.disabled = off;
    b.title = off ? RC_OFF_TEXT : "";
  }
  if (off) {
    RC.liveInfo = { live: false, why: RC_OFF_TEXT };
    rcUpdateConnBadge();
    const sel = rcById("rc-pid-select");
    if (sel) sel.style.display = "none";
  }
  return off;
}

async function rcLoadKinds() {
  if (RC.kindsLoading || RC.kinds.length) return;
  RC.kindsLoading = true;
  try {
    const res = await rcApiJson("/api/enemies/kinds");
    const rows = Array.isArray(res.kinds) ? res.kinds.slice() : [];
    rows.sort((a, b) => {
      const ac = String(a.kind || "").startsWith("Enemy_C_") ? 1 : 0;
      const bc = String(b.kind || "").startsWith("Enemy_C_") ? 1 : 0;
      if (ac !== bc) return ac - bc;
      const an = String(a.name || a.kind || "").toLowerCase();
      const bn = String(b.name || b.kind || "").toLowerCase();
      return an.localeCompare(bn) || String(a.kind || "").localeCompare(String(b.kind || ""));
    });
    RC.kinds = rows;
    const names = {};
    for (const k of rows) {
      if (k && k.kind) names[k.kind] = String(k.name || k.kind);
    }
    RC.kindNames = names;
    rcRenderKindSelect();
  } catch (e) {
    rcSetStatus("could not load enemy kinds: " + (e.message || e), "bad");
  } finally {
    RC.kindsLoading = false;
  }
}

function rcRenderKindSelect() {
  const sel = rcById("rc-enemy-sel");
  if (!sel) return;
  const prev = RC.selectedKind || sel.value;
  rcClear(sel);
  const vanilla = RC.kinds.filter(k => !String(k.kind || "").startsWith("Enemy_C_"));
  const custom = RC.kinds.filter(k => String(k.kind || "").startsWith("Enemy_C_"));
  const addGroup = (label, list) => {
    if (!list.length) return;
    const og = rcMk("optgroup", { label });
    for (const k of list) {
      const txt = k.name && k.name !== k.kind ? `${k.name} (${k.kind})` : k.kind;
      og.appendChild(rcMk("option", { value: k.kind, textContent: txt }));
    }
    sel.appendChild(og);
  };
  addGroup(`Vanilla Enemies (${vanilla.length})`, vanilla);
  addGroup(`Custom Enemies (${custom.length})`, custom);
  if (prev && Array.from(sel.options).some(o => o.value === prev)) {
    sel.value = prev;
  } else if (sel.options.length) {
    RC.selectedKind = sel.options[0].value;
  }
}

function rcSchedule(id, fn, ms = RC_DEBOUNCE_MS) {
  clearTimeout(RC.timers[id]);
  RC.timers[id] = setTimeout(fn, ms);
}

function rcQueueSet(material, param, value) {
  if (!RC.key) return;
  clearTimeout(RC.timers.diff);
  const slotKey = `${material || ""}::${param}`;
  RC.pendingSets[slotKey] = { key: RC.key, material: material || "", param, value };
  rcFlushSets();
}

async function rcFlushSets() {
  if (RC.setSending) return;
  RC.setSending = true;
  try {
    while (true) {
      const entries = Object.entries(RC.pendingSets);
      if (!entries.length) break;
      const [slotKey, payload] = entries[0];
      delete RC.pendingSets[slotKey];
      const body = { op: "set", key: payload.key, param: payload.param, value: payload.value };
      if (payload.material) body.material = payload.material;
      try {
        const res = await rcApiJson("/api/recolor/game", body);
        if (res && res.ok === false) {
          rcSetStatus(rcErrText(res, "set failed"), "bad");
        } else {
          rcSetStatus(`set ${payload.param} (${res.updated || 1} updated)`, "ok");
          rcSchedule("diff", rcRefreshDiff, 180);
        }
      } catch (e) {
        if (e.status === 409 && /already running/i.test(String(e.message || ""))) {
          RC.pendingSets[slotKey] = payload;
          await new Promise(r => setTimeout(r, 80));
        } else {
          rcSetStatus(e.message || "set failed", "bad");
        }
      }
    }
  } finally {
    RC.setSending = false;
  }
}

async function rcRefreshDiff() {
  if (!RC.key) return;
  try {
    const d = await rcApiJson("/api/recolor/game", { op: "diff", key: RC.key });
    RC.diffDoc = d;
    const pre = rcById("rc-diff-pre");
    const st = rcById("rc-diff-status");
    if (pre) pre.textContent = JSON.stringify(d, null, 2);
    if (st) st.textContent = d.changed ? "modified" : "vanilla";
    rcRenderPresetCompare();
  } catch (e) {
    rcSetStatus(e.message || "diff failed", "bad");
  }
}

async function rcLoadActor(key) {
  if (!key) return;
  rcSetStatus(`loading ${key}...`);
  try {
    const doc = await rcApiJson("/api/recolor/game", { op: "get", key });
    if (!doc || doc.ok === false) {
      rcSetStatus(rcErrText(doc, "failed to load actor"), "bad");
      return;
    }
    rcApplyActorDoc(doc);
    await rcRefreshDiff();
    rcSetStatus(`loaded ${rcNiceName(doc.file)} (${(doc.materials || []).length} materials)`, "ok");
  } catch (e) {
    rcSetStatus(e.message || "failed to load actor", "bad");
  }
}

function rcApplyActorDoc(doc) {
  RC.key = doc.key || RC.key;
  RC.doc = doc;
  rcUpdateConnBadge();
  const actorCard = rcById("rc-actor-card");
  const matCard = rcById("rc-mat-card");
  const diffCard = rcById("rc-diff-card");
  if (actorCard) actorCard.style.display = "";
  if (matCard) matCard.style.display = "";
  if (diffCard) diffCard.style.display = "";
  rcRenderActor();
}

function rcRenderActor() {
  const d = RC.doc;
  if (!d) return;
  const fb = rcById("rc-freeze-btn");
  if (fb) {
    fb.textContent = d.frozen ? "Frozen (click to Live)" : "Live (click to Freeze)";
    fb.className = d.frozen ? "on" : "";
  }

  const ec = Array.isArray(d.extra_color) ? d.extra_color : [0, 0, 0, 0];
  const ecMax = Math.max(1, Number(ec[0]) || 0, Number(ec[1]) || 0, Number(ec[2]) || 0);
  const ecPick = rcById("rc-ec-pick");
  const ecAlpha = rcById("rc-ec-alpha");
  const ecAlphaV = rcById("rc-ec-alpha-val");
  const ecBoost = rcById("rc-ec-boost");
  const ecBoostV = rcById("rc-ec-boost-val");
  const ecSub = rcById("rc-ec-sub");
  const ecBox = rcById("rc-ec-box");
  if (ecPick) ecPick.value = rcRgbToHex((Number(ec[0]) || 0) / ecMax, (Number(ec[1]) || 0) / ecMax, (Number(ec[2]) || 0) / ecMax);
  if (ecAlpha) ecAlpha.value = Number(ec[3]) || 0;
  if (ecAlphaV) ecAlphaV.textContent = (Number(ec[3]) || 0).toFixed(2);
  if (ecBoost) ecBoost.value = ecMax;
  if (ecBoostV) ecBoostV.textContent = ecMax.toFixed(2) + "x";
  if (ecSub) ecSub.textContent = `rgba [${ec.map(v => Number(v).toFixed(2)).join(", ")}]`;
  if (ecBox) ecBox.className = "rc-tile" + (d.extra_color_changed ? " changed" : "");

  rcRenderScaleBox();

  const mats = Array.isArray(d.materials) ? d.materials : [];
  const matNames = ["*", ...Array.from(new Set(mats.map(m => m.name).filter(Boolean)))];
  if (!matNames.includes(RC.selectedMat)) RC.selectedMat = "*";
  const pills = rcById("rc-mat-pills");
  if (pills) {
    rcClear(pills);
    for (const name of matNames) {
      const btn = rcMk("button", {
        className: "rc-pill" + (name === RC.selectedMat ? " on" : ""),
        textContent: name === "*" ? `All Materials (${mats.length})` : name
      });
      btn.addEventListener("click", () => {
        RC.selectedMat = name;
        rcRenderActor();
      });
      pills.appendChild(btn);
    }
  }
  rcRenderParams();
}

function rcRenderScaleBox() {
  const d = RC.doc;
  if (!d) return;
  const sc = Array.isArray(d.scale) && d.scale.length === 3 ? d.scale.map(Number) : [1, 1, 1];
  const box = rcById("rc-scale-box");
  const uniChk = rcById("rc-scale-uniform");
  const uniRow = rcById("rc-scale-uni-row");
  const xyzRows = rcById("rc-scale-xyz-rows");
  const sub = rcById("rc-scale-sub");
  if (box) box.className = "rc-tile" + (d.scale_changed ? " changed" : "");
  if (uniChk) uniChk.checked = RC.uniformScale;
  if (uniRow) uniRow.style.display = RC.uniformScale ? "flex" : "none";
  if (xyzRows) xyzRows.style.display = RC.uniformScale ? "none" : "block";
  const uSl = rcById("rc-scale-sl");
  const uVal = rcById("rc-scale-val");
  if (uSl) uSl.value = sc[0];
  if (uVal) uVal.textContent = sc[0].toFixed(2) + "x";
  for (let i = 0; i < 3; i++) {
    const sl = rcById("rc-scale-" + i);
    const val = rcById("rc-scale-val-" + i);
    if (sl) sl.value = sc[i];
    if (val) val.textContent = sc[i].toFixed(2) + "x";
  }
  if (sub) sub.textContent = `xyz [${sc.map(v => v.toFixed(2)).join(", ")}]`;
}

function rcRenderParams() {
  const d = RC.doc;
  if (!d) return;
  const { list, total } = rcFilterParams(d.materials || [], RC.selectedMat, RC.showAll, RC.search);
  const cnt = rcById("rc-param-count");
  if (cnt) cnt.textContent = `${list.length} shown (${total} total)`;
  const grid = rcById("rc-params-grid");
  if (!grid) return;
  rcClear(grid);

  for (const p of list) {
    const tile = rcMk("div", { className: "rc-tile" + (p.changed ? " changed" : "") });
    const right = rcMk("span", { className: "rc-row" }, rcMk("span", { className: "rc-kind", textContent: p.kind || "" }));
    if (p.changed && p.vanilla !== null && p.vanilla !== undefined) {
      const undo = rcMk("button", { className: "rc-mini", textContent: "Undo" });
      undo.addEventListener("click", async () => {
        const body = { op: "set", key: RC.key, param: p.name, value: p.vanilla };
        if (RC.selectedMat && RC.selectedMat !== "*") body.material = RC.selectedMat;
        try {
          await rcApiJson("/api/recolor/game", body);
          await rcLoadActor(RC.key);
        } catch (e) {
          rcSetStatus(e.message || `undo ${p.name} failed`, "bad");
        }
      });
      right.appendChild(undo);
    }
    tile.appendChild(rcMk("div", { className: "rc-phead" }, rcMk("span", { className: "rc-pname", textContent: p.name }), right));

    if (p.kind === "float") {
      const val = Number(p.value) || 0;
      const maxR = Math.max(2, Math.ceil(Math.abs(val) * 2), p.name.includes("intensity") ? 10 : 2);
      const minR = val < 0 || p.name.includes("dir") ? -2 : 0;
      const pv = rcMk("span", { className: "rc-pval", textContent: val.toFixed(2) });
      const sl = rcMk("input", { type: "range", min: minR, max: maxR, step: 0.02, value: val });
      sl.addEventListener("input", () => {
        const v = Number(sl.value);
        pv.textContent = v.toFixed(2);
        rcSchedule("p:" + p.name, () => rcQueueSet(RC.selectedMat, p.name, v));
      });
      tile.appendChild(rcMk("div", { className: "rc-ctrl" }, sl, pv));
    } else if (p.kind === "vec4" || p.kind === "vec3") {
      const arr = Array.isArray(p.value) ? p.value.slice() : [1, 1, 1, 1];
      const maxRgb = Math.max(1, Number(arr[0]) || 0, Number(arr[1]) || 0, Number(arr[2]) || 0);
      const pick = rcMk("input", { type: "color", value: rcRgbToHex((Number(arr[0]) || 0) / maxRgb, (Number(arr[1]) || 0) / maxRgb, (Number(arr[2]) || 0) / maxRgb) });
      const sub = rcMk("div", { className: "rc-sub", textContent: `[${arr.map(x => Number(x).toFixed(2)).join(", ")}]` });
      let curBoost = maxRgb;
      let curAlpha = p.kind === "vec4" ? (arr[3] ?? 1) : 1;

      const emit = () => {
        const out = rcColorToVec4(pick.value, curBoost, curAlpha, p.kind === "vec4");
        sub.textContent = `[${out.map(x => Number(x).toFixed(2)).join(", ")}]`;
        rcSchedule("p:" + p.name, () => rcQueueSet(RC.selectedMat, p.name, out));
      };
      pick.addEventListener("input", emit);

      const bv = rcMk("span", { className: "rc-pval", textContent: curBoost.toFixed(2) + "x" });
      const bsl = rcMk("input", { type: "range", min: 0, max: 4, step: 0.05, value: curBoost });
      bsl.addEventListener("input", () => {
        curBoost = Number(bsl.value);
        bv.textContent = curBoost.toFixed(2) + "x";
        emit();
      });
      tile.appendChild(rcMk("div", { className: "rc-ctrl" }, pick, rcMk("span", { className: "rc-kind", textContent: "HDR" }), bsl, bv));

      if (p.kind === "vec4") {
        const av = rcMk("span", { className: "rc-pval", textContent: Number(curAlpha).toFixed(2) });
        const asl = rcMk("input", { type: "range", min: 0, max: 2, step: 0.02, value: curAlpha });
        asl.addEventListener("input", () => {
          curAlpha = Number(asl.value);
          av.textContent = curAlpha.toFixed(2);
          emit();
        });
        tile.appendChild(rcMk("div", { className: "rc-ctrl" }, rcMk("span", { className: "rc-kind", textContent: "Alpha" }), asl, av));
      }
      tile.appendChild(sub);
    } else if (p.kind === "vec2") {
      const arr = Array.isArray(p.value) ? p.value.slice(0, 2).map(Number) : [0, 0];
      const sub = rcMk("div", { className: "rc-sub", textContent: `[${arr.map(x => x.toFixed(2)).join(", ")}]` });
      for (let i = 0; i < 2; i++) {
        const pv = rcMk("span", { className: "rc-pval", textContent: arr[i].toFixed(2) });
        const sl = rcMk("input", { type: "range", min: -2, max: 2, step: 0.05, value: arr[i] });
        sl.addEventListener("input", () => {
          arr[i] = Number(sl.value);
          pv.textContent = arr[i].toFixed(2);
          sub.textContent = `[${arr.map(x => x.toFixed(2)).join(", ")}]`;
          rcSchedule("p:" + p.name, () => rcQueueSet(RC.selectedMat, p.name, arr.slice()));
        });
        tile.appendChild(rcMk("div", { className: "rc-ctrl" }, sl, pv));
      }
      tile.appendChild(sub);
    }
    grid.appendChild(tile);
  }
}

async function rcScanNearby() {
  rcSetStatus("scanning nearby enemies...");
  try {
    const res = await rcApiJson("/api/recolor/game", { op: "nearby" });
    const sel = rcById("rc-nearby-sel");
    if (!sel) return;
    rcClear(sel);
    sel.appendChild(rcMk("option", { value: "", textContent: "Pick nearby actor..." }));
    const actors = Array.isArray(res.actors) ? res.actors : [];
    for (const a of actors) {
      const key = a.id || a.key || "";
      const file = a.name || a.file || a.type || "";
      const dist = a.dist !== undefined && a.dist !== null ? ` (${Number(a.dist).toFixed(1)}m)` : "";
      sel.appendChild(rcMk("option", { value: key, textContent: `${rcNiceName(file)} [${key}]${dist}` }));
    }
    rcSetStatus(`found ${actors.length} nearby (${res.total || actors.length} total)`, "ok");
  } catch (e) {
    rcSetStatus(e.message || "nearby scan failed", "bad");
  }
}

async function rcSpawnAndFreeze() {
  const custom = (rcById("rc-custom-kind")?.value || "").trim();
  const kind = custom || (rcById("rc-enemy-sel")?.value || "").trim();
  if (!kind) {
    rcSetStatus("pick an enemy kind or enter an actor name", "bad");
    return;
  }
  const distRaw = Number(rcById("rc-spawn-dist")?.value || 4);
  const dist = Number.isFinite(distRaw) ? Math.max(1, Math.min(20, distRaw)) : 4;
  rcSetStatus(`spawning ${kind}...`);
  try {
    const res = await rcApiJson("/api/recolor/game", { op: "spawn", kind, dist });
    if (!res || res.ok === false || res.appeared === false) {
      rcSetStatus(rcErrText(res, `${kind} did not appear in this scene`), "bad");
      return;
    }
    rcApplyActorDoc(res);
    await rcRefreshDiff();
    await rcScanNearby();
    rcSetStatus(`spawned & frozen ${rcNiceName(res.file || kind)} [${res.key}]`, "ok");
  } catch (e) {
    rcSetStatus(e.message || "spawn failed", "bad");
  }
}

function rcRenderPresets() {
  const sel = rcById("rc-preset-sel");
  if (!sel) return;
  const presets = rcLoadPresets();
  const prev = sel.value;
  rcClear(sel);
  sel.appendChild(rcMk("option", { value: "", textContent: "Saved presets..." }));
  for (const name of Object.keys(presets).sort()) {
    sel.appendChild(rcMk("option", { value: name, textContent: name }));
  }
  if (prev && presets[prev]) sel.value = prev;
  rcRenderPresetCompare();
}

function rcRenderPresetCompare() {
  const pre = rcById("rc-compare-pre");
  if (!pre) return;
  if (!RC.comparePreset) {
    pre.style.display = "none";
    pre.textContent = "";
    return;
  }
  pre.style.display = "";
  pre.textContent = JSON.stringify({ preset: RC.comparePreset.name, saved: RC.comparePreset.diff, current: RC.diffDoc || {} }, null, 2);
}

async function rcApplyPreset(name) {
  if (!RC.key) {
    rcSetStatus("select an actor before loading a preset", "bad");
    return;
  }
  const presets = rcLoadPresets();
  const diff = presets[name];
  if (!diff) return;
  clearTimeout(RC.timers.diff);
  RC.pendingSets = {};
  rcSetStatus(`applying preset '${name}'...`);
  let resetDone = false;
  let failedParam = "";
  try {
    const calls = rcPresetCalls(RC.key, diff);
    for (const c of calls) {
      failedParam = c.param || c.op || "";
      await rcApiJson("/api/recolor/game", c);
      if (c.op === "reset") resetDone = true;
    }
    await rcLoadActor(RC.key);
    rcSetStatus(`applied preset '${name}' (${calls.length} ops)`, "ok");
  } catch (e) {
    const msg = e.message || "preset apply failed";
    if (resetDone) {
      try { await rcLoadActor(RC.key); } catch {}
      rcSetStatus(`reset to vanilla, then failed at '${failedParam}': ${msg}`, "bad");
    } else {
      rcSetStatus(msg, "bad");
    }
  }
}

function rcSendExtraColor() {
  const pick = rcById("rc-ec-pick");
  const alpha = rcById("rc-ec-alpha");
  const boost = rcById("rc-ec-boost");
  const a = Number(alpha ? alpha.value : 0);
  const b = Number(boost ? boost.value : 1);
  const av = rcById("rc-ec-alpha-val");
  const bv = rcById("rc-ec-boost-val");
  const sub = rcById("rc-ec-sub");
  if (av) av.textContent = a.toFixed(2);
  if (bv) bv.textContent = b.toFixed(2) + "x";
  const rgba = rcColorToVec4(pick ? pick.value : "#ff0000", b, a, true);
  if (sub) sub.textContent = `rgba [${rgba.map(x => Number(x).toFixed(2)).join(", ")}]`;
  rcSchedule("ec", () => rcQueueSet("", "extra_color", rgba));
}

function rcSendScale(xyz) {
  const arr = xyz.map(v => rcRound4(Math.max(0.05, Math.min(20, Number(v) || 1))));
  if (!RC.doc) RC.doc = {};
  RC.doc.scale = arr;
  const sub = rcById("rc-scale-sub");
  if (sub) sub.textContent = `xyz [${arr.map(v => v.toFixed(2)).join(", ")}]`;
  rcSchedule("sc", () => rcQueueSet("", "scale", arr.length === 3 && arr[0] === arr[1] && arr[1] === arr[2] ? arr[0] : arr));
}

function rcOpen(opts) {
  const o = opts || {};
  if (o.kind) RC.selectedKind = String(o.kind);
  RC.loaded = true;
  if (rcApplyGate()) {
    rcRenderPresets();
    return;
  }
  rcLoadKinds();
  rcRenderKindSelect();
  rcRenderPresets();
  rcPollLive();
  rcRefreshGames();
}

async function rcSharedLive() {
  await rcPollLive();
  return RC.liveInfo;
}

function rcGateChanged() {
  if (!rcApplyGate() && RC.loaded) rcOpen();
}

function rcApplyHash(params) {
  const r = rcParseHash(params);
  rcOpen({ kind: r.kind || undefined });
}

function rcInit() {
  rcById("rc-enemy-sel")?.addEventListener("change", e => {
    RC.selectedKind = e.target.value || "";
    rcSyncHash(false);
  });
  rcById("rc-spawn-btn")?.addEventListener("click", rcSpawnAndFreeze);
  rcById("rc-nearby-btn")?.addEventListener("click", rcScanNearby);
  rcById("rc-nearby-sel")?.addEventListener("change", e => { if (e.target.value) rcLoadActor(e.target.value); });
  rcById("rc-target-btn")?.addEventListener("click", () => rcLoadActor("target"));
  rcById("rc-refresh-btn")?.addEventListener("click", () => {
    rcRefreshGames();
    if (RC.key) rcLoadActor(RC.key); else rcPollLive();
  });
  rcById("rc-freeze-btn")?.addEventListener("click", async () => {
    if (!RC.key || !RC.doc) return;
    try {
      await rcApiJson("/api/recolor/game", { op: "freeze", key: RC.key, on: !RC.doc.frozen });
      await rcLoadActor(RC.key);
    } catch (e) {
      rcSetStatus(e.message || "freeze failed", "bad");
    }
  });
  rcById("rc-reset-btn")?.addEventListener("click", async () => {
    if (!RC.key) return;
    try {
      await rcApiJson("/api/recolor/game", { op: "reset", key: RC.key });
      await rcLoadActor(RC.key);
      rcSetStatus("reset to vanilla", "ok");
    } catch (e) {
      rcSetStatus(e.message || "reset failed", "bad");
    }
  });
  rcById("rc-noon-btn")?.addEventListener("click", async () => {
    try {
      await rcApiJson("/api/recolor/game", { op: "noon" });
      rcSetStatus("time set to 12:00", "ok");
    } catch (e) {
      rcSetStatus(e.message || "noon failed", "bad");
    }
  });

  rcById("rc-ec-pick")?.addEventListener("input", () => {
    const a = rcById("rc-ec-alpha");
    if (a && Number(a.value) === 0) a.value = 0.65;
    rcSendExtraColor();
  });
  rcById("rc-ec-alpha")?.addEventListener("input", rcSendExtraColor);
  rcById("rc-ec-boost")?.addEventListener("input", rcSendExtraColor);
  rcById("rc-ec-clear")?.addEventListener("click", async () => {
    const a = rcById("rc-ec-alpha");
    const b = rcById("rc-ec-boost");
    if (a) a.value = 0;
    if (b) b.value = 1;
    if (!RC.key) return;
    try {
      await rcApiJson("/api/recolor/game", { op: "set", key: RC.key, param: "extra_color", value: [0, 0, 0, 0] });
      await rcLoadActor(RC.key);
    } catch (e) {
      rcSetStatus(e.message || "clear extra_color failed", "bad");
    }
  });

  rcById("rc-scale-uniform")?.addEventListener("change", e => {
    RC.uniformScale = !!e.target.checked;
    rcRenderScaleBox();
  });
  rcById("rc-scale-sl")?.addEventListener("input", e => {
    const s = Number(e.target.value);
    const uv = rcById("rc-scale-val");
    if (uv) uv.textContent = s.toFixed(2) + "x";
    rcSendScale([s, s, s]);
  });
  for (let i = 0; i < 3; i++) {
    rcById("rc-scale-" + i)?.addEventListener("input", () => {
      const xyz = [0, 1, 2].map(j => Number(rcById("rc-scale-" + j)?.value || 1));
      const vEl = rcById("rc-scale-val-" + i);
      if (vEl) vEl.textContent = xyz[i].toFixed(2) + "x";
      rcSendScale(xyz);
    });
  }
  rcById("rc-scale-reset")?.addEventListener("click", async () => {
    if (!RC.key) return;
    try {
      await rcApiJson("/api/recolor/game", { op: "set", key: RC.key, param: "scale", value: 1 });
      await rcLoadActor(RC.key);
    } catch (e) {
      rcSetStatus(e.message || "reset scale failed", "bad");
    }
  });

  rcById("rc-show-all")?.addEventListener("change", e => {
    RC.showAll = !!e.target.checked;
    rcRenderParams();
  });
  rcById("rc-search")?.addEventListener("input", e => {
    RC.search = e.target.value || "";
    rcRenderParams();
  });

  rcById("rc-copy-json")?.addEventListener("click", async () => {
    const txt = JSON.stringify(RC.diffDoc || {}, null, 2);
    try {
      if (navigator.clipboard) await navigator.clipboard.writeText(txt);
      rcSetStatus("copied JSON recipe", "ok");
    } catch (e) {
      rcSetStatus(e.message || "clipboard copy failed", "bad");
    }
  });
  rcById("rc-copy-rust")?.addEventListener("click", async () => {
    const txt = rcRustSnippet(RC.diffDoc || {});
    if (!txt) {
      rcSetStatus("no changes from vanilla to copy", "warn");
      return;
    }
    try {
      if (navigator.clipboard) await navigator.clipboard.writeText(txt);
      rcSetStatus("copied Rust snippet", "ok");
    } catch (e) {
      rcSetStatus(e.message || "clipboard copy failed", "bad");
    }
  });

  rcById("rc-preset-save")?.addEventListener("click", () => {
    const name = (rcById("rc-preset-name")?.value || "").trim();
    if (!name) { rcSetStatus("enter a preset name", "bad"); return; }
    if (!RC.diffDoc) { rcSetStatus("load an actor first", "bad"); return; }
    const presets = rcLoadPresets();
    presets[name] = RC.diffDoc;
    rcSavePresets(presets);
    rcRenderPresets();
    const sel = rcById("rc-preset-sel");
    if (sel) sel.value = name;
    rcSetStatus(`saved preset '${name}'`, "ok");
  });
  rcById("rc-preset-load")?.addEventListener("click", () => {
    const name = rcById("rc-preset-sel")?.value || "";
    if (name) rcApplyPreset(name);
  });
  rcById("rc-preset-cmp")?.addEventListener("click", () => {
    const name = rcById("rc-preset-sel")?.value || "";
    if (!name) { RC.comparePreset = null; rcRenderPresetCompare(); return; }
    const presets = rcLoadPresets();
    RC.comparePreset = presets[name] ? { name, diff: presets[name] } : null;
    rcRenderPresetCompare();
  });
  rcById("rc-preset-del")?.addEventListener("click", () => {
    const name = rcById("rc-preset-sel")?.value || "";
    if (!name) return;
    const presets = rcLoadPresets();
    delete presets[name];
    rcSavePresets(presets);
    if (RC.comparePreset && RC.comparePreset.name === name) RC.comparePreset = null;
    rcRenderPresets();
    rcSetStatus(`deleted preset '${name}'`, "ok");
  });
  rcById("rc-pid-select")?.addEventListener("change", async e => {
    const raw = e.target.value;
    const pid = raw ? Number(raw) : null;
    try {
      const res = await rcApiJson("/api/live/select", { pid });
      RC.targetPid = res.target_pid ?? null;
      await rcPollLive();
      rcSetStatus(pid ? `attached to pid ${pid}` : "attached to auto pid", "ok");
    } catch (err) {
      rcSetStatus(err.message || "pid select failed", "bad");
    }
  });
  rcById("rc-control-btn")?.addEventListener("click", async () => {
    const pid = RC.liveInfo && RC.liveInfo.pid;
    if (!pid) return;
    try {
      await rcApiJson("/api/live/control", { pid });
      await rcPollLive();
      rcSetStatus(`attached control to pid ${pid}`, "ok");
    } catch (e) {
      rcSetStatus(e.message || "control attach failed", "bad");
    }
  });
}

if (typeof document !== "undefined" && typeof window !== "undefined") {
  window.RecolorStudio = { open: rcOpen, applyHash: rcApplyHash, getHashParams: rcGetHashParams, pollLive: rcSharedLive, refreshGames: rcRefreshGames, gateChanged: rcGateChanged };
  rcInit();
}
