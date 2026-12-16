(function () {
  "use strict";
  const F = {
    loaded: false, loading: false,
    rows: [], types: {}, total: 0, named: 0, liveSource: "",
    q: "", filter: "all", sort: "name", asc: true,
    activeFlag: ""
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

  function syncHash(push) {
    if (window.DevTools && window.DevTools.currentTab() === "romfs" && window.DevTools.currentSub && window.DevTools.currentSub() === "flags") window.DevTools.syncHash(!!push);
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (F.q) p.set("q", F.q);
    if (F.filter && F.filter !== "all") p.set("filter", F.filter);
    if (F.activeFlag) p.set("flag", F.activeFlag);
    return p.toString();
  }

  async function ensureLoaded() {
    if (F.loaded || F.loading) return;
    F.loading = true;
    const st = byId("fl-status");
    if (st) st.textContent = "Indexing GameDataList, Logic, Banc, Challenges, and EventFlows...";
    try {
      const r = await fetch("/api/flags/summary", { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const j = await r.json();
      F.rows = j.rows || [];
      F.types = j.types || {};
      F.total = j.total || F.rows.length;
      F.named = j.named || 0;
      F.liveSource = j.live_source || "";
      F.loaded = true;
      renderMeta();
      render();
      if (F.activeFlag) loadDetail(F.activeFlag);
    } catch (e) {
      if (st) st.textContent = "Could not load flags: " + (e.message || e);
    } finally {
      F.loading = false;
    }
  }

  function renderMeta() {
    const box = byId("fl-meta");
    if (!box) return;
    box.replaceChildren(
      mk("span", { className: "dt-pill ok", textContent: F.total + " flags (" + F.named + " named)" }),
      mk("span", { className: "dt-pill dim", textContent: "Live: Longshot HTTP pending", title: "Real-time flag values will plug in once the Longshot HTTP server is available" })
    );
  }

  function passFilter(r) {
    if (F.filter === "named") return !!r.name;
    if (F.filter === "Bool") return r.ty === "Bool";
    if (F.filter === "BoolExp") return r.ty === "BoolExp";
    if (F.filter === "other") return r.ty !== "Bool" && r.ty !== "BoolExp";
    if (F.filter === "writers") return r.writers > 0;
    if (F.filter === "readers") return r.readers > 0;
    if (F.filter === "evflow") return (r.sources || []).includes("evflow");
    if (F.filter === "banc") return (r.sources || []).includes("banc");
    return true;
  }

  function renderChips() {
    const bar = byId("fl-chips");
    if (!bar) return;
    const chips = [
      ["all", "All (" + F.rows.length + ")"],
      ["named", "Named (" + F.named + ")"],
      ["Bool", "Bool (" + (F.types.Bool || 0) + ")"],
      ["BoolExp", "BoolExp (" + (F.types.BoolExp || 0) + ")"],
      ["other", "Int / Other"],
      ["writers", "Has Writers"],
      ["readers", "Has Readers"],
      ["evflow", "EventFlow"],
      ["banc", "Banc Actors"]
    ];
    bar.replaceChildren(...chips.map(([k, lbl]) => {
      const b = mk("button", { className: "dt-chip" + (F.filter === k ? " on" : ""), textContent: lbl });
      b.addEventListener("click", () => { F.filter = k; render(); syncHash(true); });
      return b;
    }));
  }

  function cmp(a, b) {
    if (typeof a === "number" && typeof b === "number") return a - b;
    return String(a || "").localeCompare(String(b || ""));
  }

  function render() {
    const wrap = byId("fl-table"), st = byId("fl-status");
    if (!wrap || !F.loaded) return;
    renderChips();
    const q = F.q.trim().toLowerCase();
    let rows = F.rows.filter(r => passFilter(r) && (!q || (r.name + " " + r.hex + " " + r.hash + " " + r.ty).toLowerCase().includes(q)));
    rows.sort((a, b) => {
      if (F.sort === "name") {
        const an = a.name || "~" + a.hex, bn = b.name || "~" + b.hex;
        return (F.asc ? 1 : -1) * an.localeCompare(bn);
      }
      return (F.asc ? 1 : -1) * cmp(a[F.sort], b[F.sort]);
    });
    const shown = rows.slice(0, 400);
    if (st) st.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " flags";
    const cols = [
      { k: "name", l: "Name / Hash" },
      { k: "ty", l: "Type" },
      { k: "default", l: "Default" },
      { k: "writers", l: "Writers" },
      { k: "readers", l: "Readers" },
      { k: "live", l: "Live" }
    ];
    const thead = mk("thead", {}, mk("tr", {}, ...cols.map(c => {
      const th = mk("th", { className: "sortable", textContent: c.l + (F.sort === c.k ? (F.asc ? " ▲" : " ▼") : "") });
      th.addEventListener("click", () => { if (F.sort === c.k) F.asc = !F.asc; else { F.sort = c.k; F.asc = c.k === "name"; } render(); });
      return th;
    })));
    const tbody = mk("tbody", {}, ...shown.map(r => {
      const key = r.name || r.hex;
      const tr = mk("tr", { className: F.activeFlag && (F.activeFlag === r.name || F.activeFlag === r.hex) ? "fl-sel" : "" },
        mk("td", {}, r.name ? mk("span", { textContent: r.name }) : mk("span", { className: "soft", textContent: r.hex })),
        mk("td", {}, mk("span", { className: "dt-pill " + (r.ty === "BoolExp" ? "mod" : r.ty === "Bool" ? "ok" : "dim"), textContent: r.ty })),
        mk("td", { textContent: r.default === null || r.default === undefined ? "" : String(r.default) }),
        mk("td", { textContent: r.writers ? String(r.writers) : "" }),
        mk("td", { textContent: r.readers ? String(r.readers) : "" }),
        mk("td", {}, mk("span", { className: "soft", textContent: r.live === null || r.live === undefined ? "—" : String(r.live) }))
      );
      tr.style.cursor = "pointer";
      tr.addEventListener("click", () => { F.activeFlag = key; render(); loadDetail(key); syncHash(true); });
      return tr;
    }));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  function refCard(r) {
    const act = [];
    if (r.kind === "banc" && r.map && r.actor_hash) {
      const b = mk("button", { className: "dt-btn hot", textContent: "Map" });
      b.addEventListener("click", () => window.DevTools.openMapActor(r.map, r.actor_hash));
      act.push(b);
    }
    if (r.kind === "logic" && r.graph_key) {
      const b = mk("button", { className: "dt-btn", textContent: "Graph" });
      b.addEventListener("click", () => window.DevTools.openGraph(r.graph_key));
      act.push(b);
    }
    if (r.kind === "evflow" && r.evflow) {
      const b = mk("button", { className: "dt-btn", textContent: "EventFlow" });
      b.addEventListener("click", () => window.DevTools.openEventFlow(r.evflow));
      act.push(b);
    }
    if (r.kind === "boolexp") {
      const b = mk("button", { className: "dt-btn", textContent: "Inspect" });
      b.addEventListener("click", () => { F.activeFlag = r.label; loadDetail(r.label); syncHash(true); });
      act.push(b);
    }
    return mk("div", { className: "fl-ref" },
      mk("div", {},
        mk("span", { className: "dt-pill dim", textContent: r.kind }),
        " ",
        mk("strong", { textContent: r.label }),
        mk("div", { className: "soft", textContent: r.detail })
      ),
      mk("div", { className: "dt-acts" }, ...act)
    );
  }

  async function loadDetail(key) {
    const box = byId("fl-detail");
    if (!box) return;
    box.replaceChildren(mk("div", { className: "soft", textContent: "Loading " + key + "..." }));
    try {
      const r = await fetch("/api/flags/detail?q=" + encodeURIComponent(key), { cache: "no-store" });
      if (!r.ok) throw new Error("Flag not found: " + key);
      const d = await r.json();
      const parts = [
        mk("h3", { textContent: d.name || d.hex }),
        mk("div", { className: "row" },
          mk("span", { className: "dt-pill ok", textContent: d.ty }),
          mk("span", { className: "dt-pill dim", textContent: d.hex + " (" + d.hash + ")" }),
          d.save ? mk("span", { className: "dt-pill mod", textContent: "saved" }) : null,
          mk("span", { className: "dt-pill dim", textContent: "Live: " + (d.live === null || d.live === undefined ? "pending Longshot" : String(d.live)) })
        )
      ];
      if (d.exp_op || (d.exp_args && d.exp_args.length)) {
        parts.push(mk("h3", { textContent: "BoolExp (" + (d.exp_op || "Expr") + ")" }));
        const args = mk("div", { className: "row" }, ...(d.exp_args || []).map(a => {
          const b = mk("button", { className: "dt-btn", textContent: a.name || a.hex });
          b.addEventListener("click", () => { F.activeFlag = a.name || a.hex; loadDetail(F.activeFlag); syncHash(true); });
          return b;
        }));
        parts.push(args);
      }
      parts.push(mk("h3", { textContent: "Writers (" + (d.writers || []).length + ")" }));
      if (d.writers && d.writers.length) parts.push(...d.writers.map(refCard));
      else parts.push(mk("div", { className: "soft", textContent: "No static writers found in Logic / EventFlows." }));

      parts.push(mk("h3", { textContent: "Readers (" + (d.readers || []).length + ")" }));
      if (d.readers && d.readers.length) parts.push(...d.readers.map(refCard));
      else parts.push(mk("div", { className: "soft", textContent: "No static readers found in Banc / Logic / EventFlows / Challenges." }));

      box.replaceChildren(...parts);
    } catch (e) {
      box.replaceChildren(mk("div", { className: "warn", textContent: e.message || String(e) }));
    }
  }

  function initFlagsTab() {
    const q = byId("fl-q"), clr = byId("fl-clear");
    if (q) q.addEventListener("input", () => { F.q = q.value; render(); syncHash(false); });
    if (clr) clr.addEventListener("click", () => { F.q = ""; F.filter = "all"; if (q) q.value = ""; render(); syncHash(false); });
  }

  window.FlagsStudio = {
    open: async function (flagQuery) {
      if (flagQuery) {
        F.activeFlag = String(flagQuery);
        F.q = String(flagQuery);
        const q = byId("fl-q");
        if (q) q.value = F.q;
      }
      await ensureLoaded();
      render();
      if (F.activeFlag) loadDetail(F.activeFlag);
      syncHash(false);
    },
    getHashParams,
    applyHash: async function (p) {
      F.q = p.get("q") || "";
      F.filter = p.get("filter") || "all";
      F.activeFlag = p.get("flag") || "";
      const q = byId("fl-q");
      if (q) q.value = F.q;
      await ensureLoaded();
      render();
      if (F.activeFlag) loadDetail(F.activeFlag);
    }
  };
  document.addEventListener("DOMContentLoaded", initFlagsTab);
})();
