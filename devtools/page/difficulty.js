(function () {
  "use strict";

  const SVG_NS = "http://www.w3.org/2000/svg";
  const EQ = { width: 1100, height: 420, padL: 52, padR: 34, padT: 30, padB: 50 };

  const OPTIONS = [
    { key: "off", label: "Off", note: "vanilla enemies", kind: "vanilla", color: null },
    { key: "very_easy", label: "Very Easy", note: "", kind: "weighted", color: "#22c55e" },
    { key: "easy", label: "Easy", note: "", kind: "weighted", color: "#38bdf8" },
    { key: "shuffle", label: "Shuffle", note: "exact same difficulty as vanilla", kind: "vanilla", color: null },
    { key: "hard", label: "Hard", note: "", kind: "weighted", color: "#f97316" },
    { key: "very_hard", label: "Very Hard", note: "", kind: "weighted", color: "#ec4899" },
    { key: "random", label: "Pure Random", note: "Dark Link is as likely as a Keese", kind: "random", color: "#94a3b8" }
  ];

  const WEIGHTED_OPTS = OPTIONS.filter(o => o.kind === "weighted");
  const WEIGHTED_KEYS = WEIGHTED_OPTS.map(o => o.key);

  const OPTION_ORDER = [
    "Off",
    "Very Easy",
    "Easy",
    "Shuffle (exact same difficulty as vanilla)",
    "Hard",
    "Very Hard",
    "Pure Random (Dark Link is as likely as a Keese)"
  ];

  const RANK_COLORS = [
    "#22c55e", "#4ade80", "#84cc16", "#eab308", "#f59e0b",
    "#f97316", "#ef4444", "#dc2626", "#a855f7", "#ec4899"
  ];

  const PRESETS = {
    "2x": {
      label: "0.5x / 0.75x / 1.5x / 2.0x",
      weights: {
        very_easy: { "1": 75, "2": 6, "3": 4, "4": 3, "5": 3, "6": 3, "7": 3, "8": 2, "9": 1, "10": 1 },
        easy: { "1": 45, "2": 20, "3": 14, "4": 10, "5": 8, "6": 7, "7": 6, "8": 4, "9": 2, "10": 1 },
        hard: { "1": 10, "2": 10, "3": 11, "4": 12, "5": 12, "6": 12, "7": 12, "8": 12, "9": 12, "10": 12 },
        very_hard: { "1": 4, "2": 5, "3": 6, "4": 8, "5": 10, "6": 11, "7": 13, "8": 16, "9": 20, "10": 24 }
      }
    },
    "25x": {
      label: "0.5x / 0.75x / 1.75x / 2.5x",
      weights: {
        very_easy: { "1": 75, "2": 6, "3": 4, "4": 3, "5": 3, "6": 3, "7": 3, "8": 2, "9": 1, "10": 1 },
        easy: { "1": 45, "2": 20, "3": 14, "4": 10, "5": 8, "6": 7, "7": 6, "8": 4, "9": 2, "10": 1 },
        hard: { "1": 6, "2": 7, "3": 8, "4": 9, "5": 10, "6": 11, "7": 12, "8": 13, "9": 14, "10": 15 },
        very_hard: { "1": 1, "2": 2, "3": 3, "4": 5, "5": 7, "6": 10, "7": 14, "8": 19, "9": 25, "10": 32 }
      }
    },
    "3x": {
      label: "0.5x / 0.75x / 2.0x / 3.0x",
      weights: {
        very_easy: { "1": 75, "2": 6, "3": 4, "4": 3, "5": 3, "6": 3, "7": 3, "8": 2, "9": 1, "10": 1 },
        easy: { "1": 45, "2": 20, "3": 14, "4": 10, "5": 8, "6": 7, "7": 6, "8": 4, "9": 2, "10": 1 },
        hard: { "1": 4, "2": 5, "3": 6, "4": 8, "5": 10, "6": 11, "7": 13, "8": 16, "9": 20, "10": 24 },
        very_hard: { "1": 1, "2": 1, "3": 1, "4": 2, "5": 3, "6": 6, "7": 12, "8": 24, "9": 40, "10": 65 }
      }
    },
    oldShipped: {
      label: "Old Shipped v2",
      weights: {
        very_easy: { "1": 90, "2": 55, "3": 34, "4": 21, "5": 13, "6": 8, "7": 5, "8": 3, "9": 2, "10": 1 },
        easy: { "1": 10, "2": 9, "3": 8, "4": 7, "5": 6, "6": 5, "7": 4, "8": 3, "9": 2, "10": 1 },
        hard: { "1": 1, "2": 2, "3": 3, "4": 4, "5": 5, "6": 6, "7": 7, "8": 8, "9": 9, "10": 10 },
        very_hard: { "1": 1, "2": 1, "3": 2, "4": 3, "5": 5, "6": 8, "7": 13, "8": 21, "9": 34, "10": 55 }
      }
    }
  };

  function mk(tag, props, ...kids) {
    const e = document.createElement(tag);
    if (props) {
      for (const [k, v] of Object.entries(props)) {
        if (k === "className") e.className = v;
        else if (k === "textContent") e.textContent = v;
        else if (k === "value") e.value = v;
        else if (k === "checked") e.checked = !!v;
        else if (k === "disabled") e.disabled = !!v;
        else if (k === "hidden") e.hidden = !!v;
        else if (k === "selected") e.selected = !!v;
        else if (k === "style" && typeof v === "object") Object.assign(e.style, v);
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

  function svgEl(tag, attrs, ...kids) {
    const e = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (k === "textContent") e.textContent = v;
        else if (k === "style" && typeof v === "object") Object.assign(e.style, v);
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

  function clampRank(v) {
    const n = Math.round(Number(v) || 5);
    return Math.max(1, Math.min(10, n));
  }

  function cloneWeights(src) {
    const out = {};
    const base = src || PRESETS["2x"].weights;
    for (const m of WEIGHTED_KEYS) {
      const row = (base && base[m]) || {};
      const next = {};
      for (let i = 1; i <= 10; i++) {
        const k = String(i);
        const n = Number(row[k]);
        next[k] = Number.isFinite(n) && n >= 0 ? Math.round(n) : 0;
      }
      out[m] = next;
    }
    return out;
  }

  function createState(data) {
    const kinds = Array.isArray(data && data.kinds) ? data.kinds : [];
    const savedRanks = {};
    for (const k of kinds) {
      savedRanks[k.id] = clampRank(k.rank);
    }
    const savedWeights = cloneWeights((data && (data.weights || data.defaults)) || PRESETS["2x"].weights);
    return {
      kinds,
      savedRanks,
      ranks: Object.assign({}, savedRanks),
      savedWeights,
      weights: cloneWeights(savedWeights),
      activeMode: "very_hard",
      yScale: "100",
      sort: "rank",
      search: "",
      pool: "in_goal",
      includeAllRanks: false,
      screenshotMode: false
    };
  }

  function getWeightsRow(weights, modeKey) {
    if (modeKey === "random") return [1, 1, 1, 1, 1, 1, 1, 1, 1, 1];
    const obj = (weights && weights[modeKey]) || {};
    return Array.from({ length: 10 }, (_, i) => Math.max(0, Number(obj[String(i + 1)]) || 0));
  }

  function getRankCounts(kinds, ranks) {
    const c = Array(10).fill(0);
    for (const e of kinds || []) {
      const r = ranks && Object.prototype.hasOwnProperty.call(ranks, e.id) ? ranks[e.id] : e.rank;
      if (r >= 1 && r <= 10) c[r - 1]++;
    }
    return c;
  }

  function getActiveVanillaPool(data, ranks, pool) {
    const vanilla = (data && data.vanilla) || {};
    const poolObj = vanilla[pool] || vanilla.in_goal || {};
    const byKind = poolObj.by_kind;
    if (byKind && typeof byKind === "object" && (Object.keys(byKind).length > 0 || !Array.isArray(poolObj.vanilla_spots))) {
      const byRank = Array(10).fill(0);
      let spots = 0;
      const allRanks = (data && data.all_kind_ranks) || {};
      for (const [kid, rawCount] of Object.entries(byKind)) {
        const count = Number(rawCount) || 0;
        const r = ranks && Object.prototype.hasOwnProperty.call(ranks, kid)
          ? ranks[kid]
          : (Object.prototype.hasOwnProperty.call(allRanks, kid) ? allRanks[kid] : 5);
        byRank[clampRank(r) - 1] += count;
        spots += count;
      }
      return { spots, byRank };
    }
    const byRank = Array.isArray(poolObj.vanilla_spots)
      ? Array.from({ length: 10 }, (_, i) => Number(poolObj.vanilla_spots[i]) || 0)
      : Array(10).fill(0);
    const spots = Number(poolObj.spots) || byRank.reduce((a, b) => a + b, 0);
    return { spots, byRank };
  }

  function getVanillaBaselineRow(counts, data, ranks, pool) {
    const { byRank } = getActiveVanillaPool(data, ranks, pool);
    const vanilla = (data && data.vanilla) || {};
    const poolObj = vanilla[pool] || vanilla.in_goal || {};
    const hasCounts = Array.isArray(counts) && counts.some(n => n > 0);
    const denom = hasCounts
      ? counts
      : (Array.isArray(poolObj.kinds_at_rank) ? poolObj.kinds_at_rank : Array(10).fill(0));
    return byRank.map((n, i) => (denom[i] > 0 ? n / denom[i] : 0));
  }

  function calcWeightedStats(weights, modeKey, counts, spots) {
    const w = getWeightsRow(weights, modeKey);
    const mass = (counts || Array(10).fill(0)).map((n, i) => (Number(n) || 0) * w[i]);
    const totalMass = mass.reduce((a, b) => a + b, 0) || 1;
    const probs = mass.map(m => m / totalMass);
    const mean = probs.reduce((acc, p, i) => acc + (i + 1) * p, 0);
    const variance = probs.reduce((acc, p, i) => acc + ((i + 1 - mean) ** 2) * p, 0);
    const sd = Math.sqrt(variance);
    const nSpots = Number(spots) || 0;
    const expTotal = nSpots * mean;
    const ci95 = 1.96 * Math.sqrt(nSpots) * sd;
    const r610Count = probs.slice(5).reduce((a, b) => a + b, 0) * nSpots;
    return {
      probs,
      mean,
      sd,
      expTotal,
      r610Count,
      lo: Math.round(expTotal - ci95),
      hi: Math.round(expTotal + ci95),
      low3: (probs[0] + probs[1] + probs[2]) * 100,
      top2: (probs[8] + probs[9]) * 100
    };
  }

  function calcVanillaStats(data, ranks, pool) {
    const { spots, byRank } = getActiveVanillaPool(data, ranks, pool);
    const total = spots || 1;
    const probs = byRank.map(n => n / total);
    const mean = probs.reduce((acc, p, i) => acc + (i + 1) * p, 0);
    const variance = probs.reduce((acc, p, i) => acc + ((i + 1 - mean) ** 2) * p, 0);
    const sd = Math.sqrt(variance);
    const expTotal = spots * mean;
    const r610Count = byRank.slice(5).reduce((a, b) => a + b, 0);
    return {
      spots,
      byRank,
      probs,
      mean,
      sd,
      expTotal,
      r610Count,
      low3: (probs[0] + probs[1] + probs[2]) * 100,
      top2: (probs[8] + probs[9]) * 100
    };
  }

  function rankToX(i) {
    return EQ.padL + (i / 9) * (EQ.width - EQ.padL - EQ.padR);
  }

  function weightToY(v, yMax) {
    const clamped = Math.max(0, Math.min(yMax, Number(v) || 0));
    return EQ.padT + (1 - clamped / yMax) * (EQ.height - EQ.padT - EQ.padB);
  }

  function yToWeight(ySvg, yMax) {
    const frac = 1 - (ySvg - EQ.padT) / (EQ.height - EQ.padT - EQ.padB);
    return Math.max(1, Math.min(yMax, Math.round(frac * yMax)));
  }

  function countChanges(kinds, savedRanks, ranks, savedWeights, weights) {
    let n = 0;
    for (const e of kinds || []) {
      if ((ranks && ranks[e.id]) !== (savedRanks && savedRanks[e.id])) n++;
    }
    for (const m of WEIGHTED_KEYS) {
      for (let i = 1; i <= 10; i++) {
        const k = String(i);
        const cur = Number(weights && weights[m] && weights[m][k]);
        const old = Number(savedWeights && savedWeights[m] && savedWeights[m][k]);
        if (cur !== old) n++;
      }
    }
    return n;
  }

  function buildExportObject(kinds, savedRanks, ranks, weights, includeAll) {
    const rankChanges = {};
    for (const e of kinds || []) {
      const r = ranks && Object.prototype.hasOwnProperty.call(ranks, e.id) ? ranks[e.id] : e.rank;
      const base = savedRanks && Object.prototype.hasOwnProperty.call(savedRanks, e.id) ? savedRanks[e.id] : e.rank;
      if (includeAll || r !== base) {
        rankChanges[e.id] = r;
      }
    }
    return {
      option_order: OPTION_ORDER.slice(),
      enemy_mode_weights: cloneWeights(weights),
      [includeAll ? "enemy_ranks" : "enemy_rank_changes"]: rankChanges
    };
  }

  function buildSavePayload(kinds, savedRanks, ranks, weights) {
    const changed = {};
    for (const e of kinds || []) {
      const r = ranks && Object.prototype.hasOwnProperty.call(ranks, e.id) ? ranks[e.id] : e.rank;
      const base = savedRanks && Object.prototype.hasOwnProperty.call(savedRanks, e.id) ? savedRanks[e.id] : e.rank;
      if (r !== base) changed[e.id] = r;
    }
    return {
      weights: cloneWeights(weights),
      ranks: changed
    };
  }

  function validateSaveWeights(weights) {
    for (const opt of WEIGHTED_OPTS) {
      const row = (weights && weights[opt.key]) || {};
      let sum = 0;
      for (let i = 1; i <= 10; i++) {
        const v = Number(row[String(i)]);
        if (!Number.isInteger(v) || v < 0) {
          return `${opt.label} rank ${i} weight must be a non-negative integer.`;
        }
        sum += v;
      }
      if (sum <= 0) {
        return `${opt.label} weights must sum to more than 0.`;
      }
    }
    return "";
  }

  function applyJsonText(raw, kinds, savedRanks, st) {
    try {
      const parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        return { ok: false, error: "JSON root must be an object" };
      }
      const weightsSrc = parsed.enemy_mode_weights || parsed;
      if (weightsSrc && typeof weightsSrc === "object" && !Array.isArray(weightsSrc)) {
        const aliases = { easier: "easy", harder: "hard", nightmare: "very_hard" };
        for (const [rawKey, row] of Object.entries(weightsSrc)) {
          const isCanon = WEIGHTED_KEYS.includes(rawKey);
          const aliasTarget = aliases[rawKey];
          const key = isCanon ? rawKey : (aliasTarget && !Object.prototype.hasOwnProperty.call(weightsSrc, aliasTarget) ? aliasTarget : null);
          if (key && row && typeof row === "object") {
            for (let i = 1; i <= 10; i++) {
              const k = String(i);
              const v = row[k];
              if (typeof v === "number" && Number.isFinite(v)) {
                st.weights[key][k] = Math.max(0, Math.round(v));
              }
            }
          }
        }
      }
      const rMap = parsed.enemy_ranks || parsed.enemy_rank_changes;
      if (rMap && typeof rMap === "object" && !Array.isArray(rMap)) {
        if (parsed.enemy_rank_changes && !parsed.enemy_ranks) {
          const resetRanks = {};
          for (const e of kinds || []) {
            resetRanks[e.id] = savedRanks && Object.prototype.hasOwnProperty.call(savedRanks, e.id) ? savedRanks[e.id] : clampRank(e.rank);
          }
          st.ranks = resetRanks;
        }
        for (const [id, r] of Object.entries(rMap)) {
          if (Object.prototype.hasOwnProperty.call(st.ranks, id) && Number.isInteger(r) && r >= 1 && r <= 10) {
            st.ranks[id] = r;
          }
        }
      }
      return { ok: true, error: "" };
    } catch (e) {
      return { ok: false, error: e && e.message ? e.message : "invalid JSON" };
    }
  }

  function filterAndSortKinds(kinds, ranks, sortMode, searchText) {
    const q = String(searchText || "").trim().toLowerCase();
    const list = (kinds || []).filter(e => {
      if (!q) return true;
      const r = ranks && Object.prototype.hasOwnProperty.call(ranks, e.id) ? ranks[e.id] : e.rank;
      const hay = `${e.name || ""} ${e.id || ""} ${(e.anchors || []).join(" ")} ${e.source || ""} r${r} ${r}`.toLowerCase();
      return hay.includes(q);
    });
    if (sortMode === "rank") {
      list.sort((a, b) => (ranks[a.id] - ranks[b.id]) || String(a.name).localeCompare(String(b.name)));
    } else if (sortMode === "rankDesc") {
      list.sort((a, b) => (ranks[b.id] - ranks[a.id]) || String(a.name).localeCompare(String(b.name)));
    } else if (sortMode === "name") {
      list.sort((a, b) => String(a.name).localeCompare(String(b.name)));
    } else if (sortMode === "anchor") {
      list.sort((a, b) =>
        (a.anchors || []).join(",").localeCompare((b.anchors || []).join(",")) ||
        (ranks[a.id] - ranks[b.id]) ||
        String(a.name).localeCompare(String(b.name))
      );
    }
    return list;
  }

  function buildMixBar(probs) {
    return mk(
      "div",
      { className: "eq-bar" },
      ...probs.map((p, i) => mk("span", {
        style: { width: `${(p * 100).toFixed(2)}%`, background: RANK_COLORS[i] },
        title: `R${i + 1}: ${(p * 100).toFixed(1)}%`
      }))
    );
  }

  const runtime = {
    loaded: false,
    loading: false,
    loadError: "",
    loadPromise: null,
    data: null,
    st: null,
    mountWrap: null,
    ui: null,
    draggingRank: null,
    dragYMax: 100,
    saving: false,
    exporting: false,
    actionMsg: "",
    actionKind: "",
    exportOut: "",
    jsonMsg: "✓ Synced",
    jsonOk: true
  };

  async function apiGetJson(url) {
    const r = await fetch(url, { cache: "no-store" });
    let body = null;
    try { body = await r.json(); } catch {}
    if (!r.ok) {
      throw new Error((body && body.error) || `HTTP ${r.status}`);
    }
    return body;
  }

  async function apiPostJson(url, payload) {
    const r = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    });
    let body = null;
    try { body = await r.json(); } catch {}
    if (!r.ok) {
      throw new Error((body && body.error) || `HTTP ${r.status}`);
    }
    return body;
  }

  function computeYMax() {
    if (runtime.draggingRank !== null) return runtime.dragYMax;
    const raw = runtime.st ? parseInt(runtime.st.yScale, 10) : 100;
    return Math.max(25, raw || 100);
  }

  function clientYToSvgY(svg, clientY) {
    if (typeof svg.getScreenCTM === "function") {
      const ctm = svg.getScreenCTM();
      if (ctm && ctm.d) return (clientY - ctm.f) / ctm.d;
    }
    const rect = typeof svg.getBoundingClientRect === "function" ? svg.getBoundingClientRect() : null;
    const h = rect && rect.height ? rect.height : EQ.height;
    const top = rect ? rect.top : 0;
    return ((clientY - top) / h) * EQ.height;
  }

  function updateWeightFromPointer(e) {
    if (runtime.draggingRank === null || !runtime.ui || !runtime.st) return;
    const ySvg = clientYToSvgY(runtime.ui.svg, e.clientY);
    const newVal = yToWeight(ySvg, runtime.dragYMax);
    const k = String(runtime.draggingRank);
    const mode = runtime.st.activeMode;
    if (runtime.st.weights[mode][k] !== newVal) {
      runtime.st.weights[mode][k] = newVal;
      renderAll({ rebuildInputs: true, rebuildEnemies: false, syncJson: true });
    }
  }

  function setActionStatus(msg, kind) {
    runtime.actionMsg = msg || "";
    runtime.actionKind = kind || "";
    if (!runtime.ui) return;
    runtime.ui.actionMsg.textContent = runtime.actionMsg;
    runtime.ui.actionMsg.className = "eq-status-msg" + (kind === "ok" ? " eq-status-ok" : kind === "err" ? " eq-status-err" : kind === "warn" ? " eq-status-warn" : "");
  }

  function setJsonStatus(msg, ok) {
    runtime.jsonMsg = msg;
    runtime.jsonOk = !!ok;
    if (!runtime.ui) return;
    runtime.ui.jsonStatus.textContent = msg;
    runtime.ui.jsonStatus.className = "eq-status-msg " + (ok ? "eq-status-ok" : "eq-status-warn");
    runtime.ui.jsonBox.classList.toggle("eq-json-err", !ok);
  }

  function saveTitle(data) {
    return data && data.data_source === "data_dir"
      ? "Save weights and changed enemy ranks to --data"
      : "Save weights and changed enemy ranks to modkit/data/";
  }

  function updateHeader() {
    if (!runtime.ui || !runtime.st || !runtime.data) return;
    const nKinds = runtime.st.kinds.length;
    const nChanges = countChanges(runtime.st.kinds, runtime.st.savedRanks, runtime.st.ranks, runtime.st.savedWeights, runtime.st.weights);
    const srcTag = runtime.data.weights_from_file ? "weights file" : "defaults";
    runtime.ui.subtitle.textContent = `${nKinds} placeable kinds · ${nChanges === 0 ? "0 changes" : `${nChanges} change${nChanges === 1 ? "" : "s"}`} · ${srcTag}`;
    runtime.ui.saveBtn.textContent = nChanges > 0 ? `Save (${nChanges})` : "Save";
    runtime.ui.saveBtn.title = saveTitle(runtime.data);
    runtime.ui.saveBtn.classList.toggle("on", nChanges > 0);
    runtime.ui.saveBtn.disabled = runtime.saving;
    runtime.ui.exportBtn.hidden = Boolean(runtime.data && runtime.data.can_export === false);
    runtime.ui.exportBtn.disabled = runtime.exporting;
    runtime.ui.resetBtn.disabled = runtime.saving || nChanges === 0;
    runtime.ui.reloadBtn.disabled = runtime.saving || runtime.loading;
  }

  function renderEqTabs() {
    if (!runtime.ui || !runtime.st || !runtime.data) return;
    const st = runtime.st;
    const counts = getRankCounts(st.kinds, st.ranks);
    const van = calcVanillaStats(runtime.data, st.ranks, st.pool);
    const activeStats = calcWeightedStats(st.weights, st.activeMode, counts, van.spots);
    const totRatio = (activeStats.expTotal / (van.expTotal || 1)).toFixed(2);
    const r6Ratio = (activeStats.r610Count / (van.r610Count || 1)).toFixed(2);

    const pills = WEIGHTED_OPTS.map(o => {
      const b = mk(
        "button",
        {
          className: "eq-tab" + (st.activeMode === o.key ? " active" : ""),
          style: { "--eq-tab-color": o.color },
          "data-mode": o.key
        },
        mk("span", { className: "eq-tab-dot", style: { background: o.color } }),
        o.label
      );
      b.addEventListener("click", () => {
        st.activeMode = o.key;
        renderAll({ rebuildInputs: true, rebuildEnemies: false, syncJson: false });
      });
      return b;
    });

    const legend = mk(
      "span",
      {
        className: "eq-legend-van",
        title: "Fixed vanilla spots per placeable kind at each rank (never moves when you drag handles)."
      },
      mk("span", { className: "eq-dash" }),
      "Vanilla baseline (fixed)"
    );

    const hud = mk(
      "div",
      { className: "eq-hud", id: "eq-hud" },
      mk("span", {}, mk("span", { className: "eq-hud-lbl", textContent: "Mean:" }), mk("strong", { textContent: activeStats.mean.toFixed(2) })),
      mk("span", {}, mk("span", { className: "eq-hud-lbl", textContent: "Total:" }), mk("strong", { textContent: Math.round(activeStats.expTotal).toLocaleString() }), " ", mk("span", { className: "soft", textContent: `(${totRatio}× van)` })),
      mk("span", {}, mk("span", { className: "eq-hud-lbl", textContent: "R6–10:" }), mk("strong", { textContent: String(Math.round(activeStats.r610Count)) }), " ", mk("span", { className: "soft", textContent: `(${r6Ratio}× van)` })),
      mk("span", {}, mk("span", { className: "eq-hud-lbl", textContent: "R1–3:" }), mk("strong", { textContent: `${activeStats.low3.toFixed(1)}%` })),
      mk("span", {}, mk("span", { className: "eq-hud-lbl", textContent: "R9–10:" }), mk("strong", { textContent: `${activeStats.top2.toFixed(1)}%` }))
    );

    runtime.ui.modeBar.replaceChildren(...pills, legend, hud);
  }

  function renderEqualizer() {
    if (!runtime.ui || !runtime.st || !runtime.data) return;
    const st = runtime.st;
    const svg = runtime.ui.svg;
    const yMax = computeYMax();
    const plotBottom = EQ.height - EQ.padB;
    const counts = getRankCounts(st.kinds, st.ranks);
    const van = calcVanillaStats(runtime.data, st.ranks, st.pool);
    const activeStats = calcWeightedStats(st.weights, st.activeMode, counts, van.spots);
    const nodes = [];

    for (let t = 0; t <= 5; t++) {
      const val = Math.round((yMax / 5) * t);
      const y = weightToY(val, yMax);
      nodes.push(svgEl("line", {
        x1: EQ.padL, y1: y.toFixed(1), x2: EQ.width - EQ.padR, y2: y.toFixed(1),
        stroke: "var(--eq-grid)", "stroke-width": "1"
      }));
      nodes.push(svgEl("text", {
        x: EQ.padL - 10, y: (y + 4).toFixed(1), "text-anchor": "end",
        fill: "var(--soft)", "font-size": "12", textContent: String(val)
      }));
    }

    const startDrag = (rankNum, e) => {
      if (e.preventDefault) e.preventDefault();
      runtime.dragYMax = computeYMax();
      runtime.draggingRank = rankNum;
      try { if (svg.setPointerCapture && e.pointerId !== undefined) svg.setPointerCapture(e.pointerId); } catch {}
      updateWeightFromPointer(e);
    };

    for (let i = 0; i < 10; i++) {
      const x = rankToX(i);
      const pct = (activeStats.probs[i] * 100).toFixed(1);
      nodes.push(svgEl("line", {
        x1: x.toFixed(1), y1: EQ.padT, x2: x.toFixed(1), y2: plotBottom,
        stroke: "var(--eq-grid)", "stroke-width": "1.5", "stroke-dasharray": "3 4"
      }));
      const track = svgEl("rect", {
        class: "eq-track", "data-rank": String(i + 1),
        x: (x - 36).toFixed(1), y: EQ.padT, width: "72", height: String(plotBottom - EQ.padT),
        fill: "transparent"
      });
      track.addEventListener("pointerdown", e => startDrag(i + 1, e));
      nodes.push(track);
      nodes.push(svgEl("text", {
        x: x.toFixed(1), y: EQ.height - 22, "text-anchor": "middle",
        fill: RANK_COLORS[i], "font-size": "14", "font-weight": "700", textContent: `R${i + 1}`
      }));
      nodes.push(svgEl("text", {
        x: x.toFixed(1), y: EQ.height - 6, "text-anchor": "middle",
        fill: "var(--soft)", "font-size": "11", textContent: `${pct}%`
      }));
    }

    for (const opt of WEIGHTED_OPTS) {
      if (opt.key === st.activeMode) continue;
      const row = getWeightsRow(st.weights, opt.key);
      const pts = row.map((v, i) => `${rankToX(i).toFixed(1)},${weightToY(v, yMax).toFixed(1)}`).join(" ");
      const vis = svgEl("polyline", {
        class: "eq-inactive-line", "data-mode": opt.key, points: pts,
        fill: "none", stroke: opt.color, "stroke-width": "2.5",
        "stroke-linejoin": "round", "stroke-linecap": "round", opacity: "0.35"
      });
      const hit = svgEl("polyline", {
        class: "eq-inactive-line", "data-mode": opt.key, points: pts,
        fill: "none", stroke: "transparent", "stroke-width": "14"
      });
      const pickMode = e => {
        if (e.stopPropagation) e.stopPropagation();
        st.activeMode = opt.key;
        renderAll({ rebuildInputs: true, rebuildEnemies: false, syncJson: false });
      };
      vis.addEventListener("pointerdown", pickMode);
      hit.addEventListener("pointerdown", pickMode);
      nodes.push(vis, hit);
    }

    const vanBase = getVanillaBaselineRow(counts, runtime.data, st.ranks, st.pool);
    const vanPts = vanBase.map((v, i) => `${rankToX(i).toFixed(1)},${weightToY(v, yMax).toFixed(1)}`).join(" ");
    nodes.push(svgEl("polyline", {
      class: "eq-vanilla-line", points: vanPts,
      fill: "none", stroke: "var(--text)", "stroke-width": "2.5",
      "stroke-dasharray": "8 6", "stroke-linejoin": "round", opacity: "0.75", "pointer-events": "none"
    }));
    for (let i = 0; i < 10; i++) {
      nodes.push(svgEl("circle", {
        class: "eq-vanilla-dot",
        cx: rankToX(i).toFixed(1), cy: weightToY(vanBase[i], yMax).toFixed(1), r: "3.8",
        fill: "var(--text)", opacity: "0.75", "pointer-events": "none"
      }));
    }

    const activeOpt = WEIGHTED_OPTS.find(o => o.key === st.activeMode) || WEIGHTED_OPTS[3];
    const activeRow = getWeightsRow(st.weights, st.activeMode);
    const activePts = activeRow.map((v, i) => [rankToX(i), weightToY(v, yMax)]);
    const lineStr = activePts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
    const areaStr = `${rankToX(0).toFixed(1)},${plotBottom} ${lineStr} ${rankToX(9).toFixed(1)},${plotBottom}`;

    nodes.push(svgEl("polygon", { points: areaStr, fill: activeOpt.color, opacity: "0.14" }));
    nodes.push(svgEl("polyline", {
      class: "eq-active-line", points: lineStr,
      fill: "none", stroke: activeOpt.color, "stroke-width": "4.5",
      "stroke-linejoin": "round", "stroke-linecap": "round"
    }));

    for (let i = 0; i < 10; i++) {
      const [x, y] = activePts[i];
      const v = activeRow[i];
      const isDrag = runtime.draggingRank === i + 1;
      const labelY = y < EQ.padT + 22 ? y + 24 : y - 16;
      const g = svgEl(
        "g",
        { class: "eq-handle", "data-rank": String(i + 1) },
        svgEl("circle", { cx: x.toFixed(1), cy: y.toFixed(1), r: "20", fill: "transparent" }),
        svgEl("circle", {
          cx: x.toFixed(1), cy: y.toFixed(1), r: isDrag ? "12" : "10",
          fill: activeOpt.color, stroke: "var(--panel)", "stroke-width": "2.5"
        }),
        svgEl("circle", { cx: x.toFixed(1), cy: y.toFixed(1), r: "3.2", fill: "#fff" }),
        svgEl("text", {
          x: x.toFixed(1), y: labelY.toFixed(1), "text-anchor": "middle",
          fill: "var(--text)", "font-size": "13", "font-weight": "700",
          stroke: "var(--eq-surface2)", "stroke-width": "4", "stroke-linejoin": "round",
          style: { paintOrder: "stroke" }, "pointer-events": "none", textContent: String(v)
        })
      );
      g.addEventListener("pointerdown", e => startDrag(i + 1, e));
      nodes.push(g);
    }

    svg.replaceChildren(...nodes);
  }

  function renderActiveInputs() {
    if (!runtime.ui || !runtime.st) return;
    const st = runtime.st;
    const row = getWeightsRow(st.weights, st.activeMode);
    const inputs = row.map((v, i) => {
      const k = String(i + 1);
      const dirty = Number(st.weights[st.activeMode][k]) !== Number(st.savedWeights[st.activeMode][k]);
      const inp = mk("input", {
        className: "eq-w-input" + (dirty ? " dirty" : ""),
        type: "number",
        min: "0",
        max: "999",
        value: String(v),
        "data-rank": k,
        title: `Rank ${k} weight`
      });
      inp.addEventListener("input", e => {
        const val = Math.max(0, parseInt(e.target.value, 10) || 0);
        st.weights[st.activeMode][k] = val;
        const isDirty = Number(st.weights[st.activeMode][k]) !== Number(st.savedWeights[st.activeMode][k]);
        inp.classList.toggle("dirty", isDirty);
        renderAll({ rebuildInputs: false, rebuildEnemies: false, syncJson: true });
      });
      return inp;
    });
    runtime.ui.inputsWrap.replaceChildren(...inputs);
  }

  function renderSummaryAndShares(counts) {
    if (!runtime.ui || !runtime.st || !runtime.data) return;
    const st = runtime.st;
    const van = calcVanillaStats(runtime.data, st.ranks, st.pool);
    const spots = van.spots;
    const sumRows = [];
    const shareRows = [];

    for (const opt of OPTIONS) {
      const dot = opt.color ? mk("span", { className: "eq-mode-dot", style: { background: opt.color } }) : null;
      const labelCell = mk(
        "td",
        {},
        dot,
        mk("strong", { textContent: opt.label }),
        opt.note ? mk("span", { className: "eq-mode-note", textContent: opt.note }) : null
      );
      const isWeighted = opt.kind === "weighted";
      const isActive = opt.key === st.activeMode;

      if (opt.kind === "vanilla") {
        sumRows.push(mk(
          "tr",
          {},
          labelCell,
          mk("td", { textContent: van.mean.toFixed(2) }),
          mk("td", {}, mk("strong", { textContent: Math.round(van.expTotal).toLocaleString() }), " ", mk("span", { className: "soft", textContent: "(1.00×)" })),
          mk("td", { className: "soft", textContent: "fixed" }),
          mk("td", {}, String(Math.round(van.r610Count)), " ", mk("span", { className: "soft", textContent: "(1.00×)" })),
          mk("td", { textContent: `${van.low3.toFixed(1)}%` }),
          mk("td", { textContent: `${van.top2.toFixed(1)}%` }),
          mk("td", {}, buildMixBar(van.probs))
        ));
        if (opt.key === "off") {
          shareRows.push(mk(
            "tr",
            {},
            mk("td", {}, mk("strong", { textContent: "Off / Shuffle" })),
            ...van.probs.map(p => mk("td", {}, `${(p * 100).toFixed(1)}% `, mk("span", { className: "soft", textContent: `(${Math.round(p * spots)})` })))
          ));
        }
      } else {
        const s = calcWeightedStats(st.weights, opt.key, counts, spots);
        const totRatio = (s.expTotal / (van.expTotal || 1)).toFixed(2);
        const r6Ratio = (s.r610Count / (van.r610Count || 1)).toFixed(2);
        const rowProps = isWeighted
          ? { className: "eq-row-clickable" + (isActive ? " eq-row-active" : ""), "data-mode": opt.key }
          : {};
        const sumTr = mk(
          "tr",
          rowProps,
          labelCell,
          mk("td", { textContent: s.mean.toFixed(2) }),
          mk("td", {}, mk("strong", { textContent: Math.round(s.expTotal).toLocaleString() }), " ", mk("span", { className: "soft", textContent: `(${totRatio}×)` })),
          mk("td", { textContent: `${s.lo.toLocaleString()}–${s.hi.toLocaleString()}` }),
          mk("td", {}, String(Math.round(s.r610Count)), " ", mk("span", { className: "soft", textContent: `(${r6Ratio}×)` })),
          mk("td", { textContent: `${s.low3.toFixed(1)}%` }),
          mk("td", { textContent: `${s.top2.toFixed(1)}%` }),
          mk("td", {}, buildMixBar(s.probs))
        );
        const shareTr = mk(
          "tr",
          rowProps,
          mk("td", {}, dot ? dot.cloneNode(true) : null, mk("strong", { textContent: opt.label })),
          ...s.probs.map(p => mk("td", {}, `${(p * 100).toFixed(1)}% `, mk("span", { className: "soft", textContent: `(${Math.round(p * spots)})` })))
        );
        if (isWeighted) {
          const selectRow = () => {
            st.activeMode = opt.key;
            renderAll({ rebuildInputs: true, rebuildEnemies: false, syncJson: false });
          };
          sumTr.addEventListener("click", selectRow);
          shareTr.addEventListener("click", selectRow);
        }
        sumRows.push(sumTr);
        shareRows.push(shareTr);
      }
    }

    runtime.ui.summaryBody.replaceChildren(...sumRows);
    runtime.ui.shareBody.replaceChildren(...shareRows);

    const ex = (runtime.data.vanilla && runtime.data.vanilla.excluded) || {};
    runtime.ui.scopeNote.textContent =
      `Filtered via goal-rules.json: excludes ${ex.boss || 0} bosses, ${ex.dream_world || 0} dream_world, ${ex.gold_skulltula || 0} gold_skulltulas, ${ex.scrub || 0} scrubs, and ${ex.named_exception || 0} named-exception spots.`;
    runtime.ui.rankCountsLabel.textContent = counts.map((n, i) => `R${i + 1}:${n}`).join(" · ");
  }

  function renderEnemies() {
    if (!runtime.ui || !runtime.st) return;
    const st = runtime.st;
    const list = filterAndSortKinds(st.kinds, st.ranks, st.sort, st.search);
    const total = st.kinds.length;
    runtime.ui.enemyTitle.textContent = list.length === total
      ? `All ${total} Placeable Enemies & Difficulty Grades`
      : `Placeable Enemies & Difficulty Grades (${list.length} of ${total})`;

    const rows = list.map(e => {
      const r = st.ranks[e.id];
      const base = st.savedRanks[e.id];
      const dirty = r !== base;
      const tip = `${e.id}\nAnchors: ${(e.anchors || []).join(", ")}\nMax/room: ${e.cap === null || e.cap === undefined ? "none" : e.cap}\nSaved rank: ${base}\nSource: ${e.source || "vanilla"}`;
      const sel = mk(
        "select",
        { className: `eq-rank-select eq-r${r}`, "data-id": e.id },
        ...Array.from({ length: 10 }, (_, i) => mk("option", {
          value: String(i + 1),
          selected: r === i + 1,
          textContent: String(i + 1)
        }))
      );
      sel.value = String(r);
      sel.addEventListener("change", ev => {
        st.ranks[e.id] = clampRank(ev.target.value);
        renderAll({ rebuildInputs: false, rebuildEnemies: true, syncJson: true });
      });
      return mk(
        "div",
        { className: "eq-enemy-row" + (dirty ? " dirty" : ""), title: tip },
        mk("span", { className: "eq-enemy-name", textContent: e.name || e.id }),
        dirty ? mk("span", { className: "eq-enemy-delta", textContent: `${base}→` }) : null,
        sel
      );
    });
    runtime.ui.enemyGrid.replaceChildren(...rows);
  }

  function renderJson() {
    if (!runtime.ui || !runtime.st) return;
    const st = runtime.st;
    const obj = buildExportObject(st.kinds, st.savedRanks, st.ranks, st.weights, st.includeAllRanks);
    runtime.ui.jsonBox.value = JSON.stringify(obj, null, 2);
    updateHeader();
    setJsonStatus("✓ Synced", true);
  }

  function renderAll(opts) {
    if (!runtime.st || !runtime.data) return;
    const cfg = Object.assign({ rebuildInputs: true, rebuildEnemies: true, syncJson: true }, opts || {});
    const counts = getRankCounts(runtime.st.kinds, runtime.st.ranks);
    updateHeader();
    renderEqTabs();
    renderEqualizer();
    if (cfg.rebuildInputs) renderActiveInputs();
    renderSummaryAndShares(counts);
    if (cfg.rebuildEnemies) renderEnemies();
    if (cfg.syncJson) renderJson();
  }

  function applyPreset(name) {
    if (!runtime.st || !runtime.data) return;
    if (name === "defaults") {
      runtime.st.weights = cloneWeights(runtime.data.defaults || PRESETS["2x"].weights);
    } else if (PRESETS[name]) {
      runtime.st.weights = cloneWeights(PRESETS[name].weights);
    }
    renderAll({ rebuildInputs: true, rebuildEnemies: false, syncJson: true });
  }

  function copyText(text, okMsg) {
    if (typeof navigator !== "undefined" && navigator.clipboard && navigator.clipboard.writeText) {
      Promise.resolve(navigator.clipboard.writeText(text)).then(
        () => setJsonStatus(okMsg, true),
        () => setJsonStatus("Clipboard blocked", false)
      );
      return;
    }
    setJsonStatus(okMsg, true);
  }

  function buildHandoverMarkdown() {
    const st = runtime.st;
    const obj = buildExportObject(st.kinds, st.savedRanks, st.ranks, st.weights, st.includeAllRanks);
    const counts = getRankCounts(st.kinds, st.ranks);
    const van = calcVanillaStats(runtime.data, st.ranks, st.pool);
    const poolLabel = st.pool === "in_goal" ? `in-goal (${van.spots} spots)` : `currently swappable (${van.spots} spots)`;
    const lines = [
      "### Enemy Difficulty Grade & Weight Tuning",
      "",
      `Baseline: ${poolLabel} via \`goal-rules.json\``,
      "",
      "Option order & labels:",
      "- Off",
      "- Very Easy (`very_easy`)",
      "- Easy (`easy`)",
      "- Shuffle: exact same difficulty as vanilla (`shuffle`)",
      "- Hard (`hard`)",
      "- Very Hard (`very_hard`)",
      "- Pure Random: Dark Link is as likely as a Keese (`random`)",
      "",
      `| Option | Mean Rank | Expected Total (${van.spots} spots) | R6–10 Count | R1–3 | R9–10 |`,
      "|---|---:|---:|---:|---:|---:|"
    ];
    for (const opt of OPTIONS) {
      if (opt.kind === "vanilla") {
        lines.push(`| ${opt.label} | ${van.mean.toFixed(2)} | ${Math.round(van.expTotal)} (1.00×) | ${Math.round(van.r610Count)} (1.00×) | ${van.low3.toFixed(1)}% | ${van.top2.toFixed(1)}% |`);
      } else {
        const s = calcWeightedStats(st.weights, opt.key, counts, van.spots);
        lines.push(`| ${opt.label} | ${s.mean.toFixed(2)} | ${Math.round(s.expTotal)} (${(s.expTotal / (van.expTotal || 1)).toFixed(2)}×) | ${Math.round(s.r610Count)} (${(s.r610Count / (van.r610Count || 1)).toFixed(2)}×) | ${s.low3.toFixed(1)}% | ${s.top2.toFixed(1)}% |`);
      }
    }
    lines.push("", "```json", JSON.stringify(obj, null, 2), "```");
    return lines.join("\n");
  }

  async function saveChanges() {
    if (!runtime.st || !runtime.data || runtime.saving) return null;
    const err = validateSaveWeights(runtime.st.weights);
    if (err) {
      setActionStatus(err, "err");
      return null;
    }
    const payload = buildSavePayload(runtime.st.kinds, runtime.st.savedRanks, runtime.st.ranks, runtime.st.weights);
    const sentWeights = cloneWeights(payload.weights);
    const sentRanks = Object.assign({}, runtime.st.ranks);
    runtime.saving = true;
    updateHeader();
    setActionStatus("Saving to modkit data...", "warn");
    try {
      const res = await apiPostJson("/api/enemies/difficulty", payload);
      const nextSavedWeights = cloneWeights(res.weights || sentWeights);
      const weightsMatch = JSON.stringify(runtime.st.weights) === JSON.stringify(sentWeights);
      runtime.st.savedWeights = nextSavedWeights;
      if (weightsMatch) runtime.st.weights = cloneWeights(nextSavedWeights);
      runtime.data.weights_from_file = true;
      runtime.data.weights_error = null;
      runtime.data.weights = cloneWeights(nextSavedWeights);
      let ranksMatch = true;
      for (const k of runtime.st.kinds) {
        const snapR = sentRanks[k.id];
        if (runtime.st.ranks[k.id] !== snapR) ranksMatch = false;
        k.rank = snapR;
        runtime.st.savedRanks[k.id] = snapR;
        if (runtime.data.all_kind_ranks) runtime.data.all_kind_ranks[k.id] = snapR;
      }
      const nUpd = res.updated_ranks ? Object.keys(res.updated_ranks).length : Object.keys(payload.ranks).length;
      const rankNote = nUpd > 0 ? ` + ${nUpd} kind rank${nUpd === 1 ? "" : "s"}` : "";
      const rem = countChanges(runtime.st.kinds, runtime.st.savedRanks, runtime.st.ranks, runtime.st.savedWeights, runtime.st.weights);
      const tail = rem > 0 ? ` (${rem} in-flight edit${rem === 1 ? "" : "s"} kept unsaved)` : "";
      const msg = `Saved weights${rankNote}${res.weights_path ? ` (${res.weights_path})` : ""}${tail}`;
      setActionStatus(msg, rem > 0 ? "warn" : "ok");
      if (typeof toast === "function") toast(msg);
      renderAll({ rebuildInputs: weightsMatch, rebuildEnemies: ranksMatch, syncJson: weightsMatch && ranksMatch });
      return res;
    } catch (e) {
      setActionStatus(`Save failed: ${e && e.message ? e.message : String(e)}`, "err");
      return null;
    } finally {
      runtime.saving = false;
      updateHeader();
    }
  }

  async function exportData() {
    if (runtime.exporting) return null;
    runtime.exporting = true;
    runtime.exportOut = "";
    updateHeader();
    if (runtime.ui) {
      runtime.ui.exportOut.textContent = "";
      runtime.ui.exportOut.hidden = true;
    }
    setActionStatus("Running export & checker...", "warn");
    try {
      const j = await apiPostJson("/api/enemies/export", {});
      const part = (name, s) => {
        if (!s) return "";
        const code = s.code === null || s.code === undefined ? "none" : s.code;
        const lines = Array.isArray(s.lines) ? s.lines.join("\n") : "";
        return `${name} (exit ${code})\n${lines}\n`;
      };
      runtime.exportOut = `target ${j.target || ""}\n\n${part("Export", j.export)}\n${part("Checker", j.check)}`.trim();
      if (runtime.ui) {
        runtime.ui.exportOut.textContent = runtime.exportOut;
        runtime.ui.exportOut.hidden = !runtime.exportOut;
      }
      const ok = !!(j.export && j.export.code === 0 && j.check && j.check.code === 0);
      const dirty = runtime.st
        ? countChanges(runtime.st.kinds, runtime.st.savedRanks, runtime.st.ranks, runtime.st.savedWeights, runtime.st.weights)
        : 0;
      const dirtyNote = dirty > 0 ? ` (note: ${dirty} unsaved UI change${dirty === 1 ? "" : "s"} not saved before export)` : "";
      const msg = ok ? `Exported & checked cleanly${dirtyNote}` : `Export finished with errors, see details below${dirtyNote}`;
      setActionStatus(msg, ok ? "ok" : "err");
      if (typeof toast === "function") toast(msg);
      return j;
    } catch (e) {
      setActionStatus(`Export failed: ${e && e.message ? e.message : String(e)}`, "err");
      return null;
    } finally {
      runtime.exporting = false;
      updateHeader();
    }
  }

  function buildUI() {
    const st = runtime.st;
    const inGoalSpots = runtime.data && runtime.data.vanilla && runtime.data.vanilla.in_goal ? runtime.data.vanilla.in_goal.spots : 0;
    const swapSpots = runtime.data && runtime.data.vanilla && runtime.data.vanilla.swappable ? runtime.data.vanilla.swappable.spots : 0;

    const subtitle = mk("span", { className: "eq-subtitle", id: "eq-subtitle" });
    const saveBtn = mk("button", { id: "eq-save-btn", textContent: "Save", title: saveTitle(runtime.data) });
    const exportBtn = mk("button", { id: "eq-export-btn", textContent: "Export", title: "Run enemy_data.py export and check_enemy_data.py against the target worktree" });
    exportBtn.hidden = Boolean(runtime.data && runtime.data.can_export === false);
    const resetBtn = mk("button", { id: "eq-reset-btn", textContent: "Revert", title: "Discard unsaved edits and revert to loaded values" });
    const reloadBtn = mk("button", { id: "eq-reload-btn", textContent: "Reload", title: "Reload weights and ranks from disk" });
    const shotBtn = mk("button", { id: "eq-shot-btn", textContent: "Compact", title: "Hide JSON editor and presets for a compact view" });

    const actionMsg = mk("span", { id: "eq-action-msg", className: "eq-status-msg", textContent: runtime.actionMsg });
    const exportOut = mk("pre", { id: "eq-export-out", className: "eq-export-out", hidden: !runtime.exportOut, textContent: runtime.exportOut });

    const poolSelect = mk(
      "select",
      { id: "eq-pool-select" },
      mk("option", { value: "in_goal", selected: st.pool === "in_goal", textContent: `In-Goal vanilla (${inGoalSpots} spots)` }),
      mk("option", { value: "swappable", selected: st.pool === "swappable", textContent: `Currently swappable (${swapSpots} spots)` })
    );
    poolSelect.value = st.pool;

    const yScaleSelect = mk(
      "select",
      { id: "eq-yscale-select" },
      mk("option", { value: "25", selected: st.yScale === "25", textContent: "25" }),
      mk("option", { value: "50", selected: st.yScale === "50", textContent: "50" }),
      mk("option", { value: "100", selected: st.yScale === "100", textContent: "100 (fixed)" }),
      mk("option", { value: "200", selected: st.yScale === "200", textContent: "200" })
    );
    yScaleSelect.value = st.yScale;

    const modeBar = mk("div", { className: "eq-tabs", id: "eq-mode-bar" });
    const svg = svgEl("svg", { id: "eq-svg", viewBox: `0 0 ${EQ.width} ${EQ.height}` });
    const svgWrap = mk("div", { className: "eq-svg-wrap" }, svg);
    const inputsWrap = mk("div", { className: "eq-active-inputs", id: "eq-inputs" });

    const presetButtons = [
      ["defaults", "Canonical Defaults"],
      ["2x", PRESETS["2x"].label],
      ["25x", PRESETS["25x"].label],
      ["3x", PRESETS["3x"].label],
      ["oldShipped", PRESETS.oldShipped.label]
    ].map(([key, label]) => {
      const b = mk("button", { textContent: label });
      b.addEventListener("click", () => applyPreset(key));
      return b;
    });
    const presetsBar = mk("div", { className: "eq-presets" }, mk("span", { textContent: "Presets:" }), ...presetButtons);

    const eqCard = mk(
      "div",
      { className: "eq-card" },
      mk(
        "div",
        { className: "eq-card-title" },
        mk("span", {}, "Weight Equalizer ", mk("small", { textContent: "(drag handles up/down · click any curve to switch · dashed line = fixed vanilla spots/kind baseline)" })),
        mk(
          "div",
          { className: "eq-controls" },
          mk("label", { className: "soft" }, "Pool:", poolSelect),
          mk("label", { className: "soft" }, "Y-Max:", yScaleSelect)
        )
      ),
      modeBar,
      svgWrap,
      inputsWrap,
      presetsBar
    );

    const summaryBody = mk("tbody", { id: "eq-summary-body" });
    const scopeNote = mk("div", { className: "eq-scope-note", id: "eq-scope-note" });
    const summaryCard = mk(
      "div",
      { className: "eq-card" },
      mk("div", { className: "eq-card-title" }, mk("span", { textContent: "Total Difficulty Value Range" })),
      mk(
        "table",
        { className: "eq-table" },
        mk(
          "thead",
          {},
          mk(
            "tr",
            {},
            ...["Option", "Mean", "Expected Total", "Likely 95%", "R6–10 Count", "R1–3", "R9–10", "Mix"].map(h => mk("th", { textContent: h }))
          )
        ),
        summaryBody
      ),
      scopeNote
    );

    const rankCountsLabel = mk("small", { id: "eq-rank-counts" });
    const shareBody = mk("tbody", { id: "eq-share-body" });
    const shareCard = mk(
      "div",
      { className: "eq-card" },
      mk(
        "div",
        { className: "eq-card-title" },
        mk("span", {}, "Expected Spawn Share % & Count per Rank ", mk("small", { textContent: "(count × weight / total mass; excludes spot-anchor & max_per_room filtering)" })),
        rankCountsLabel
      ),
      mk(
        "table",
        { className: "eq-table eq-share-matrix" },
        mk(
          "thead",
          {},
          mk("tr", {}, ...["Option", "R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8", "R9", "R10"].map(h => mk("th", { textContent: h })))
        ),
        shareBody
      )
    );

    const enemyTitle = mk("span", { textContent: `All ${st.kinds.length} Placeable Enemies & Difficulty Grades` });
    const enemySearch = mk("input", {
      id: "eq-enemy-q",
      type: "search",
      value: st.search,
      placeholder: "Filter enemies (name, ID, anchor, rank)..."
    });
    const sortSelect = mk(
      "select",
      { id: "eq-sort-select" },
      mk("option", { value: "rank", selected: st.sort === "rank", textContent: "Rank (1→10)" }),
      mk("option", { value: "rankDesc", selected: st.sort === "rankDesc", textContent: "Rank (10→1)" }),
      mk("option", { value: "name", selected: st.sort === "name", textContent: "Name (A→Z)" }),
      mk("option", { value: "anchor", selected: st.sort === "anchor", textContent: "Anchor" })
    );
    sortSelect.value = st.sort;
    const enemyGrid = mk("div", { id: "eq-enemy-grid", className: "eq-enemy-grid" });
    const enemyCard = mk(
      "div",
      { className: "eq-card" },
      mk(
        "div",
        { className: "eq-card-title" },
        mk("span", {}, enemyTitle, " ", mk("small", { textContent: "Click any rank badge to tweak · hover enemy for ID, anchors & room cap" })),
        mk(
          "div",
          { className: "eq-controls eq-hide-shot" },
          enemySearch,
          mk("label", { className: "soft" }, "Sort:", sortSelect)
        )
      ),
      enemyGrid
    );

    const includeAllChk = mk("input", { id: "eq-include-all", type: "checkbox", checked: st.includeAllRanks });
    const copyJsonBtn = mk("button", { id: "eq-copy-json-btn", className: "on", textContent: "Copy JSON" });
    const copyMdBtn = mk("button", { id: "eq-copy-md-btn", textContent: "Copy Handover Markdown" });
    const formatJsonBtn = mk("button", { id: "eq-format-json-btn", textContent: "Format JSON" });
    const jsonStatus = mk("span", { id: "eq-json-status", className: "eq-status-msg " + (runtime.jsonOk ? "eq-status-ok" : "eq-status-warn"), textContent: runtime.jsonMsg });
    const jsonBox = mk("textarea", { id: "eq-json-box", className: "eq-json-box", spellcheck: "false" });
    const jsonCard = mk(
      "div",
      { className: "eq-card eq-json-section" },
      mk(
        "div",
        { className: "eq-card-title" },
        mk("span", {}, "Live 2-Way JSON Config ", mk("small", { textContent: "(typing in the box updates the UI live)" })),
        mk(
          "div",
          { className: "eq-controls" },
          mk("label", { className: "soft" }, includeAllChk, ` Include all ${st.kinds.length} ranks`),
          copyJsonBtn,
          copyMdBtn,
          formatJsonBtn,
          jsonStatus
        )
      ),
      jsonBox
    );

    const header = mk(
      "div",
      { className: "eq-header" },
      mk("div", { className: "eq-title-wrap" }, mk("strong", { textContent: "Enemy Rando Difficulty Equalizer" }), " ", subtitle),
      mk("div", { className: "eq-controls" }, saveBtn, exportBtn, resetBtn, reloadBtn, shotBtn)
    );
    const actionBar = mk("div", { className: "eq-action-bar" }, actionMsg, exportOut);

    const root = mk(
      "div",
      { id: "eq-root", className: st.screenshotMode ? "eq-shot" : "" },
      header,
      actionBar,
      eqCard,
      summaryCard,
      shareCard,
      enemyCard,
      jsonCard
    );

    svg.addEventListener("pointermove", e => {
      if (runtime.draggingRank !== null) updateWeightFromPointer(e);
    });
    svg.addEventListener("pointerup", () => {
      if (runtime.draggingRank !== null) {
        runtime.draggingRank = null;
        renderEqualizer();
      }
    });
    svg.addEventListener("pointercancel", () => {
      if (runtime.draggingRank !== null) {
        runtime.draggingRank = null;
        renderEqualizer();
      }
    });

    yScaleSelect.addEventListener("change", e => {
      st.yScale = e.target.value;
      renderEqualizer();
    });
    poolSelect.addEventListener("change", e => {
      st.pool = e.target.value;
      renderEqTabs();
      renderEqualizer();
      renderSummaryAndShares(getRankCounts(st.kinds, st.ranks));
    });
    enemySearch.addEventListener("input", e => {
      st.search = e.target.value;
      renderEnemies();
    });
    sortSelect.addEventListener("change", e => {
      st.sort = e.target.value;
      renderEnemies();
    });
    includeAllChk.addEventListener("change", e => {
      st.includeAllRanks = !!e.target.checked;
      renderJson();
    });
    jsonBox.addEventListener("input", () => {
      const res = applyJsonText(jsonBox.value, st.kinds, st.savedRanks, st);
      if (res.ok) {
        renderAll({ rebuildInputs: true, rebuildEnemies: true, syncJson: false });
        setJsonStatus("✓ Live synced from JSON", true);
      } else {
        setJsonStatus("Editing… (invalid JSON)", false);
      }
    });
    formatJsonBtn.addEventListener("click", renderJson);
    copyJsonBtn.addEventListener("click", () => copyText(jsonBox.value, "✓ Copied JSON!"));
    copyMdBtn.addEventListener("click", () => copyText(buildHandoverMarkdown(), "✓ Copied Handover Markdown!"));
    saveBtn.addEventListener("click", saveChanges);
    exportBtn.addEventListener("click", exportData);
    resetBtn.addEventListener("click", () => {
      st.ranks = Object.assign({}, st.savedRanks);
      st.weights = cloneWeights(st.savedWeights);
      setActionStatus("Reverted unsaved changes.", "");
      renderAll({ rebuildInputs: true, rebuildEnemies: true, syncJson: true });
    });
    reloadBtn.addEventListener("click", () => reload());
    shotBtn.addEventListener("click", () => {
      st.screenshotMode = !st.screenshotMode;
      root.classList.toggle("eq-shot", st.screenshotMode);
      shotBtn.classList.toggle("on", st.screenshotMode);
    });

    runtime.ui = {
      root,
      subtitle,
      saveBtn,
      exportBtn,
      resetBtn,
      reloadBtn,
      shotBtn,
      actionMsg,
      exportOut,
      poolSelect,
      yScaleSelect,
      modeBar,
      svg,
      inputsWrap,
      summaryBody,
      shareBody,
      scopeNote,
      rankCountsLabel,
      enemyTitle,
      enemySearch,
      sortSelect,
      enemyGrid,
      includeAllChk,
      jsonBox,
      jsonStatus
    };
    return runtime.ui;
  }

  function renderLoadingState(wrap) {
    wrap.replaceChildren(
      mk(
        "div",
        { id: "eq-root" },
        mk("div", { className: "eq-card soft", textContent: "Loading enemy difficulty data..." })
      )
    );
  }

  function renderErrorState(wrap, message) {
    const retry = mk("button", { textContent: "Retry" });
    retry.addEventListener("click", () => {
      runtime.loaded = false;
      runtime.loading = false;
      runtime.loadError = "";
      runtime.loadPromise = null;
      render(wrap);
    });
    wrap.replaceChildren(
      mk(
        "div",
        { id: "eq-root" },
        mk(
          "div",
          { className: "eq-card" },
          mk("div", { className: "eq-status-err", textContent: `Could not load enemy difficulty data: ${message}` }),
          mk("div", { className: "row" }, retry)
        )
      )
    );
  }

  async function ensureLoaded() {
    if (runtime.loaded) return runtime.data;
    if (runtime.loadPromise) return runtime.loadPromise;
    runtime.loading = true;
    runtime.loadError = "";
    runtime.loadPromise = apiGetJson("/api/enemies/difficulty")
      .then(data => {
        runtime.data = data;
        runtime.st = createState(data);
        runtime.loaded = true;
        runtime.ui = null;
        return data;
      })
      .catch(err => {
        runtime.loadError = err && err.message ? err.message : String(err);
        throw err;
      })
      .finally(() => {
        runtime.loading = false;
        runtime.loadPromise = null;
      });
    return runtime.loadPromise;
  }

  function mountRendered(wrap) {
    if (!wrap) return;
    const ui = runtime.ui || buildUI();
    wrap.replaceChildren(ui.root);
    renderAll({ rebuildInputs: true, rebuildEnemies: true, syncJson: true });
    if (runtime.actionMsg) setActionStatus(runtime.actionMsg, runtime.actionKind);
    else if (runtime.data && runtime.data.weights_error) setActionStatus(`Invalid weights file (loaded defaults): ${runtime.data.weights_error}`, "warn");
  }

  async function render(wrap) {
    if (!wrap) return;
    runtime.mountWrap = wrap;
    if (runtime.loaded && runtime.st && runtime.data) {
      mountRendered(wrap);
      return;
    }
    renderLoadingState(wrap);
    try {
      await ensureLoaded();
      if (runtime.mountWrap === wrap && runtime.loaded) {
        mountRendered(wrap);
      }
    } catch (e) {
      if (runtime.mountWrap === wrap) {
        renderErrorState(wrap, e && e.message ? e.message : String(e));
      }
    }
  }

  async function reload() {
    const prevRoot = runtime.ui && runtime.ui.root;
    const wrap = runtime.mountWrap || (typeof document !== "undefined" ? document.getElementById("dt-table") : null);
    const diffBtn = typeof document !== "undefined" && typeof document.querySelector === "function"
      ? document.querySelector('#dt-subtabs button[data-sub="enemy_rando_difficulty"]')
      : null;
    const isActive = diffBtn
      ? diffBtn.classList.contains("on")
      : !!(wrap && prevRoot && (!wrap.children || Array.from(wrap.children).includes(prevRoot)));
    runtime.loaded = false;
    runtime.loading = false;
    runtime.loadError = "";
    runtime.loadPromise = null;
    runtime.ui = null;
    runtime.draggingRank = null;
    if (wrap && isActive) {
      return render(wrap);
    }
    return null;
  }

  const api = {
    render,
    reload,
    OPTIONS,
    WEIGHTED_OPTS,
    WEIGHTED_KEYS,
    OPTION_ORDER,
    RANK_COLORS,
    PRESETS,
    createState,
    cloneWeights,
    getWeightsRow,
    getRankCounts,
    getActiveVanillaPool,
    getVanillaBaselineRow,
    calcWeightedStats,
    calcVanillaStats,
    rankToX,
    weightToY,
    yToWeight,
    countChanges,
    buildExportObject,
    buildSavePayload,
    validateSaveWeights,
    applyJsonText,
    filterAndSortKinds,
    saveChanges,
    exportData,
    _runtime: runtime
  };

  if (typeof window !== "undefined") window.DifficultyTab = api;
  if (typeof globalThis !== "undefined") globalThis.DifficultyTab = api;
})();
