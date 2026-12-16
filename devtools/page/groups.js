(function () {
  "use strict";
  const G = {
    loaded: false,
    pending: null,
    rows: [],
    sources: {},
    q: "",
    map: "",
    scope: "all",
    sort: "",
    asc: true,
    helpOpen: false
  };
  const SCOPES = ["all", "enemies", "gates"];
  const HELP = {
    reads: [
      { code: "RomFS" }, " (Banc ", { code: "AiGroups" }, ", active ", { code: "--mod" }, "), ",
      { code: "<longshot_mod>/data/gates.json" }
    ],
    writes: ["Read-only"]
  };
  const byId = id => document.getElementById(id);
  const mk = (tag, props, ...kids) => {
    const e = document.createElement(tag);
    if (props) for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (v !== null && v !== undefined) e.setAttribute(k, v);
    }
    for (const c of kids) if (c !== null && c !== undefined) e.append(typeof c === "string" ? document.createTextNode(c) : c);
    return e;
  };

  function btn(text, cls, fn, title) {
    const b = mk("button", { className: cls, textContent: text, title: title || "" });
    b.addEventListener("click", e => { e.stopPropagation(); fn(); });
    return b;
  }

  function isInside(node, root) {
    let cur = node;
    while (cur) {
      if (cur === root) return true;
      cur = cur.parentNode || cur.parent || null;
    }
    return false;
  }

  function cmp(a, b) {
    if (typeof a === "number" && typeof b === "number") return a - b;
    return String(a || "").localeCompare(String(b || ""));
  }

  function stem(r) {
    return (r.stem !== undefined && r.stem !== null ? r.stem : r.logic) || "";
  }

  function actors(r) {
    return r.actors !== undefined && r.actors !== null ? r.actors : (r.refs !== undefined && r.refs !== null ? r.refs : 0);
  }

  function graphKey(r) {
    return r.graph_key || r.key || "";
  }

  function hasEnemies(r) {
    if (r.has_enemies !== undefined) return !!r.has_enemies;
    if (r.enemy_count !== undefined) return Number(r.enemy_count) > 0;
    return !!(r.enemies && String(r.enemies).trim());
  }

  function passScope(r) {
    if (G.scope === "enemies") return hasEnemies(r);
    if (G.scope === "gates") return !!r.in_gates;
    return true;
  }

  function normScope(raw) {
    const s = String(raw || "").toLowerCase();
    if (s === "has_enemies") return "enemies";
    if (s === "in_gates") return "gates";
    return SCOPES.includes(s) ? s : "all";
  }

  const COLS = [
    { k: "map", l: "Map", val: r => r.map || "" },
    { k: "stem", l: "Logic Module", val: stem },
    { k: "enemies", l: "Enemies", val: r => r.enemies || "", fmt: r => (r.enemies ? String(r.enemies) : mk("span", { className: "soft", textContent: "—" })) },
    { k: "actors", l: "Actors", val: r => Number(actors(r)) || 0, fmt: r => String(actors(r)) },
    { k: "in_gates", l: "In Gates", val: r => (r.in_gates ? 1 : 0), fmt: r => mk("span", { className: "dt-pill " + (r.in_gates ? "ok" : "dim"), textContent: r.in_gates ? "yes" : "no" }) },
    { k: "_act", l: "Open in", nosort: true, fmt: r => {
      const gk = graphKey(r);
      return mk("div", { className: "dt-acts" },
        gk ? btn("Graph", "dt-btn hot", () => window.DevTools && window.DevTools.openGraph && window.DevTools.openGraph(gk, {}), "Open AiGroup in Graph") : null,
        btn("Map", "dt-btn", () => window.DevTools && window.DevTools.openMapActor && window.DevTools.openMapActor(r.map, "", {}), "Open this map in 3D Map")
      );
    } }
  ];

  function isActive() {
    const dt = typeof window !== "undefined" ? window.DevTools : null;
    return !!(dt && dt.currentTab() === "romfs" && dt.currentSub && dt.currentSub() === "groups");
  }

  function syncHash(push) {
    if (isActive()) window.DevTools.syncHash(!!push);
  }

  function helpText(parts) {
    return parts.map(p => (typeof p === "string" ? p : p.code)).join("");
  }

  function helpNodes(parts) {
    return parts.map(p => (typeof p === "string" ? p : mk("code", { textContent: p.code })));
  }

  function renderHelp() {
    const helpBtn = byId("rg-help-btn"), pop = byId("rg-help");
    if (!helpBtn || !pop) return;
    helpBtn.title = "Sources — Reads from: " + helpText(HELP.reads) + "; Writes to: " + helpText(HELP.writes);
    helpBtn.classList.toggle("on", G.helpOpen);
    pop.hidden = !G.helpOpen;
    if (!G.helpOpen) {
      pop.replaceChildren();
      return;
    }
    pop.replaceChildren(
      mk("h4", { textContent: "Sources" }),
      mk("ul", {},
        mk("li", {}, mk("b", { textContent: "Reads from: " }), ...helpNodes(HELP.reads)),
        mk("li", {}, mk("b", { textContent: "Writes to: " }), ...helpNodes(HELP.writes))
      )
    );
  }

  function renderSources() {
    const box = byId("rg-sources");
    if (!box) return;
    box.replaceChildren(
      mk("span", { className: "dt-pill ok", textContent: "romfs live" }),
      G.sources.mod ? mk("span", { className: "dt-pill mod", textContent: "mod: " + G.sources.mod }) : null
    );
  }

  function fillMaps() {
    const sel = byId("rg-map");
    if (!sel) return;
    const maps = new Set();
    G.rows.forEach(r => { if (r.map) maps.add(r.map); });
    sel.replaceChildren(mk("option", { value: "", textContent: "All maps" }), ...[...maps].sort().map(m => mk("option", { value: m, textContent: m })));
    sel.value = G.map;
  }

  function renderChips() {
    const box = byId("rg-chips");
    if (!box) return;
    const chips = [
      ["all", "All (" + G.rows.length + ")"],
      ["enemies", "Has Enemies (" + G.rows.filter(hasEnemies).length + ")"],
      ["gates", "In Gates (" + G.rows.filter(r => r.in_gates).length + ")"]
    ];
    box.replaceChildren(
      mk("span", { className: "dt-lbl", textContent: "Filter" }),
      ...chips.map(([k, label]) => {
        const b = mk("button", { className: "dt-chip" + (G.scope === k ? " on" : ""), textContent: label });
        b.addEventListener("click", () => { G.scope = k; render(); syncHash(true); });
        return b;
      })
    );
  }

  function render() {
    const wrap = byId("rg-table"), status = byId("rg-status");
    if (!wrap) return;
    renderHelp();
    if (!G.loaded) return;
    renderChips();
    const q = G.q.trim().toLowerCase();
    const rows = G.rows.filter(r => passScope(r) && (!G.map || r.map === G.map) && (!q || (stem(r) + " " + (r.map || "") + " " + (r.enemies || "") + " " + graphKey(r) + " " + (r.in_gates ? "in gates" : "")).toLowerCase().includes(q)));
    const col = COLS.find(c => c.k === G.sort && !c.nosort);
    if (col) rows.sort((a, b) => (G.asc ? 1 : -1) * cmp(col.val(a), col.val(b)));
    const shown = rows.slice(0, 400);
    const unit = rows.length === 1 ? "AiGroup" : "AiGroups";
    if (status) status.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " " + unit;
    const thead = mk("thead", {}, mk("tr", {}, ...COLS.map(c => {
      const th = mk("th", { textContent: c.l + (G.sort === c.k ? (G.asc ? " ▲" : " ▼") : "") });
      if (!c.nosort) {
        th.className = "sortable";
        th.addEventListener("click", () => {
          if (G.sort === c.k) G.asc = !G.asc;
          else { G.sort = c.k; G.asc = true; }
          render();
          syncHash(false);
        });
      }
      return th;
    })));
    const tbody = mk("tbody", {}, ...shown.map(r => mk("tr", {}, ...COLS.map(c => mk("td", {}, c.fmt ? c.fmt(r) : String(c.val(r)))))));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  async function fetchRows() {
    const status = byId("rg-status");
    if (status) status.textContent = "Loading AiGroups from romfs...";
    try {
      const r = await fetch("/api/tables/summary", { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const doc = await r.json();
      G.rows = doc.groups || [];
      G.sources = doc.sources || {};
      G.loaded = true;
      fillMaps();
      renderSources();
    } catch (e) {
      if (status) status.textContent = "Could not load AiGroups: " + (e.message || e);
    }
  }

  function ensureLoaded() {
    if (G.loaded) return Promise.resolve();
    if (!G.pending) {
      G.pending = fetchRows().finally(() => { G.pending = null; });
    }
    return G.pending;
  }

  function fillInputs() {
    const q = byId("rg-q"), mp = byId("rg-map");
    if (q) q.value = G.q;
    if (mp) mp.value = G.map;
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (G.scope !== "all") p.set("scope", G.scope);
    if (G.q) p.set("q", G.q);
    if (G.map) p.set("map", G.map);
    if (G.sort) { p.set("sort", G.sort); if (!G.asc) p.set("asc", "0"); }
    return p.toString();
  }

  async function applyHash(p) {
    G.scope = normScope(p.get("scope") || p.get("goal"));
    G.q = p.get("q") || "";
    G.map = p.get("map") || "";
    G.sort = p.get("sort") || "";
    G.asc = p.get("asc") !== "0";
    fillInputs();
    await ensureLoaded();
    fillInputs();
    render();
  }

  async function open(filter) {
    if (filter !== undefined) {
      G.q = String(filter || "");
      fillInputs();
    }
    await ensureLoaded();
    render();
    syncHash(false);
  }

  function reload() {
    G.loaded = false;
    if (!isActive()) return Promise.resolve();
    return ensureLoaded().then(render);
  }

  function closeHelp() {
    if (!G.helpOpen) return;
    G.helpOpen = false;
    renderHelp();
  }

  function init() {
    const q = byId("rg-q"), mp = byId("rg-map"), clr = byId("rg-clear");
    if (q) q.addEventListener("input", () => { G.q = q.value; render(); syncHash(false); });
    if (mp) mp.addEventListener("change", () => { G.map = mp.value; render(); syncHash(false); });
    if (clr) clr.addEventListener("click", () => {
      G.q = "";
      G.map = "";
      G.scope = "all";
      fillInputs();
      render();
      syncHash(false);
    });
    const helpBtn = byId("rg-help-btn"), helpPop = byId("rg-help");
    if (!helpBtn || !helpPop) return;
    renderHelp();
    helpBtn.addEventListener("click", e => {
      if (e && e.stopPropagation) e.stopPropagation();
      G.helpOpen = !G.helpOpen;
      renderHelp();
    });
    document.addEventListener("click", e => {
      const t = e && e.target;
      if (isInside(t, helpBtn) || isInside(t, helpPop)) return;
      closeHelp();
    });
    document.addEventListener("keydown", e => { if (e && e.key === "Escape") closeHelp(); });
  }

  window.GroupsStudio = { open, applyHash, getHashParams, reload };
  document.addEventListener("DOMContentLoaded", init);
})();
