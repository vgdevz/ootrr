(function () {
  "use strict";
  let currentTab = "map";
  let graphLoaded = false;
  let graphReady = false;
  let graphState = "";
  let pendingGraphState = null;
  let pendingGraphCb = null;
  let lastAppliedHash = null;

  const byId = id => document.getElementById(id);
  const GRAPH_KEYS = new Set(["m", "g", "n", "f", "fm", "fg", "fe", "ff", "fk", "fs", "fd", "fv", "gate", "gv", "gm", "nb", "no", "c", "gd", "h", "d"]);

  function normalizeDataChecks(params) {
    const hp = new URLSearchParams();
    hp.set("sub", "data_checks");
    for (const [k, v] of params.entries()) {
      if (k !== "tab" && k !== "sub") hp.append(k, v);
    }
    return { tab: "logic", graph: "", params: hp, rewriteHash: "#tab=logic&" + hp.toString() };
  }

  function parseHash(raw) {
    let s = String(raw || "").replace(/^#/, "");
    if (!s) return { tab: "map", graph: "", params: new URLSearchParams() };
    const qm = s.indexOf("?");
    if (qm >= 0) {
      const head = s.slice(0, qm).toLowerCase(), tail = s.slice(qm + 1);
      if (head === "logic-graphs" || head === "graph" || head === "gate-graphs") {
        return { tab: "graph", graph: tail, params: new URLSearchParams(tail) };
      }
      if (head === "enemy-tables" || head === "data") {
        const dp = new URLSearchParams(tail);
        if ((dp.get("sub") || "").toLowerCase() === "checks") return normalizeDataChecks(dp);
        return { tab: "data", graph: "", params: dp };
      }
      if (head === "kills") {
        const p = new URLSearchParams(tail);
        p.set("sub", "kinds");
        p.set("goal", "kills");
        return { tab: "data", graph: "", params: p };
      }
    }
    if (s === "kills") {
      const p = new URLSearchParams();
      p.set("sub", "kinds");
      p.set("goal", "kills");
      return { tab: "data", graph: "", params: p };
    }
    const p = new URLSearchParams(s);
    const t = (p.get("tab") || "").toLowerCase();
    if (t === "graph") {
      const gp = new URLSearchParams(s);
      gp.delete("tab");
      return { tab: "graph", graph: gp.toString(), params: p };
    }
    if (t === "scores") {
      return { tab: "data", graph: "", params: new URLSearchParams("sub=ui_manager"), rewriteHash: "#tab=data&sub=ui_manager", legacyScores: true };
    }
    if (t === "data" && (p.get("sub") || "").toLowerCase() === "checks") {
      return normalizeDataChecks(p);
    }
    if (t === "data" || t === "flags" || t === "logic" || t === "recolor" || t === "settings" || t === "map") {
      return { tab: t, graph: "", params: p };
    }
    if (t === "deps") {
      const lp = new URLSearchParams(s);
      lp.set("sub", "deps");
      return { tab: "logic", graph: "", params: lp };
    }
    if ((p.get("ltab") || "").toLowerCase() === "settings") {
      return { tab: "settings", graph: "", params: p };
    }
    if (!p.has("map") && !p.has("cam")) {
      for (const k of p.keys()) {
        if (GRAPH_KEYS.has(k)) return { tab: "graph", graph: s, params: p };
      }
    }
    return { tab: "map", graph: "", params: p };
  }

  function writeHash(h, push) {
    const next = h ? (h.startsWith("#") ? h : "#" + h) : "";
    if (next === location.hash) { lastAppliedHash = next; return; }
    lastAppliedHash = next;
    const url = next || (location.pathname + location.search);
    try {
      if (push) history.pushState(null, "", url);
      else history.replaceState(null, "", url);
    } catch {
      try { location.hash = next; } catch {}
    }
  }

  function syncHash(push) {
    if (currentTab === "map") {
      if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.hashText) {
        writeHash(window.mapview.hashText(), push);
      } else {
        writeHash("#tab=map", push);
      }
      return;
    }
    if (currentTab === "graph") {
      writeHash(graphState ? "#tab=graph&" + graphState : "#tab=graph", push);
      return;
    }
    if (currentTab === "data") {
      const s = window.DataStudio && window.DataStudio.getHashParams ? window.DataStudio.getHashParams() : "";
      writeHash(s ? "#tab=data&" + s : "#tab=data", push);
      return;
    }
    if (currentTab === "flags") {
      const s = window.FlagsStudio && window.FlagsStudio.getHashParams ? window.FlagsStudio.getHashParams() : "";
      writeHash(s ? "#tab=flags&" + s : "#tab=flags", push);
      return;
    }
    if (currentTab === "logic") {
      const s = window.LogicEditor && window.LogicEditor.getHashParams ? window.LogicEditor.getHashParams() : "";
      writeHash(s ? "#tab=logic&" + s : "#tab=logic", push);
      return;
    }
    if (currentTab === "recolor") {
      const s = window.RecolorStudio && window.RecolorStudio.getHashParams ? window.RecolorStudio.getHashParams() : "";
      writeHash(s ? "#tab=recolor&" + s : "#tab=recolor", push);
      return;
    }
    if (currentTab === "settings") {
      writeHash("#tab=settings", push);
    }
  }

  function postGraph(op, s) {
    const f = byId("graph-frame");
    const w = f && f.contentWindow;
    if (!w) return;
    try { w.postMessage({ t: "ootrr-parent", v: 1, op, s: String(s || "") }, "*"); } catch {}
  }

  function closeMapPops() {
    document.querySelectorAll(".m-pop").forEach(p => { p.style.display = "none"; });
    document.querySelectorAll("#map-ribbon button[data-pop]").forEach(b => b.classList.remove("on"));
  }

  function toggleMapPop(btn) {
    const id = btn.dataset.pop, pop = byId(id);
    if (!pop) return;
    const wasOpen = pop.style.display === "block";
    closeMapPops();
    if (wasOpen) return;
    const r = btn.getBoundingClientRect();
    pop.style.display = "block";
    const w = pop.offsetWidth || 320;
    pop.style.top = Math.round(r.bottom + 4) + "px";
    pop.style.left = Math.max(8, Math.min(Math.round(r.left), window.innerWidth - w - 10)) + "px";
    btn.classList.add("on");
  }

  function showUiManagerFallback() {
    const gb = byId("dt-goalbar");
    if (gb) gb.style.display = "none";
    const tbl = byId("dt-table");
    if (tbl) tbl.style.display = "none";
    const ps = byId("panel-scores");
    if (ps) ps.style.display = "flex";
    if (window.ScoreWeights && window.ScoreWeights.open) window.ScoreWeights.open();
  }

  function switchTab(tab, opts) {
    opts = opts || {};
    if (tab === "scores") {
      switchTab("data", { skipHash: true, skipOpen: true });
      if (!opts.skipOpen) {
        if (window.DataStudio && window.DataStudio.open) window.DataStudio.open("ui_manager");
        else showUiManagerFallback();
      }
      if (!opts.skipHash) writeHash("#tab=data&sub=ui_manager", !!opts.push);
      return;
    }
    if (tab === "recolor" && window.LONGSHOT_MOD === false) tab = "map";
    currentTab = tab;
    closeMapPops();
    const tabs = ["map", "graph", "data", "flags", "logic", "recolor", "settings"];
    document.body.dataset.tab = tab;
    tabs.forEach(t => {
      const b = byId("tab-" + t), p = byId("panel-" + t);
      if (b) b.classList.toggle("on", t === tab);
      if (p) p.style.display = t === tab ? "flex" : "none";
    });
    if (tab !== "data") {
      const ps = byId("panel-scores");
      if (ps) ps.style.display = "none";
    }
    if (tab === "graph") ensureGraphFrame();
    if (tab === "data" && window.DataStudio && !opts.skipOpen) window.DataStudio.open();
    if (tab === "flags" && window.FlagsStudio && !opts.skipOpen) window.FlagsStudio.open();
    if (tab === "logic" && window.LogicEditor && !opts.skipOpen) window.LogicEditor.open();
    if (tab === "recolor" && window.RecolorStudio && !opts.skipOpen) window.RecolorStudio.open();
    if (tab === "map" && window.mapview && window.mapview.draw) {
      setTimeout(() => { window.dispatchEvent(new Event("resize")); window.mapview.draw(); }, 20);
    }
    if (!opts.skipHash) syncHash(!!opts.push);
  }

  function ensureGraphFrame(cb) {
    const f = byId("graph-frame");
    if (cb) pendingGraphCb = cb;
    if (!graphLoaded) {
      graphLoaded = true;
      f.addEventListener("load", () => {
        if (pendingGraphCb) { const fn = pendingGraphCb; pendingGraphCb = null; runOnBridge(fn); }
      }, { once: true });
      f.src = "/graph/logic-graphs.html";
      return;
    }
    if (pendingGraphCb && f.contentWindow && f.contentWindow.location && f.contentWindow.location.pathname.includes("logic-graphs")) {
      const fn = pendingGraphCb; pendingGraphCb = null; runOnBridge(fn);
    }
  }

  function runOnBridge(cb) {
    const f = byId("graph-frame");
    const w = f && f.contentWindow;
    if (!w) return;
    if (w.GraphBridge) { cb(w.GraphBridge); return; }
    w._pendingBridge = cb;
  }

  function applyHashRoute(raw, isInit) {
    const h = String(raw || "");
    if (!isInit && h === lastAppliedHash) return;
    lastAppliedHash = h;
    const r = parseHash(h);
    if (r.tab === "graph") {
      graphState = r.graph;
      switchTab("graph", { skipHash: true });
      if (graphReady) postGraph("link", r.graph);
      else { pendingGraphState = r.graph; ensureGraphFrame(); }
      return;
    }
    if (r.legacyScores) {
      switchTab("data", { skipHash: true, skipOpen: true });
      if (window.DataStudio && window.DataStudio.applyHash) window.DataStudio.applyHash(new URLSearchParams("sub=ui_manager"));
      else showUiManagerFallback();
      writeHash("#tab=data&sub=ui_manager", false);
      return;
    }
    if (r.tab === "data") {
      switchTab("data", { skipHash: true, skipOpen: true });
      if (window.DataStudio && window.DataStudio.applyHash) window.DataStudio.applyHash(r.params);
      else if (window.DataStudio) window.DataStudio.open();
      else if ((r.params.get("sub") || "").toLowerCase() === "ui_manager") showUiManagerFallback();
      return;
    }
    if (r.tab === "flags") {
      switchTab("flags", { skipHash: true, skipOpen: true });
      if (window.FlagsStudio && window.FlagsStudio.applyHash) window.FlagsStudio.applyHash(r.params);
      else if (window.FlagsStudio) window.FlagsStudio.open();
      return;
    }
    if (r.tab === "logic") {
      switchTab("logic", { skipHash: true, skipOpen: true });
      if (window.LogicEditor && window.LogicEditor.applyHash) window.LogicEditor.applyHash(r.params);
      else if (window.LogicEditor) window.LogicEditor.open();
      if (r.rewriteHash) writeHash(r.rewriteHash, false);
      return;
    }
    if (r.tab === "recolor") {
      switchTab("recolor", { skipHash: true, skipOpen: true });
      if (window.RecolorStudio && window.RecolorStudio.applyHash) window.RecolorStudio.applyHash(r.params);
      else if (window.RecolorStudio) window.RecolorStudio.open();
      return;
    }
    if (r.tab === "settings") {
      switchTab("settings", { skipHash: true });
      return;
    }
    switchTab("map", { skipHash: true });
    if (!isInit && window.mapview && window.mapview.applyMapHash) window.mapview.applyMapHash();
  }

  async function openMapActor(mapName, actorHash, opts) {
    opts = opts || {};
    switchTab("map", { push: true });
    if (!window.mapview) return;
    const mv = window.mapview;
    if (mapName && (!mv.S.map || (mv.S.map.name !== mapName && mv.S.map.area !== mapName))) {
      const target = (mv.S.maps || []).find(m => m.name === mapName) || (mv.S.maps || []).find(m => m.area === mapName);
      if (target) await mv.openMap(target.name, undefined, true);
    }
    if (actorHash) {
      const hStr = String(actorHash);
      const i = (mv.S.rows || []).findIndex(r => r.h === hStr);
      if (i >= 0) {
        if (typeof reveal === "function") reveal(i);
        mv.S.t = mv.S.rows[i].p.slice();
        mv.S.d = Math.min(mv.S.d || 30, 28);
        mv.select(i);
        syncHash(false);
        return;
      }
    }
    if (opts.pos && opts.pos.length === 3) {
      mv.S.t = opts.pos.slice();
      mv.S.d = Math.min(mv.S.d || 30, 28);
      mv.draw();
      syncHash(false);
    }
  }

  function openGraph(key, opts) {
    if (!graphReady) { graphState = ""; pendingGraphState = ""; }
    switchTab("graph", { push: true });
    ensureGraphFrame(b => b.openGroup(key, opts || {}));
  }

  function openGraphKind(kind) {
    if (!graphReady) { graphState = ""; pendingGraphState = ""; }
    switchTab("graph", { push: true });
    ensureGraphFrame(b => b.openKind(kind));
  }

  function openEventFlow(name) {
    if (!graphReady) { graphState = ""; pendingGraphState = ""; }
    switchTab("graph", { push: true });
    ensureGraphFrame(b => b.openEventFlow(name));
  }

  function openFlag(query) {
    switchTab("flags", { push: true, skipOpen: true });
    if (window.FlagsStudio) window.FlagsStudio.open(query);
  }

  function openData(sub, filter) {
    if (sub === "checks") {
      openLogic("data_checks", filter);
      return;
    }
    const isUiMgr = sub === "ui_manager";
    switchTab("data", { push: true, skipOpen: true, skipHash: isUiMgr });
    if (window.DataStudio) {
      if (isUiMgr) writeHash("#tab=data&sub=ui_manager", true);
      window.DataStudio.open(sub, filter);
    } else if (isUiMgr) {
      showUiManagerFallback();
      writeHash("#tab=data&sub=ui_manager", true);
    }
  }

  function openLogic(opts, filter) {
    if (typeof opts === "string") {
      const sub = opts;
      opts = filter !== undefined ? { sub, q: String(filter || "") } : { sub };
    } else {
      opts = opts || {};
    }
    const isChecks = opts.sub === "data_checks" && !(window.LogicEditor && window.LogicEditor.getHashParams);
    switchTab("logic", { push: true, skipOpen: true, skipHash: isChecks });
    if (isChecks) {
      const hp = new URLSearchParams();
      hp.set("sub", "data_checks");
      if (opts.q) hp.set("q", opts.q);
      writeHash("#tab=logic&" + hp.toString(), true);
    }
    if (window.LogicEditor) window.LogicEditor.open(opts);
    if (opts.dep && typeof depRoot === "function") depRoot(opts.dep);
  }

  function openRecolor(kind) {
    if (!window.LONGSHOT_MOD) return;
    switchTab("recolor", { push: true, skipOpen: true });
    if (window.RecolorStudio) window.RecolorStudio.open(kind ? { kind } : {});
  }

  function openScores() {
    openData("ui_manager");
  }

  window.addEventListener("message", ev => {
    const f = byId("graph-frame");
    if (!f || ev.source !== f.contentWindow) return;
    const m = ev.data;
    if (!m || typeof m !== "object" || m.t !== "ootrr-table" || m.v !== 1) return;
    if (m.op === "ready") {
      graphReady = true;
      const initStr = pendingGraphState !== null ? pendingGraphState : graphState;
      pendingGraphState = null;
      postGraph("init", initStr);
      if (pendingGraphCb) { const fn = pendingGraphCb; pendingGraphCb = null; runOnBridge(fn); }
      return;
    }
    if (m.op === "state") {
      graphState = String(m.s || "");
      if (currentTab === "graph") {
        writeHash(graphState ? "#tab=graph&" + graphState : "#tab=graph", !!m.push);
      }
    }
  });

  window.addEventListener("hashchange", () => applyHashRoute(location.hash, false));
  window.addEventListener("popstate", () => applyHashRoute(location.hash, false));

  window.DevTools = {
    switchTab,
    openMapActor,
    openGraph,
    openGraphKind,
    openEventFlow,
    openData,
    openFlag,
    openLogic,
    openRecolor,
    openScores,
    closeMapPops,
    syncHash,
    parseHashTab: raw => parseHash(raw).tab,
    currentTab: () => currentTab
  };

  document.addEventListener("DOMContentLoaded", () => {
    ["map", "graph", "data", "flags", "logic", "recolor", "settings"].forEach(t => {
      const b = byId("tab-" + t);
      if (b) b.addEventListener("click", () => switchTab(t, { push: true }));
    });
    document.querySelectorAll("#map-ribbon button[data-pop]").forEach(b => {
      b.addEventListener("click", e => { e.stopPropagation(); toggleMapPop(b); });
    });
    document.addEventListener("click", e => {
      if (!e.target.closest || (!e.target.closest(".m-pop") && !e.target.closest("#map-ribbon button[data-pop]"))) closeMapPops();
    });
    window.addEventListener("keydown", e => { if (e.key === "Escape") closeMapPops(); });
    const mapsEl = byId("maps");
    if (mapsEl) mapsEl.addEventListener("click", () => setTimeout(closeMapPops, 40));
    if (location.hash) applyHashRoute(location.hash, true);
  });
})();
