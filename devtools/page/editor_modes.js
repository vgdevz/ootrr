"use strict";

const ED_MODES_KINDS = new Set(["enemies", "gates", "gs", "silver"]);
const ED_MODES_RENDER = new Set(["bbox", "static", "actor"]);

const EDM = {
  on: false,
  mode: "bbox",
  activeKind: "",
  adapters: new Map(),
  syncing: false,
  syncPromise: null,
  dirty: false,
  pollTimer: null,
  pollInFlight: false,
  since: 0,
  pollMs: 500,
  map: "",
  lastError: "",
  needReset: false,
  toggleChain: Promise.resolve(),
};

function edModeEl(id) {
  if (typeof document === "undefined" || !document || typeof document.getElementById !== "function") return null;
  return document.getElementById(id);
}

function edModeCanRun() {
  if (typeof HOSTED !== "undefined" && HOSTED) return false;
  if (typeof window !== "undefined" && window && !window.LONGSHOT_MOD) return false;
  if (EDM.adapters.size === 0) return false;
  return true;
}

function edModeCurrentMap() {
  if (typeof S !== "undefined" && S && S.map && S.map.name) return String(S.map.name);
  return EDM.map || "";
}

async function edModePost(body) {
  if (typeof post === "function") return post("/api/editor/game", body);
  if (typeof fetch !== "function") throw new Error("fetch is unavailable");
  const r = await fetch("/api/editor/game", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  let data = null;
  try {
    data = await r.json();
  } catch {
    data = null;
  }
  if (!r.ok) {
    throw new Error((data && data.error) || ("the viewer answered " + r.status));
  }
  return data || { ok: true };
}

function edModeVec3(v, fallback) {
  if (!Array.isArray(v) || v.length !== 3) return fallback ? fallback.slice() : null;
  const out = [];
  for (let i = 0; i < 3; i++) {
    const n = Number(v[i]);
    if (!Number.isFinite(n)) return fallback ? fallback.slice() : null;
    out.push(n === 0 ? 0 : n);
  }
  return out;
}

function edModeNormalizeCompanion(raw) {
  if (!raw || typeof raw !== "object") return null;
  const actor = typeof raw.actor === "string" ? raw.actor.trim() : "";
  const pos = edModeVec3(raw.pos, null);
  if (!actor || !pos) return null;
  const rot = edModeVec3(raw.rot, [0, 0, 0]);
  return { actor, pos, rot };
}

function edModeNormalizeSpot(raw, fallbackKind) {
  if (!raw || typeof raw !== "object") return null;
  const kind = typeof raw.kind === "string" && raw.kind.trim() ? raw.kind.trim() : fallbackKind;
  const actor = typeof raw.actor === "string" ? raw.actor.trim() : "";
  const pos = edModeVec3(raw.pos, null);
  if (!kind || !actor || !pos) return null;
  const rot = edModeVec3(raw.rot, [0, 0, 0]);
  const spot = { kind, actor, pos, rot };
  if (typeof raw.id === "string" && raw.id.trim()) spot.id = raw.id.trim();
  const scale = edModeVec3(raw.scale, null);
  if (scale) spot.scale = scale;
  if (Array.isArray(raw.companions) && raw.companions.length) {
    const comps = [];
    for (const c of raw.companions) {
      const nc = edModeNormalizeCompanion(c);
      if (nc) comps.push(nc);
    }
    if (comps.length) spot.companions = comps;
  }
  return spot;
}

function edModeCollectSpots() {
  const adapter = EDM.adapters.get(EDM.activeKind);
  if (!adapter || typeof adapter.getSpots !== "function") return [];
  const raw = adapter.getSpots();
  if (!Array.isArray(raw)) return [];
  const out = [];
  for (const item of raw) {
    const spot = edModeNormalizeSpot(item, EDM.activeKind);
    if (spot) out.push(spot);
  }
  return out;
}

function edModeRenderUi() {
  const allowed = edModeCanRun();
  const wrap = edModeEl("edmode-wrap");
  const btn = edModeEl("edmode-btn");
  const sel = edModeEl("edmode-select");
  if (wrap && wrap.style) wrap.style.display = allowed ? "inline-flex" : "none";
  if (btn) {
    if (btn.style) btn.style.display = allowed ? "" : "none";
    if (btn.classList && typeof btn.classList.toggle === "function") {
      btn.classList.toggle("on", EDM.on);
    } else {
      btn.className = EDM.on ? "on" : "";
    }
    if (typeof btn.setAttribute === "function") {
      btn.setAttribute("aria-pressed", EDM.on ? "true" : "false");
    }
  }
  if (sel) {
    if (sel.style) sel.style.display = allowed ? "" : "none";
    sel.value = EDM.mode;
  }
}

function edModeStopPoll() {
  if (EDM.pollTimer !== null) {
    if (typeof clearInterval === "function") clearInterval(EDM.pollTimer);
    EDM.pollTimer = null;
  }
}

function edModeStartPoll() {
  edModeStopPoll();
  if (!EDM.on || typeof setInterval !== "function") return;
  EDM.pollTimer = setInterval(() => {
    edModePollOnce().catch(() => {});
  }, EDM.pollMs);
}

async function edModeSyncNow() {
  if (!EDM.on) return { ok: false, skipped: true };
  if (EDM.syncing) {
    EDM.dirty = true;
    return EDM.syncPromise;
  }
  EDM.syncing = true;
  EDM.syncPromise = (async () => {
    let lastRes = { ok: true };
    try {
      while (EDM.on) {
        EDM.dirty = false;
        const body = {
          op: "set",
          mode: EDM.mode,
          spots: edModeCollectSpots(),
        };
        const map = edModeCurrentMap();
        if (map) body.map = map;
        const sendingReset = EDM.needReset;
        if (sendingReset) body.resetEvents = true;
        lastRes = await edModePost(body);
        if (sendingReset) EDM.needReset = false;
        EDM.lastError = "";
        if (!EDM.dirty) break;
      }
    } catch (e) {
      EDM.lastError = e && e.message ? e.message : String(e);
      throw e;
    } finally {
      EDM.syncing = false;
      EDM.syncPromise = null;
    }
    return lastRes;
  })();
  return EDM.syncPromise;
}

async function edModePollOnce() {
  if (!EDM.on || EDM.pollInFlight) return { ok: false, skipped: true };
  EDM.pollInFlight = true;
  try {
    const res = await edModePost({ op: "events", since: EDM.since });
    if (!EDM.on) return { ok: false, skipped: true };
    const events = Array.isArray(res && res.events) ? res.events : [];
    let maxSeq = EDM.since;
    for (const ev of events) {
      if (ev && typeof ev.seq === "number" && Number.isFinite(ev.seq) && ev.seq + 1 > maxSeq) {
        maxSeq = ev.seq + 1;
      }
      const targetKind = ev && typeof ev.kind === "string" && EDM.adapters.has(ev.kind)
        ? ev.kind
        : EDM.activeKind;
      const adapter = EDM.adapters.get(targetKind);
      if (adapter && typeof adapter.onGameEvent === "function") {
        adapter.onGameEvent(ev);
      }
    }
    if (res && typeof res.next_since === "number" && Number.isFinite(res.next_since) && res.next_since > maxSeq) {
      maxSeq = res.next_since;
    } else if (res && typeof res.since === "number" && Number.isFinite(res.since) && res.since > maxSeq) {
      maxSeq = res.since;
    }
    EDM.since = maxSeq;
    EDM.lastError = "";
    return res;
  } catch (e) {
    EDM.lastError = e && e.message ? e.message : String(e);
    throw e;
  } finally {
    EDM.pollInFlight = false;
  }
}

async function edModeToggleImpl(on) {
  const want = typeof on === "boolean" ? on : !EDM.on;
  if (want) {
    if (!edModeCanRun()) {
      edModeRenderUi();
      return { ok: false, error: "editor mode unavailable" };
    }
    if (EDM.on) return { ok: true, mode: EDM.mode };
    EDM.on = true;
    EDM.since = 0;
    EDM.lastError = "";
    edModeRenderUi();
    let turnedOn = false;
    try {
      await edModePost({ op: "on", mode: EDM.mode });
      turnedOn = true;
      EDM.needReset = true;
      await edModeSyncNow();
      edModeStartPoll();
      return { ok: true, on: true, mode: EDM.mode };
    } catch (e) {
      EDM.on = false;
      EDM.needReset = false;
      edModeStopPoll();
      EDM.lastError = e && e.message ? e.message : String(e);
      edModeRenderUi();
      if (turnedOn) {
        try {
          await edModePost({ op: "clear" });
        } catch {}
        try {
          await edModePost({ op: "off" });
        } catch {}
      }
      throw e;
    }
  }
  if (!EDM.on) {
    edModeRenderUi();
    return { ok: true, on: false, skipped: true };
  }
  EDM.on = false;
  EDM.dirty = false;
  EDM.needReset = false;
  edModeStopPoll();
  edModeRenderUi();
  let clearErr = null;
  try {
    await edModePost({ op: "clear" });
  } catch (e) {
    clearErr = e;
  }
  try {
    await edModePost({ op: "off" });
  } catch (e) {
    EDM.lastError = e && e.message ? e.message : String(e);
    throw e;
  }
  if (clearErr) {
    EDM.lastError = clearErr && clearErr.message ? clearErr.message : String(clearErr);
    throw clearErr;
  }
  return { ok: true, on: false };
}

function edModeToggle(on) {
  const run = () => edModeToggleImpl(on);
  const next = EDM.toggleChain.then(run, run);
  EDM.toggleChain = next.catch(() => {});
  return next;
}

async function edModeSetMode(mode) {
  if (!ED_MODES_RENDER.has(mode)) {
    throw new Error("mode must be bbox, static, or actor");
  }
  EDM.mode = mode;
  edModeRenderUi();
  if (!EDM.on) return { ok: true, mode: EDM.mode, skipped: true };
  return edModeSyncNow();
}

async function edModeClear() {
  if (!EDM.on) return { ok: false, skipped: true };
  return edModePost({ op: "clear" });
}

async function edModeOnMapChange(nextMap) {
  EDM.map = nextMap ? String(nextMap) : "";
  if (!EDM.on) return { ok: true, skipped: true };
  return edModeToggle(false);
}

function edModeRegister(kind, adapter) {
  if (!ED_MODES_KINDS.has(kind)) {
    throw new Error("unknown editor kind: " + kind);
  }
  if (!adapter || typeof adapter !== "object") {
    throw new Error("adapter must be an object");
  }
  EDM.adapters.set(kind, adapter);
  if (!EDM.activeKind) EDM.activeKind = kind;
  edModeRenderUi();
  return true;
}

function edModeSetActiveKind(kind) {
  if (kind && !ED_MODES_KINDS.has(kind)) {
    throw new Error("unknown editor kind: " + kind);
  }
  EDM.activeKind = kind || "";
  if (EDM.on) return edModeSyncNow();
  return Promise.resolve({ ok: true, skipped: true });
}

function edModeGetActiveKind() {
  return EDM.activeKind;
}

function edModeIsOn() {
  return EDM.on;
}

function edModeGetMode() {
  return EDM.mode;
}

function edModeBindDom() {
  const btn = edModeEl("edmode-btn");
  if (btn && typeof btn.addEventListener === "function") {
    btn.addEventListener("click", () => {
      edModeToggle().catch(() => {});
    });
  }
  const sel = edModeEl("edmode-select");
  if (sel && typeof sel.addEventListener === "function") {
    sel.addEventListener("change", () => {
      edModeSetMode(sel.value).catch(() => {});
    });
  }
  edModeRenderUi();
}

if (typeof window !== "undefined" && window) {
  window.EditorModes = {
    register: edModeRegister,
    setActiveKind: edModeSetActiveKind,
    getActiveKind: edModeGetActiveKind,
    isOn: edModeIsOn,
    getMode: edModeGetMode,
    setMode: edModeSetMode,
    toggle: edModeToggle,
    syncNow: edModeSyncNow,
    clear: edModeClear,
    onMapChange: edModeOnMapChange,
    pollOnce: edModePollOnce,
    refresh: edModeRenderUi,
  };
}

edModeBindDom();
