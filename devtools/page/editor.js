(function () {
  "use strict";
  const E = {
    loaded: false, loading: false, sub: "edit",
    rows: [], files: [], regions: [], q: "", kind: "", file: "", ver: "", area: "",
    selected: new Set(), editing: null
  };
  const C = {
    loaded: false, loading: false, error: "",
    areas: [], rows: [], unread: [],
    q: "", area: "", scope: "locations", status: "needs", tol: "0.5",
    fetchedKey: "", active: null, cardSeq: 0
  };
  const V = {
    loaded: false, loading: false, error: "",
    mode: "mm", q: "", area: "", file: "",
    mismatches: [], unmatched: [], itemChoices: [], catalogLocations: [],
    active: null
  };
  const DC = {
    loaded: false, loading: false, error: "",
    rows: [], q: "", helpOpen: false
  };
  const DEFAULT_UNCOVERED_CATS = ["pot", "crate", "flying_pot", "beehive", "rock", "grass", "freestanding", "chest", "cow", "scrub", "gs"];
  const OPTIONAL_UNCOVERED_CATS = ["silver_rupee", "tree", "dig_soil", "rubble_prop", "gossip_stone", "shop_item"];
  const U = {
    on: false, loading: false, error: "", map: "", includeScenery: false,
    items: [], cats: new Set(DEFAULT_UNCOVERED_CATS),
    selectedHash: "", seq: 0, collapsed: false, createOpenHash: ""
  };
  const MV = {
    activeCard: null, activeMap: "", activeRow: null, activeCatRows: [],
    busy: false, statusMsg: ""
  };
  const RA = { open: false, from: "", to: "", busy: false, status: "", statusCls: "soft" };
  const byId = id => document.getElementById(id);
  const mk = (tag, props, ...kids) => {
    const e = document.createElement(tag);
    if (props) for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (k === "checked") e.checked = !!v;
      else if (k === "value") e.value = v;
      else if (v !== null && v !== undefined) e.setAttribute(k, v);
    }
    for (const c of kids) if (c !== null && c !== undefined) e.append(typeof c === "string" ? document.createTextNode(c) : c);
    return e;
  };
  const rowKey = r => r.file + "#" + r.idx;
  const usesWorldLogic = f => f === "locations.json" || f === "pots_catalog.json";
  let W_REGIONS = null;

  function ensureDatalists() {
    if (!document || !document.body || typeof document.body.append !== "function") return;
    let dlReg = byId("le-region-list");
    if (!dlReg) {
      dlReg = mk("datalist", { id: "le-region-list" });
      document.body.append(dlReg);
    }
    dlReg.replaceChildren(...(E.regions || []).map(r => mk("option", { value: r.name, textContent: r.file })));
  }

  function normKey(s) {
    return String(s || "").toLowerCase().replace(/[^a-z0-9]/g, "");
  }

  function regionFileFor(name) {
    const t = String(name || "").trim();
    if (!t) return "";
    const hit = (E.regions || []).find(r => r.name === t);
    return hit ? hit.file : "";
  }

  function defaultRegionForArea(area, folder) {
    const regs = E.regions || [];
    const aNorm = normKey(area);
    const fNorm = normKey(folder);
    const stemOf = f => String(f || "").split("/").pop().replace(/\.json$/i, "");
    if (aNorm) {
      const hit = regs.find(r => normKey(r.name) === aNorm)
        || regs.find(r => normKey(stemOf(r.file)) === aNorm)
        || regs.find(r => normKey(r.scene) === aNorm || normKey(r.dungeon) === aNorm);
      if (hit) return hit.name;
    }
    if (fNorm) {
      const hit = regs.find(r => normKey(stemOf(r.file)) === fNorm)
        || regs.find(r => normKey(r.name) === fNorm)
        || regs.find(r => normKey(r.scene) === fNorm || normKey(r.dungeon) === fNorm);
      if (hit) return hit.name;
    }
    return "";
  }

  async function loadWorldRegions() {
    if (W_REGIONS) return W_REGIONS;
    if ((E.regions || []).length) {
      W_REGIONS = E.regions.map(r => ({
        file: r.file || "",
        region: r.name || r.region || "",
        scene: r.scene || "",
        dungeon: r.dungeon || ""
      }));
      return W_REGIONS;
    }
    const r = await fetch("/api/logic/regions", { cache: "no-store" });
    const j = await r.json();
    if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
    W_REGIONS = j.regions || [];
    return W_REGIONS;
  }

  function suggestLogicRegion(areaName, folderName) {
    if (!areaName && !folderName) return { file: "", region: "" };
    const counts = new Map();
    E.rows.forEach(r => {
      if (r.file === "locations.json" && r.area === areaName && r.logic_region) {
        const k = (r.logic_file || "") + "\0" + r.logic_region;
        counts.set(k, (counts.get(k) || 0) + 1);
      }
    });
    let best = "";
    let bestN = 0;
    for (const [k, n] of counts.entries()) {
      if (n > bestN) { best = k; bestN = n; }
    }
    if (best) {
      const parts = best.split("\0");
      return { file: parts[0] || "", region: parts[1] || "" };
    }
    const defReg = defaultRegionForArea(areaName, folderName);
    if (defReg) return { file: regionFileFor(defReg), region: defReg };
    return { file: "", region: "" };
  }

  function buildRegionPicker(initFile, initRegion, onChange) {
    const filterInp = mk("input", { type: "text", placeholder: "Filter logic regions..." });
    const sel = mk("select");
    let curFile = initFile || regionFileFor(initRegion);
    let curRegion = initRegion || "";

    function renderOpts(list) {
      const q = filterInp.value.trim().toLowerCase();
      const filtered = (list || []).filter(r => !q || (r.region + " " + r.scene + " " + (r.dungeon || "") + " " + r.file).toLowerCase().includes(q));
      if (!curFile && curRegion) {
        const match = (list || []).find(r => r.region === curRegion);
        if (match) curFile = match.file || "";
      }
      const curKey = curRegion ? (curFile + "\0" + curRegion) : "";
      const opts = [mk("option", { value: "", textContent: "(pick a logic region)" })];
      let hasCur = !curRegion;
      filtered.forEach(r => {
        const key = (r.file || "") + "\0" + r.region;
        if (key === curKey || (!curFile && r.region === curRegion)) hasCur = true;
        const rawFile = r.file || "";
        const shortFile = rawFile.startsWith("logic/World/") ? rawFile.slice("logic/World/".length) : rawFile;
        opts.push(mk("option", { value: key, textContent: shortFile ? (r.region + " (" + shortFile + ")") : r.region }));
      });
      if (!hasCur && curRegion) {
        opts.splice(1, 0, mk("option", { value: curKey, textContent: curRegion }));
      }
      sel.replaceChildren(...opts);
      sel.value = curKey;
    }

    sel.addEventListener("change", () => {
      const v = sel.value;
      if (!v) { curFile = ""; curRegion = ""; }
      else { const p = v.split("\0"); curFile = p[0] || ""; curRegion = p[1] || ""; }
      if (onChange) onChange({ file: curFile, region: curRegion });
    });
    filterInp.addEventListener("input", () => {
      const source = W_REGIONS || (E.regions || []).map(r => ({ file: r.file || "", region: r.name || "", scene: r.scene || "", dungeon: r.dungeon || "" }));
      if (source.length) renderOpts(source);
    });

    const initialList = W_REGIONS || ((E.regions || []).length ? E.regions.map(r => ({ file: r.file || "", region: r.name || "", scene: r.scene || "", dungeon: r.dungeon || "" })) : []);
    renderOpts(initialList);
    if (!W_REGIONS) {
      loadWorldRegions().then(list => renderOpts(list)).catch(() => {});
    }

    return {
      node: mk("div", { className: "le-reg-pick" }, filterInp, sel),
      filterInp,
      sel,
      getValue: () => ({ file: curFile, region: curRegion }),
      setValue: (f, r) => {
        curFile = f || regionFileFor(r);
        curRegion = r || "";
        const source = W_REGIONS || (E.regions || []).map(x => ({ file: x.file || "", region: x.name || "", scene: x.scene || "", dungeon: x.dungeon || "" }));
        renderOpts(source);
      }
    };
  }

  function openLogicWindowFor(kind, id, region) {
    if (!id) return;
    if (window.LogicWindow && typeof window.LogicWindow.openFor === "function") {
      window.LogicWindow.openFor({ kind, id, label: id, region: region || "" });
    } else if (typeof lwOpenFor === "function") {
      lwOpenFor({ kind, id, label: id, region: region || "" });
    }
  }

  function saveError(r, j) {
    const e = new Error((j && j.error) || ("HTTP " + r.status));
    if (r.status === 409) {
      e.stale = true;
      E.loaded = false;
      C.loaded = false;
      V.loaded = false;
      if (e.message.toLowerCase().indexOf("reload") < 0) e.message += ". The data files changed on disk, reload the page and make the edit again";
    }
    return e;
  }

  async function ensureLoaded(force) {
    if ((E.loaded && !force) || E.loading) return;
    E.loading = true;
    const st = byId("le-status");
    if (st) st.textContent = "Loading repo data/ catalogs...";
    try {
      const r = await fetch("/api/editor/catalog", { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const j = await r.json();
      E.rows = j.rows || [];
      E.files = j.files || [];
      E.regions = j.regions || [];
      if (E.regions.length) {
        W_REGIONS = E.regions.map(rg => ({ file: rg.file || "", region: rg.name || "", scene: rg.scene || "", dungeon: rg.dungeon || "" }));
      }
      E.loaded = true;
      ensureDatalists();
      fillSelects();
      render();
      updateMapVerifiedCounter();
      if (RA.open) renderRenameAreaPanel();
    } catch (e) {
      if (st) st.textContent = "Catalog load failed: " + (e.message || e);
    } finally {
      E.loading = false;
    }
  }

  function fillSelects() {
    const kinds = new Set(), areas = new Set();
    E.rows.forEach(r => { if (r.kind) kinds.add(r.kind); if (r.area) areas.add(r.area); });
    const sortedAreas = [...areas].sort();
    const fk = byId("le-kind"), fa = byId("le-area"), ff = byId("le-file"), dl = byId("le-area-list");
    if (fk) { fk.replaceChildren(mk("option", { value: "", textContent: "All kinds" }), ...[...kinds].sort().map(k => mk("option", { value: k, textContent: k }))); fk.value = E.kind; }
    if (fa) { fa.replaceChildren(mk("option", { value: "", textContent: "All areas" }), ...sortedAreas.map(a => mk("option", { value: a, textContent: a }))); fa.value = E.area; }
    if (ff) { ff.replaceChildren(mk("option", { value: "", textContent: "All files" }), ...E.files.map(f => mk("option", { value: f, textContent: f }))); ff.value = E.file; }
    if (dl) { dl.replaceChildren(...sortedAreas.map(a => mk("option", { value: a }))); }
  }

  function showDanglingBanner(danglingRefs, apNotice) {
    const box = byId("le-dangling-banner");
    if (!box) return;
    const list = Array.isArray(danglingRefs) ? danglingRefs.filter(d => d && d.file && d.count > 0) : [];
    const note = typeof apNotice === "string" ? apNotice.trim() : "";
    if (!list.length && !note) {
      box.style.display = "none";
      box.replaceChildren();
      return;
    }
    const dismiss = mk("button", { textContent: "Dismiss" });
    dismiss.addEventListener("click", () => {
      box.style.display = "none";
      box.replaceChildren();
    });
    const parts = [];
    if (list.length) {
      const summary = list.map(d => d.file + " (" + d.count + ")").join(", ");
      parts.push(mk("b", { textContent: "Dangling references after rename:" }));
      parts.push(mk("span", { className: "le-dang-list", textContent: summary }));
    }
    if (note) {
      parts.push(mk("b", { textContent: "Archipelago note:" }));
      parts.push(mk("span", { className: "le-ap-note", textContent: note }));
    }
    parts.push(dismiss);
    box.style.display = "flex";
    box.replaceChildren(...parts);
  }

  function buildBatchAreaEdits(rows, areaText) {
    const area = String(areaText || "").trim();
    if (!area) return [];
    return (rows || []).map(r => ({ file: r.file, idx: r.idx, was: r.name, area }));
  }

  function areaSummary(rows) {
    const map = new Map();
    (rows || []).forEach(r => {
      if (!r || !r.area) return;
      let entry = map.get(r.area);
      if (!entry) {
        entry = { area: r.area, total: 0, byFile: new Map() };
        map.set(r.area, entry);
      }
      entry.total += 1;
      const f = r.file || "unknown";
      entry.byFile.set(f, (entry.byFile.get(f) || 0) + 1);
    });
    return [...map.values()]
      .sort((a, b) => a.area.localeCompare(b.area))
      .map(e => ({
        area: e.area,
        total: e.total,
        files: [...e.byFile.entries()].sort((a, b) => a[0].localeCompare(b[0])).map(([file, count]) => ({ file, count }))
      }));
  }

  async function submitRenameArea(fromArea, toArea) {
    const snap = { from: String(fromArea || "").trim(), to: String(toArea || "").trim() };
    if (!snap.from || !snap.to) {
      RA.status = "Select an existing area and enter a replacement name.";
      RA.statusCls = "warn";
      renderRenameAreaPanel();
      return null;
    }
    if (snap.from === snap.to) {
      RA.status = "Replacement area must differ from current area.";
      RA.statusCls = "warn";
      renderRenameAreaPanel();
      return null;
    }
    const bodyStr = JSON.stringify({ from: snap.from, to: snap.to });
    RA.busy = true;
    RA.status = "Renaming \"" + snap.from + "\" to \"" + snap.to + "\" across catalogs...";
    RA.statusCls = "soft";
    renderRenameAreaPanel();
    const st = byId("le-status");
    try {
      const r = await fetch("/api/editor/rename-area", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: bodyStr
      });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
      const fileSummary = (j.files || []).map(f => f.file + " (" + f.count + ")").join(", ");
      RA.status = "Renamed \"" + snap.from + "\" to \"" + snap.to + "\" (" + (j.updated || 0) + " row(s)" + (fileSummary ? " in " + fileSummary : "") + ")";
      RA.statusCls = "dt-pill ok";
      RA.from = "";
      RA.to = "";
      if (st) st.textContent = RA.status;
      C.loaded = false;
      V.loaded = false;
      await ensureLoaded(true);
      return j;
    } catch (e) {
      RA.status = "Rename area failed: " + (e.message || e);
      RA.statusCls = "warn";
      if (st) st.textContent = RA.status;
      return null;
    } finally {
      RA.busy = false;
      renderRenameAreaPanel();
    }
  }

  function renderRenameAreaPanel() {
    const box = byId("le-rename-area-panel");
    if (!box) return;
    if (!RA.open) {
      box.style.display = "none";
      box.replaceChildren();
      return;
    }
    box.style.display = "flex";
    const summary = areaSummary(E.rows);
    if (!RA.from && summary.length) RA.from = summary[0].area;
    if (RA.from && !summary.some(x => x.area === RA.from)) RA.from = summary.length ? summary[0].area : "";

    const sel = mk("select", { id: "le-ra-from" },
      ...summary.map(s => mk("option", { value: s.area, textContent: s.area + " (" + s.total + ")" }))
    );
    sel.value = RA.from;
    const inpTo = mk("input", { id: "le-ra-to", type: "text", list: "le-area-list", value: RA.to, placeholder: "Replacement area (e.g. Zora's River)" });
    const prev = mk("span", { id: "le-ra-preview", className: "soft" });

    function syncPreview() {
      const hit = summary.find(s => s.area === sel.value);
      if (!hit) {
        prev.textContent = "No matching rows.";
        return;
      }
      prev.textContent = "Will update " + hit.total + " row(s): " + hit.files.map(f => f.file + " (" + f.count + ")").join(", ");
    }
    sel.addEventListener("change", () => { RA.from = sel.value; syncPreview(); });
    inpTo.addEventListener("input", () => { RA.to = inpTo.value; });
    syncPreview();

    const submitBtn = mk("button", { id: "le-ra-submit", className: "on", textContent: "Rename Area" });
    submitBtn.disabled = RA.busy || !summary.length;
    submitBtn.addEventListener("click", () => submitRenameArea(sel.value, inpTo.value));

    const closeBtn = mk("button", { id: "le-ra-close", textContent: "Close" });
    closeBtn.addEventListener("click", () => { RA.open = false; RA.status = ""; renderRenameAreaPanel(); });

    const statusNode = RA.status ? mk("span", { className: RA.statusCls, textContent: RA.status }) : null;
    box.replaceChildren(
      mk("div", { className: "le-ra-row" },
        mk("b", { textContent: "Rename Area Everywhere:" }),
        mk("span", { className: "soft", textContent: "From" }),
        sel,
        mk("span", { className: "soft", textContent: "To" }),
        inpTo,
        submitBtn,
        closeBtn
      ),
      mk("div", { className: "le-ra-row" }, prev, statusNode)
    );
  }

  function filtered() {
    const q = E.q.trim().toLowerCase();
    return E.rows.filter(r => {
      if (E.kind && r.kind !== E.kind) return false;
      if (E.area && r.area !== E.area) return false;
      if (E.file && r.file !== E.file) return false;
      if (E.ver === "verified" && !r.verified) return false;
      if (E.ver === "unverified" && r.verified) return false;
      if (E.ver === "pooled" && r.status !== "pooled") return false;
      if (E.ver === "likely" && r.status !== "likely" && r.status !== "guess") return false;
      if (E.ver === "conf" && r.conf !== "item" && r.conf !== "forced") return false;
      if (E.ver === "retired" && !r.retired) return false;
      if (q && !(r.name + " " + r.area + " " + r.kind + " " + r.region + " " + r.rule + " " + (r.hashes || []).join(" ")).toLowerCase().includes(q)) return false;
      return true;
    });
  }

  function pillClass(st) {
    if (st === "retired") return "dt-pill warn";
    if (st === "verified") return "dt-pill ok";
    if (st === "pooled") return "dt-pill mod";
    if (st === "likely" || st === "guess") return "dt-pill warn";
    if (st === "item" || st === "forced") return "dt-pill mk";
    return "dt-pill dim";
  }

  function selectedRows() {
    const byK = new Map(E.rows.map(r => [rowKey(r), r]));
    return [...E.selected].map(k => byK.get(k)).filter(Boolean);
  }

  function updateBatchBar() {
    const bar = byId("le-batch"), cnt = byId("le-selcnt"), prev = byId("le-preview");
    const list = selectedRows();
    if (!bar) return;
    bar.style.display = list.length ? "flex" : "none";
    if (cnt) cnt.textContent = list.length + " selected";
    const pat = (byId("le-pat") && byId("le-pat").value.trim()) || "";
    const start = Math.max(0, parseInt((byId("le-start") && byId("le-start").value) || "1", 10) || 1);
    if (prev) {
      if (pat) {
        const sample = list.slice(0, 3).map((_, i) => pat + " " + (start + i)).join(", ") + (list.length > 3 ? ", ..." : "");
        prev.textContent = "Preview: " + sample;
      } else {
        prev.textContent = "Enter a base name to enumerate, or mark Verified / Unverified.";
      }
    }
  }

  async function postEdits(edits, msg) {
    const snapEdits = JSON.parse(JSON.stringify(edits || []));
    const hasName = snapEdits.some(e => e && typeof e.name === "string" && e.name.trim());
    const payload = hasName ? { edits: snapEdits, cascade: true } : { edits: snapEdits };
    const bodyStr = JSON.stringify(payload);
    const st = byId("le-status");
    if (st) st.textContent = "Saving " + snapEdits.length + " edit(s) to repo data/...";
    try {
      const r = await fetch("/api/editor/apply", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: bodyStr
      });
      const j = await r.json();
      if (!r.ok) throw saveError(r, j);
      if (st) st.textContent = (msg || "Saved") + " (" + j.updated + " row(s) in " + (j.files || []).join(", ") + ")";
      if ((j.dangling_refs && j.dangling_refs.length) || j.ap_notice) showDanglingBanner(j.dangling_refs, j.ap_notice);
      C.loaded = false;
      V.loaded = false;
      await ensureLoaded(true);
      return j;
    } catch (e) {
      if (e && e.stale) await ensureLoaded(true);
      if (st) st.textContent = "Save failed: " + (e.message || e);
      return null;
    }
  }

  function buildEditForm(row) {
    const isWorld = usesWorldLogic(row.file);
    const fName = mk("input", { type: "text", value: row.name || "" });
    const fArea = mk("input", { type: "text", value: row.area || "", list: "le-area-list" });
    const fKind = mk("input", { type: "text", value: row.kind || "" });
    const fConf = mk("select", {}, ...["", "item", "forced", "pool"].map(v => mk("option", { value: v, textContent: v || "(none)" })));
    fConf.value = row.conf || "";
    const fGrade = mk("select", {}, ...["", "confirmed", "likely", "guess"].map(v => mk("option", { value: v, textContent: v || "(none)" })));
    fGrade.value = row.grade || "";
    const fVer = mk("input", { type: "checkbox", checked: row.verified });
    const fVanilla = mk("input", { type: "text", value: row.vanilla || "" });
    const fItem = mk("input", { type: "text", value: row.item || "" });

    const initLogicFile = row.logic_file || "";
    const initLogicRegion = row.logic_region || row.region || "";
    const initLogicRule = row.logic_rule || row.rule || "";

    const fReg = isWorld ? null : mk("input", { type: "text", value: row.region || "", list: "le-region-list" });
    const fRule = isWorld ? null : mk("input", { type: "text", value: row.rule || "" });
    const logicPicker = isWorld ? buildRegionPicker(initLogicFile, initLogicRegion) : null;
    const fLogicRule = isWorld ? mk("textarea", { rows: "2", placeholder: "e.g. can_use(Bow) or can_use(Hookshot)" }) : null;
    if (fLogicRule) fLogicRule.value = initLogicRule;
    const fRemoveLogic = (isWorld && initLogicRule) ? mk("input", { type: "checkbox", checked: false }) : null;
    if (fRemoveLogic && fLogicRule) {
      fRemoveLogic.addEventListener("change", () => { fLogicRule.disabled = fRemoveLogic.checked; });
    }

    const canLogicWin = isWorld || row.file === "pots_remake.json" || row.file === "free_remake.json";
    const bLogicWin = canLogicWin ? mk("button", { type: "button", className: "dt-btn", textContent: "Open Logic Window" }) : null;
    if (bLogicWin) {
      bLogicWin.addEventListener("click", () => {
        const reg = logicPicker ? logicPicker.getValue().region : (fReg ? fReg.value.trim() : "");
        const lwKind = isWorld ? "location" : "remake";
        openLogicWindowFor(lwKind, fName.value.trim() || row.name, reg);
      });
    }

    const cbSyncVanilla = isWorld ? mk("input", { type: "checkbox", checked: true }) : null;
    const logicTargetLine = mk("div", { className: "soft" });
    logicTargetLine.textContent = isWorld
      ? ("Logic file: " + (initLogicFile || "(none)") + " | vanilla.json: " + (row.vanilla_json || "(none)"))
      : ("Region, rule, and vanilla are stored inline in " + row.file + " (not World JSON or vanilla.json).");

    const field = (label, inp) => mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: label }), inp);
    const nodes = [
      field("Name", fName),
      field("Area", fArea),
      field("Kind", fKind),
      mk("label", { className: "le-chk" }, fVer, "Verified / Confirmed"),
      field("Confidence (conf)", fConf),
      field("Grade", fGrade),
      field("Vanilla", fVanilla),
      field("Item Actor", fItem),
      ...(isWorld
        ? [
            field("Logic Region (World JSON)", logicPicker.node),
            field("Logic Rule (World JSON)", fLogicRule),
            fRemoveLogic ? mk("label", { className: "le-chk" }, fRemoveLogic, "Remove logic entry") : null
          ].filter(Boolean)
        : [field("Region", fReg), field("Rule", fRule)]),
      bLogicWin ? mk("div", { className: "row" }, bLogicWin) : null,
      logicTargetLine,
      isWorld ? mk("label", { className: "le-chk" }, cbSyncVanilla, "Update data/logic/vanilla.json") : null
    ].filter(Boolean);

    const collect = () => {
      const edit = {
        file: row.file,
        idx: row.idx,
        was: row.name,
        name: fName.value.trim(),
        area: fArea.value.trim(),
        kind: fKind.value.trim(),
        conf: fConf.value,
        grade: fGrade.value,
        verified: fVer.checked,
        vanilla: fVanilla.value.trim(),
        item: fItem.value.trim()
      };
      if (isWorld) {
        edit.sync_logic = true;
        edit.sync_vanilla = !!(cbSyncVanilla && cbSyncVanilla.checked);
        const rm = !!(fRemoveLogic && fRemoveLogic.checked);
        const lr = logicPicker.getValue();
        const rl = fLogicRule.value.trim();
        if (rm || (!rl && initLogicRule)) {
          edit.remove_logic = true;
        } else if (rl || lr.region) {
          edit.region = lr.region;
          edit.rule = rl || "True";
        }
      } else {
        edit.region = fReg.value.trim();
        edit.rule = fRule.value.trim();
      }
      return edit;
    };

    return { nodes, collect, fName };
  }

  function openEditDrawer(row) {
    E.editing = row;
    const box = byId("le-drawer");
    if (!box) return;
    if (!row) { box.style.display = "none"; return; }
    box.style.display = "flex";
    const form = buildEditForm(row);

    const saveBtn = mk("button", { className: "on", textContent: "Save to " + row.file });
    saveBtn.addEventListener("click", async () => {
      const edit = form.collect();
      const res = await postEdits([edit], "Updated " + (edit.name || row.name));
      if (res && E.editing && E.editing.file === row.file && E.editing.idx === row.idx) {
        const refreshed = E.rows.find(x => x.file === row.file && x.idx === row.idx);
        if (refreshed) openEditDrawer(refreshed);
      }
    });
    const closeBtn = mk("button", { textContent: "Close" });
    closeBtn.addEventListener("click", () => openEditDrawer(null));
    const mapBtn = mk("button", { className: "dt-btn hot", textContent: "Show on Map" });
    mapBtn.addEventListener("click", () => {
      if (row.hashes && row.hashes[0]) window.DevTools.openMapActor(row.folder || "", row.hashes[0], {});
      else { window.DevTools.switchTab("map"); if (typeof openCheck === "function") openCheck(row.name); }
    });
    const retireTarget = row.file === "locations.json" ? "pots_catalog.json" : row.file;
    const retireBtn = row.can_retire ? mk("button", { className: row.retired ? "dt-btn" : "dt-btn warn", textContent: row.retired ? "Unretire in " + retireTarget : "Retire in " + retireTarget }) : null;
    if (retireBtn) retireBtn.addEventListener("click", async () => {
      retireBtn.disabled = true;
      const st = byId("le-status");
      try {
        const res = await postRetire(row.file, row.name, !row.retired);
        if (st) st.textContent = (!row.retired ? "Retired " : "Unretired ") + row.name + " in " + (res.file || retireTarget);
        await ensureLoaded(true);
        const updated = E.rows.find(x => x.file === row.file && x.idx === row.idx);
        openEditDrawer(updated || null);
      } catch (e) {
        if (st) st.textContent = "Retire update failed: " + (e.message || e);
      } finally {
        retireBtn.disabled = false;
      }
    });
    box.replaceChildren(
      mk("div", { className: "le-dhead" }, mk("b", { textContent: "Edit location" }), mk("span", { className: "dt-pill dim", textContent: row.file + " #" + row.idx }), row.retired ? mk("span", { className: "dt-pill warn", textContent: "retired" }) : null, closeBtn),
      mk("div", { className: "le-dbody" },
        ...form.nodes,
        mk("div", { className: "soft", textContent: "Hashes: " + ((row.hashes || []).join(", ") || "(none)") }),
        mk("div", { className: "soft", textContent: "Evidence: " + ((row.ev || []).join(", ") || "(none)") }),
        mk("div", { className: "row" }, saveBtn, mapBtn, retireBtn)
      )
    );
  }

  function crossPillClass(st) {
    if (st === "linked") return "dt-pill ok";
    if (st === "split") return "dt-pill mod";
    if (st === "partial") return "dt-pill warn";
    return "dt-pill dim";
  }

  function fmtPos(p) {
    return Array.isArray(p) && p.length === 3 ? p.map(v => Number(v).toFixed(2)).join(", ") : "";
  }

  function copyText(text, btn) {
    if (typeof copy === "function") { copy(text, btn); return; }
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).catch(() => {});
  }

  function inferAge(files, currentAge, fileName) {
    const hasChild = files.some(f => /_Child_/i.test(f));
    const hasAdult = files.some(f => /_Adult_/i.test(f));
    if (hasChild && hasAdult) {
      if (fileName === "pots_catalog.json" || (currentAge && currentAge.includes(","))) return "adult,child";
      return "both";
    }
    if (hasChild) return "child";
    if (hasAdult) return "adult";
    return currentAge || "";
  }

  function inferKindAndVia(gyaml) {
    const g = String(gyaml || "");
    if (g.startsWith("Obj_Pot_") || g.startsWith("Obj_ShadowTemple_SkullPot_") || g.startsWith("Obj_Gerudo_HorsebackArcheryPot_") || g.startsWith("Obj_GoronCity_LargePot_") || g.startsWith("Obj_Kakariko_CookingPot_")) return { kind: "pot", via: "drop", file: "pots_catalog.json" };
    if (g.startsWith("Enemy_FlyingPot_")) return { kind: "flying_pot", via: "drop", file: "pots_catalog.json" };
    if (g.startsWith("Obj_BrokenBox_")) return { kind: "crate", via: "drop", file: "pots_catalog.json" };
    if (g.startsWith("Obj_Kokiri_Beehive")) return { kind: "beehive", via: "drop", file: "pots_catalog.json" };
    if (g.startsWith("Obj_TBox_") || g.startsWith("TBox_") || g.startsWith("Obj_HrlCity_Shop_TBox_")) return { kind: "chest", via: "drop", file: "locations.json" };
    if (g.startsWith("Enemy_Skulltula_Gold")) return { kind: "gs", via: "actor", file: "locations.json" };
    if (g.startsWith("Obj_Heart") || g.startsWith("Obj_Rupee_") || g.startsWith("Obj_MagicJar_") || g.startsWith("Obj_Arrow") || g.startsWith("Obj_Fairy") || g.startsWith("Item_") || g === "Obj_Bomb" || g === "Obj_DekuNut" || g === "Obj_DekuSeed" || g === "Obj_DekuStick") return { kind: "freestanding", via: "actor", file: "locations.json" };
    if (g.startsWith("Animal_Cow")) return { kind: "cow", via: "actor", file: "locations.json" };
    if (g.startsWith("Enemy_Scrub_")) return { kind: "scrub", via: "drop", file: "locations.json" };
    if (g.startsWith("Obj_LiftRock_") || g.startsWith("Obj_BrokenRock_") || g.startsWith("Obj_Goron_BrokenRock_")) return { kind: "rock", via: "drop", file: "locations.json" };
    if (g.startsWith("Obj_Plant_Grass_") || g.startsWith("Land_kokiri_Plant_A_02_DropFixed_")) return { kind: "grass", via: "drop", file: "locations.json" };
    return { kind: "other_drop", via: "drop", file: "locations.json" };
  }

  async function postRetire(file, name, retired) {
    const r = await fetch("/api/editor/retire", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ file, name, retired: !!retired })
    });
    const j = await r.json();
    if (!r.ok) throw saveError(r, j);
    E.loaded = false;
    C.loaded = false;
    V.loaded = false;
    if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.refreshMapActors) {
      await window.mapview.refreshMapActors();
    }
    return j;
  }

  const REQUIRED_FIELDS = {
    "pots_remake.json": ["region", "rule"],
    "free_remake.json": ["region", "rule"],
    "rocks_catalog.json": ["region"]
  };

  function buildCreatePanel(opts) {
    const actors = opts.actors || [];
    const areaCatalog = opts.areaCatalog || [];
    const first = actors[0] || {};
    const inferred = inferKindAndVia(first.gyaml || opts.gyaml || "");
    const existingArea = opts.area || (areaCatalog[0] && areaCatalog[0].area) || (actors.flatMap(a => a.catalog || [])[0] && actors.flatMap(a => a.catalog || [])[0].area) || first.area || "";
    const folder = opts.folder || first.area || opts.area || "";
    const resolvedVia = opts.via || inferred.via;
    const resolvedKind = opts.kind || inferred.kind;
    const resolvedFile = opts.file || inferred.file;
    const dropItem = opts.item !== undefined ? opts.item : (actors.map(a => a.drop).find(Boolean) || (resolvedVia === "actor" ? (first.gyaml || opts.gyaml || "") : ""));

    const fFile = mk("select", {},
      mk("option", { value: "locations.json", textContent: "locations.json (multi-ref)" }),
      mk("option", { value: "pots_catalog.json", textContent: "pots_catalog.json (multi-ref)" }),
      mk("option", { value: "pots_remake.json", textContent: "pots_remake.json (1 hash/row)" }),
      mk("option", { value: "free_remake.json", textContent: "free_remake.json (1 hash/row)" }),
      mk("option", { value: "rocks_catalog.json", textContent: "rocks_catalog.json (1 hash/row)" })
    );
    fFile.value = resolvedFile;

    const fName = mk("input", { type: "text", placeholder: "e.g. KF Know it All House Pot 3" });
    const fArea = mk("input", { type: "text", value: existingArea, list: "le-area-list" });
    const fKind = mk("input", { type: "text", value: resolvedKind });
    const fVanilla = mk("input", { type: "text", value: opts.vanilla || "", placeholder: "e.g. Rupee (1), Recovery Heart..." });
    const fItem = mk("input", { type: "text", value: dropItem });
    const fVia = mk("select", {}, mk("option", { value: "drop", textContent: "drop" }), mk("option", { value: "actor", textContent: "actor" }));
    fVia.value = resolvedVia;
    const fConf = mk("select", {}, mk("option", { value: "forced", textContent: "forced" }), mk("option", { value: "item", textContent: "item" }), mk("option", { value: "pool", textContent: "pool" }));
    fConf.value = "forced";
    const fAge = mk("select", {},
      mk("option", { value: "both", textContent: "both" }),
      mk("option", { value: "adult,child", textContent: "adult,child" }),
      mk("option", { value: "child", textContent: "child" }),
      mk("option", { value: "adult", textContent: "adult" })
    );
    const defRegion = opts.region || defaultRegionForArea(existingArea, folder);
    const fRegion = mk("input", { type: "text", list: "le-region-list", value: defRegion, placeholder: "Optional logic region" });
    const fRule = mk("input", { type: "text", value: "True", placeholder: "Optional rule (e.g. True)" });
    let gateCreate = null;
    const sugLogic = suggestLogicRegion(existingArea, folder);
    const initPickRegion = opts.region || sugLogic.region;
    const initPickFile = (opts.region ? regionFileFor(opts.region) : "") || sugLogic.file;
    const fLogicRegion = buildRegionPicker(initPickFile, initPickRegion, () => { if (gateCreate) gateCreate(); });
    const fLogicRule = mk("textarea", { rows: "2", placeholder: "Optional World logic rule (e.g. True or can_use(Bow))" });
    fArea.addEventListener("change", () => {
      const s = suggestLogicRegion(fArea.value.trim(), folder);
      if (s.region && !fLogicRegion.getValue().region) fLogicRegion.setValue(s.file, s.region);
      if (!fRegion.value.trim()) fRegion.value = defaultRegionForArea(fArea.value.trim() || existingArea, folder);
      if (gateCreate) gateCreate();
    });
    const cbSyncLogic = mk("input", { type: "checkbox", checked: true });
    const cbSyncVanilla = mk("input", { type: "checkbox", checked: true });

    const fld = (lbl, inp) => mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: lbl }), inp);
    const rowRegionField = fld("Region (optional)", fRegion);
    const rowRuleField = fld("Rule (optional)", fRule);
    const worldRegionField = fld("Logic Region (World JSON)", fLogicRegion.node);
    const worldRuleField = fld("Logic Rule (World JSON)", fLogicRule);

    const actorChecks = actors.map(a => {
      const cb = mk("input", { type: "checkbox", checked: true });
      return { actor: a, cb };
    });
    const removeWrap = mk("div");
    const syncWrap = mk("div");
    const syncHint = mk("div", { className: "soft" });
    let removeChecks = [];

    function syncFileRules() {
      const isWorld = usesWorldLogic(fFile.value);
      const req = REQUIRED_FIELDS[fFile.value] || [];
      rowRegionField.style.display = isWorld ? "none" : "";
      rowRuleField.style.display = isWorld ? "none" : "";
      worldRegionField.style.display = isWorld ? "" : "none";
      worldRuleField.style.display = isWorld ? "" : "none";
      fRegion.placeholder = req.includes("region") ? "Required logic region" : "Optional logic region";
      fRule.placeholder = req.includes("rule") ? "Required rule (e.g. True)" : "Optional rule (e.g. True)";
    }

    function missingRequired() {
      const miss = [];
      if (usesWorldLogic(fFile.value)) {
        if (fLogicRule.value.trim() && !fLogicRegion.getValue().region) miss.push("Logic Region");
        return miss;
      }
      const req = REQUIRED_FIELDS[fFile.value] || [];
      if (req.includes("region") && !fRegion.value.trim()) miss.push("Region");
      if (req.includes("rule") && !fRule.value.trim()) miss.push("Rule");
      return miss;
    }

    function syncCreateHints() {
      const chosenFiles = actorChecks.filter(x => x.cb.checked).map(x => x.actor.file).filter(Boolean);
      const suggested = inferAge(chosenFiles, "", fFile.value);
      if (suggested) fAge.value = suggested;

      removeChecks = [];
      const conflicts = [];
      actorChecks.filter(x => x.cb.checked).forEach(x => {
        (x.actor.catalog || []).forEach(c => {
          if (c.file === fFile.value) {
            const key = c.idx + ":" + x.actor.hash;
            if (!conflicts.some(y => y.key === key)) conflicts.push({ key, idx: c.idx, name: c.name, hash: x.actor.hash, file: c.file });
          }
        });
      });
      if (conflicts.length) {
        const nodes = conflicts.map(cf => {
          const cb = mk("input", { type: "checkbox", checked: false });
          removeChecks.push({ cf, cb });
          return mk("label", { className: "cross-rm-row" },
            cb,
            mk("span", { textContent: "Remove hash " + cf.hash + " from \"" + cf.name + "\" (" + cf.file + " #" + cf.idx + ")" })
          );
        });
        removeWrap.replaceChildren(mk("div", { className: "warn", textContent: "Hashes already referenced in " + fFile.value + ":" }), ...nodes);
      } else {
        removeWrap.replaceChildren();
      }

      const isWorld = usesWorldLogic(fFile.value);
      if (isWorld) {
        const pickedReg = fLogicRegion.getValue().region;
        const rf = regionFileFor(pickedReg);
        syncHint.textContent = rf ? ("Target logic file: " + rf) : "Leave Logic Region blank to use the area's default logic region.";
        syncWrap.replaceChildren(
          syncHint,
          mk("label", { className: "le-chk" }, cbSyncLogic, "Add to logic file (data/logic/World/...)"),
          mk("label", { className: "le-chk" }, cbSyncVanilla, "Add to data/logic/vanilla.json")
        );
      } else {
        syncHint.textContent = "Region, rule, and vanilla are stored inline in " + fFile.value + ".";
        syncWrap.replaceChildren(syncHint);
      }
    }

    const statusLine = mk("div", { className: "soft" });
    const createBtn = mk("button", { className: "on", textContent: "Create Location Entry" });
    gateCreate = () => {
      const miss = missingRequired();
      createBtn.disabled = miss.length > 0;
      if (miss.length) {
        statusLine.className = "warn";
        statusLine.textContent = "Required for " + fFile.value + ": " + miss.join(", ");
      } else if (statusLine.textContent.startsWith("Required for ")) {
        statusLine.className = "soft";
        statusLine.textContent = "";
      }
    };

    fFile.addEventListener("change", () => { syncFileRules(); syncCreateHints(); gateCreate(); });
    fLogicRegion.sel.addEventListener("change", syncCreateHints);
    [fRegion, fRule, fLogicRule].forEach(x => {
      x.addEventListener("input", gateCreate);
      x.addEventListener("change", gateCreate);
    });
    actorChecks.forEach(x => x.cb.addEventListener("change", syncCreateHints));
    syncFileRules();
    syncCreateHints();
    gateCreate();

    createBtn.addEventListener("click", async () => {
      const miss = missingRequired();
      if (miss.length) { gateCreate(); return; }
      const name = fName.value.trim();
      if (!name) { statusLine.className = "warn"; statusLine.textContent = "Enter a new location name."; return; }
      const chosen = actorChecks.filter(x => x.cb.checked).map(x => x.actor);
      if (!chosen.length) { statusLine.className = "warn"; statusLine.textContent = "Select at least one actor hash."; return; }
      const isWorld = usesWorldLogic(fFile.value);
      const lr = fLogicRegion.getValue();
      const payload = {
        file: fFile.value,
        name,
        area: fArea.value.trim(),
        folder,
        kind: fKind.value.trim(),
        vanilla: fVanilla.value.trim(),
        item: fItem.value.trim(),
        via: fVia.value,
        conf: fConf.value,
        age: fAge.value,
        region: isWorld ? (lr.region || "") : fRegion.value.trim(),
        rule: isWorld ? (fLogicRule.value.trim() || "True") : fRule.value.trim(),
        sync_logic: isWorld ? cbSyncLogic.checked : false,
        sync_vanilla: isWorld ? cbSyncVanilla.checked : false,
        refs: chosen.map(a => ({ hash: String(a.hash), files: [a.file] })),
        remove_from: removeChecks.filter(x => x.cb.checked).map(x => ({ idx: x.cf.idx, was: x.cf.name, hash: String(x.cf.hash) }))
      };
      if (isWorld && (fLogicRule.value.trim() || lr.region)) {
        payload.logic = { file: lr.file, region: lr.region, rule: fLogicRule.value.trim() || "True" };
      }
      createBtn.disabled = true;
      statusLine.className = "soft";
      statusLine.textContent = "Creating location in " + fFile.value + "...";
      try {
        const r = await fetch("/api/editor/create", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify(payload)
        });
        const j = await r.json();
        if (!r.ok) throw saveError(r, j);
        statusLine.className = "dt-pill ok";
        statusLine.textContent = "Created \"" + j.name + "\" in " + (j.files && j.files.length ? j.files.join(", ") : j.file) + " (#" + j.idx + ")";
        E.loaded = false;
        C.loaded = false;
        V.loaded = false;
        if (opts.onSaved) await opts.onSaved(j);
      } catch (e) {
        statusLine.className = "warn";
        statusLine.textContent = "Create failed: " + (e.message || e);
      } finally {
        gateCreate();
      }
    });

    const actRow = mk("div", { className: "row" }, createBtn);
    if (opts.onClose) {
      const cancelBtn = mk("button", { textContent: "Cancel" });
      cancelBtn.addEventListener("click", opts.onClose);
      actRow.append(cancelBtn);
    }

    return mk("div", { className: "cross-assoc" },
      mk("b", { textContent: "Create New Location Entry" }),
      fld("Location Name", fName),
      fld("Catalog File", fFile),
      fld("Area", fArea),
      fld("Kind", fKind),
      fld("Vanilla Item (optional)", fVanilla),
      fld("Actor / Drop Item", fItem),
      fld("Via", fVia),
      fld("Confidence", fConf),
      fld("Age", fAge),
      rowRegionField,
      rowRuleField,
      worldRegionField,
      worldRuleField,
      syncWrap,
      mk("div", { className: "soft", textContent: "Attach actor hashes & Banc files:" }),
      ...actorChecks.map(x => mk("label", {}, x.cb, mk("span", { textContent: x.actor.map + " (" + x.actor.hash + ")" }))),
      removeWrap,
      actRow,
      statusLine
    );
  }

  function buildAssocPanel(opts) {
    const actors = opts.actors || [];
    const areaCatalog = opts.areaCatalog || [];
    const byKey = new Map();
    const matchedKeys = new Set();

    actors.forEach(a => {
      (a.catalog || []).forEach(c => {
        if (!c.multi_ref_ok) return;
        const k = c.file + "#" + c.idx;
        matchedKeys.add(k);
        if (!byKey.has(k)) byKey.set(k, c);
      });
    });
    areaCatalog.forEach(c => {
      if (!c.multi_ref_ok) return;
      const k = c.file + "#" + c.idx;
      if (!byKey.has(k)) byKey.set(k, c);
    });

    const singleOnly = [];
    actors.forEach(a => {
      (a.catalog || []).forEach(c => {
        if (!c.multi_ref_ok) singleOnly.push(c.file + ": " + c.name);
      });
    });

    const box = mk("div", { className: "cross-assoc" });
    const allTargets = [...byKey.values()];
    if (!allTargets.length) {
      box.append(mk("div", { className: "warn", textContent: "No multi-ref catalog rows (locations.json / pots_catalog.json) found for this area." }));
      if (singleOnly.length) {
        box.append(mk("div", { className: "soft", textContent: "Single-hash catalog entries: " + [...new Set(singleOnly)].join(", ") + " (remake/wild catalogs require 1 hash per row)." }));
      }
      return box;
    }

    const matchedList = allTargets.filter(c => matchedKeys.has(c.file + "#" + c.idx));
    matchedList.sort((a, b) => (a.file === "pots_catalog.json" ? 0 : 1) - (b.file === "pots_catalog.json" ? 0 : 1));
    const otherList = allTargets.filter(c => !matchedKeys.has(c.file + "#" + c.idx));
    const optLabel = c => c.name + " [" + c.file.replace(".json", "") + ", " + c.kind + ", age:" + (c.age || "?") + ", refs:" + (c.hashes || []).length + "]";

    const sel = mk("select");
    if (matchedList.length) {
      sel.append(mk("optgroup", { label: "Matching one of these hashes" }, ...matchedList.map(c => mk("option", { value: c.file + "#" + c.idx, textContent: optLabel(c) }))));
    }
    if (otherList.length) {
      sel.append(mk("optgroup", { label: "All area locations (locations.json / pots_catalog.json)" }, ...otherList.map(c => mk("option", { value: c.file + "#" + c.idx, textContent: optLabel(c) }))));
    }
    sel.value = (matchedList[0] || otherList[0]).file + "#" + (matchedList[0] || otherList[0]).idx;

    const detailBox = mk("div");
    const ageSel = mk("select", {},
      mk("option", { value: "", textContent: "(keep current age)" }),
      mk("option", { value: "both", textContent: "both" }),
      mk("option", { value: "adult,child", textContent: "adult,child" }),
      mk("option", { value: "child", textContent: "child" }),
      mk("option", { value: "adult", textContent: "adult" })
    );
    const statusLine = mk("div", { className: "soft" });
    let actorChecks = [];
    let removeChecks = [];

    function renderTargetDetails() {
      const target = byKey.get(sel.value);
      if (!target) return;
      const existingHashes = new Set((target.hashes || []).map(String));
      const existingFiles = (target.refs || []).flatMap(r => r.files || []);
      actorChecks = [];
      removeChecks = [];

      const addNodes = actors.map(a => {
        const already = existingHashes.has(String(a.hash));
        const cb = mk("input", { type: "checkbox", checked: true });
        actorChecks.push({ actor: a, cb });
        cb.addEventListener("change", () => {
          const h = String(a.hash);
          const anyOn = actorChecks.some(x => String(x.actor.hash) === h && x.cb.checked);
          removeChecks.forEach(rc => {
            if (String(rc.cf.hash) === h) {
              rc.cb.disabled = !anyOn;
              if (!anyOn) rc.cb.checked = false;
            }
          });
        });
        return mk("label", {},
          cb,
          mk("span", { textContent: a.map + " (" + a.hash + ")" + (already ? " - already on row" : " - will add") })
        );
      });

      const conflicts = [];
      actors.forEach(a => {
        (a.catalog || []).forEach(c => {
          if (c.file === target.file && c.idx !== target.idx) {
            const key = c.idx + ":" + a.hash;
            if (!conflicts.some(x => x.key === key)) conflicts.push({ key, idx: c.idx, name: c.name, hash: a.hash, file: c.file });
          }
        });
      });

      const rmNodes = conflicts.map(cf => {
        const cb = mk("input", { type: "checkbox", checked: true });
        removeChecks.push({ cf, cb });
        return mk("label", { className: "cross-rm-row" },
          cb,
          mk("span", { textContent: "Also remove hash " + cf.hash + " from \"" + cf.name + "\" (" + cf.file + " #" + cf.idx + ")" })
        );
      });

      const combinedFiles = [...existingFiles, ...actors.map(a => a.file).filter(Boolean)];
      const suggested = inferAge(combinedFiles, target.age, target.file);
      ageSel.value = (suggested && suggested !== target.age) ? suggested : "";

      detailBox.replaceChildren(
        mk("div", { className: "soft", textContent: "Include hashes & Banc files on " + target.file + " #" + target.idx + ":" }),
        ...addNodes,
        ...(rmNodes.length ? [mk("div", { className: "warn", textContent: "Other rows in " + target.file + " currently hold a matched hash:" }), ...rmNodes] : [])
      );
    }

    sel.addEventListener("change", renderTargetDetails);
    renderTargetDetails();

    const saveBtn = mk("button", { className: "on", textContent: "Save Association" });
    saveBtn.addEventListener("click", async () => {
      const target = byKey.get(sel.value);
      if (!target) return;
      const chosen = actorChecks.filter(x => x.cb.checked).map(x => x.actor);
      if (!chosen.length) { statusLine.textContent = "Select at least one actor hash to associate."; return; }
      const chosenHashes = new Set(chosen.map(a => String(a.hash)));
      const add_refs = chosen.map(a => ({ hash: String(a.hash), files: [a.file] }));
      const remove_from = removeChecks.filter(x => x.cb.checked && chosenHashes.has(String(x.cf.hash))).map(x => ({ idx: x.cf.idx, was: x.cf.name, hash: String(x.cf.hash) }));
      const payload = { file: target.file, idx: target.idx, was: target.name, add_refs, remove_from };
      if (ageSel.value) payload.age = ageSel.value;

      saveBtn.disabled = true;
      statusLine.className = "soft";
      statusLine.textContent = "Saving to " + target.file + "...";
      try {
        const r = await fetch("/api/editor/associate", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify(payload)
        });
        const j = await r.json();
        if (!r.ok) throw saveError(r, j);
        statusLine.className = "dt-pill ok";
        statusLine.textContent = "Saved " + (j.name || target.name) + " (" + (j.refs || []).length + " ref(s) in " + j.file + ")";
        E.loaded = false;
        C.loaded = false;
        V.loaded = false;
        if (opts.onSaved) await opts.onSaved(j);
      } catch (e) {
        statusLine.className = "warn";
        statusLine.textContent = "Save failed: " + (e.message || e);
      } finally {
        saveBtn.disabled = false;
      }
    });

    const actRow = mk("div", { className: "row" }, saveBtn);
    if (opts.onClose) {
      const closeBtn = mk("button", { textContent: "Cancel" });
      closeBtn.addEventListener("click", opts.onClose);
      actRow.append(closeBtn);
    }

    box.append(
      mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: "Target catalog row" }), sel),
      detailBox,
      mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: "Update age field (optional)" }), ageSel)
    );
    if (singleOnly.length) {
      box.append(mk("div", { className: "soft", textContent: "Note: also in single-hash catalog(s): " + [...new Set(singleOnly)].join(", ") }));
    }
    box.append(actRow, statusLine);
    return box;
  }

  function filterUncoveredItems(items, enabledCats) {
    const cats = enabledCats || U.cats;
    return (items || [])
      .filter(it => it && cats.has(it.category))
      .slice()
      .sort((a, b) => {
        const ra = (a.room === null || a.room === undefined) ? 1e9 : a.room;
        const rb = (b.room === null || b.room === undefined) ? 1e9 : b.room;
        if (ra !== rb) return ra - rb;
        const pa = a.pos || [0, 0, 0], pb = b.pos || [0, 0, 0];
        if (pa[0] !== pb[0]) return pa[0] - pb[0];
        if (pa[2] !== pb[2]) return pa[2] - pb[2];
        return String(a.hash || "").localeCompare(String(b.hash || ""));
      });
  }

  function folderFromBancFile(bancFile) {
    const parts = String(bancFile || "").replace(/\\/g, "/").split("/");
    return parts.length >= 2 && parts[0] === "Banc" ? parts[1] : "";
  }

  function uncoveredCreateOptions(item, mapName, mapArea, catalogRows) {
    const folder = mapArea || folderFromBancFile(item.banc_file) || mapName || "";
    const matchArea = (catalogRows || []).find(r => r && r.folder === folder && r.area);
    const area = (matchArea && matchArea.area) || folder;
    const inferred = inferKindAndVia(item.gyaml || "");
    const cat = item.category || inferred.kind;
    let file = inferred.file;
    let via = inferred.via;
    if (cat === "pot" || cat === "crate" || cat === "flying_pot" || cat === "beehive") {
      file = "pots_catalog.json";
      via = "drop";
    } else if (cat === "freestanding" || cat === "gs" || cat === "cow") {
      file = "locations.json";
      via = "actor";
    } else if (cat === "rock" || cat === "grass" || cat === "chest" || cat === "scrub") {
      file = "locations.json";
      via = "drop";
    }
    const drop = item.drop || {};
    const vanilla = (drop.base_drop_names && drop.base_drop_names[0]) || "";
    const itemActor = drop.base_drop_actor || (via === "actor" ? (item.gyaml || "") : "");
    return {
      hash: String(item.hash || ""),
      banc_file: item.banc_file || "",
      kind: cat,
      via,
      file,
      vanilla,
      item: itemActor,
      folder,
      area,
      region: item.region || "",
      gyaml: item.gyaml || "",
      actors: [{
        map: mapName || "",
        area: folder,
        file: item.banc_file || "",
        hash: String(item.hash || ""),
        gyaml: item.gyaml || "",
        pos: item.pos || [0, 0, 0],
        drop: itemActor,
        catalog: []
      }]
    };
  }

  function mapCatalogStats(mapRows, catalogRows) {
    const mapHashes = new Set((mapRows || []).map(r => String(r && r.h || "")).filter(Boolean));
    const seen = new Set();
    const rows = [];
    (catalogRows || []).forEach(r => {
      if (!r || r.retired) return;
      const k = rowKey(r);
      if (seen.has(k)) return;
      if ((r.hashes || []).some(h => mapHashes.has(String(h)))) {
        seen.add(k);
        rows.push(r);
      }
    });
    const verified = rows.filter(r => r.verified).length;
    return { total: rows.length, verified, rows };
  }

  function updateMapVerifiedCounter() {
    const elCnt = byId("map-ver-cnt");
    if (!elCnt) return;
    const mv = window.mapview;
    if (!mv || !mv.S || !mv.S.map || !E.loaded) {
      elCnt.style.display = "none";
      elCnt.textContent = "";
      return;
    }
    const stats = mapCatalogStats(mv.S.rows, E.rows);
    if (!stats.total) {
      elCnt.style.display = "none";
      elCnt.textContent = "";
      return;
    }
    elCnt.style.display = "";
    elCnt.className = stats.verified === stats.total ? "dt-pill ok" : "dt-pill mod";
    elCnt.textContent = "Verified: " + stats.verified + " / " + stats.total;
  }

  function orderByTour(items, startPos) {
    if (!items || !items.length) return [];
    const rem = items.slice();
    const out = [];
    let cur = Array.isArray(startPos) && startPos.length === 3 ? startPos : rem[0].pos;
    while (rem.length) {
      let bestI = 0;
      let bestD = Infinity;
      for (let i = 0; i < rem.length; i++) {
        const p = rem[i].pos || [0, 0, 0];
        const d = Math.hypot(p[0] - cur[0], p[1] - cur[1], p[2] - cur[2]);
        if (d < bestD - 1e-9 || (Math.abs(d - bestD) <= 1e-9 && String(rem[i].name || "").localeCompare(String(rem[bestI].name || "")) < 0)) {
          bestD = d;
          bestI = i;
        }
      }
      const next = rem.splice(bestI, 1)[0];
      out.push(next);
      cur = next.pos || cur;
    }
    return out;
  }

  function findNextUnverifiedOnMap(mapRows, catalogRows, fromPos, excludeKey) {
    const byHash = new Map();
    (mapRows || []).forEach((r, idx) => {
      if (r && r.h && !byHash.has(String(r.h))) byHash.set(String(r.h), { idx, row: r });
    });
    const candidates = [];
    const seen = new Set();
    (catalogRows || []).forEach(r => {
      if (!r || r.retired || r.verified) return;
      const k = rowKey(r);
      if (k === excludeKey || seen.has(k)) return;
      for (const h of (r.hashes || [])) {
        const hit = byHash.get(String(h));
        if (hit && Array.isArray(hit.row.p)) {
          seen.add(k);
          candidates.push({
            key: k,
            catRow: r,
            name: r.name || "",
            hash: String(h),
            actorIdx: hit.idx,
            pos: hit.row.p
          });
          break;
        }
      }
    });
    if (!candidates.length) return null;
    const ordered = orderByTour(candidates, fromPos);
    return ordered[0] || null;
  }

  function computeStatus(row, verified) {
    if (row.retired) return "retired";
    if (verified) return "verified";
    if (row.conf === "pool" || (row.ev || []).includes("pool")) return "pooled";
    if (row.grade === "guess") return "guess";
    if (row.grade === "likely") return "likely";
    if (row.conf === "item") return "item";
    if (row.conf === "forced") return "forced";
    return "unverified";
  }

  function applyVerifiedSnapshot(snap) {
    if (!snap) return null;
    const target = E.rows.find(r => r.file === snap.file && r.idx === snap.idx);
    if (!target) return null;
    target.verified = !!snap.verified;
    const ev = Array.isArray(target.ev) ? target.ev.slice() : [];
    if (snap.verified) {
      if (!ev.includes("verified")) ev.push("verified");
      target.grade = "confirmed";
    } else {
      const idx = ev.indexOf("verified");
      if (idx >= 0) ev.splice(idx, 1);
      if (target.grade === "confirmed") target.grade = "";
    }
    target.ev = ev;
    target.status = computeStatus(target, target.verified);
    return target;
  }

  function isTypingTarget(target) {
    if (!target) return false;
    const tag = String(target.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (target.isContentEditable || target.contentEditable === "true") return true;
    return false;
  }

  function notifyMapToast(msg) {
    if (typeof toast === "function") {
      toast(msg);
      return;
    }
    const t = byId("toast");
    if (t) {
      t.textContent = msg;
      t.style.display = "block";
    }
  }

  async function verifyCatalogRow(catRow, nextVerified, advanceAfter) {
    if (!catRow) return null;
    const mv = window.mapview;
    const mapName = MV.activeMap || (mv && mv.S && mv.S.map ? mv.S.map.name : "");
    const snap = {
      file: catRow.file,
      idx: catRow.idx,
      name: catRow.name,
      verified: !!nextVerified,
      key: rowKey(catRow),
      fromPos: MV.activeRow && Array.isArray(MV.activeRow.p) ? MV.activeRow.p.slice() : null,
      mapName
    };
    const bodyStr = JSON.stringify({
      edits: [{ file: snap.file, idx: snap.idx, was: snap.name, verified: snap.verified }]
    });
    MV.busy = true;
    MV.statusMsg = (snap.verified ? "Verifying " : "Unverifying ") + snap.name + "...";
    renderActiveVerifyBox();
    try {
      const r = await fetch("/api/editor/apply", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: bodyStr
      });
      const j = await r.json();
      if (!r.ok) throw saveError(r, j);
      applyVerifiedSnapshot(snap);
      if ((j.dangling_refs && j.dangling_refs.length) || j.ap_notice) showDanglingBanner(j.dangling_refs, j.ap_notice);
      C.loaded = false;
      V.loaded = false;
      updateMapVerifiedCounter();
      if (E.loaded && E.sub === "edit") render();

      if (advanceAfter && mv && mv.S && mv.S.map) {
        const next = findNextUnverifiedOnMap(mv.S.rows, E.rows, snap.fromPos, snap.key);
        if (next) {
          MV.statusMsg = "";
          if (typeof reveal === "function") reveal(next.actorIdx);
          mv.S.t = next.pos.slice();
          mv.S.d = Math.min(mv.S.d || 30, 22);
          mv.select(next.actorIdx);
          return { ok: true, snap, next };
        }
        const doneMsg = "All checks on " + (snap.mapName || mv.S.map.name) + " verified";
        MV.statusMsg = doneMsg;
        notifyMapToast(doneMsg);
        renderActiveVerifyBox();
        return { ok: true, snap, next: null, allDone: true };
      }
      MV.statusMsg = (snap.verified ? "Verified " : "Unverified ") + snap.name;
      renderActiveVerifyBox();
      return { ok: true, snap };
    } catch (e) {
      MV.statusMsg = "Verify failed: " + (e.message || e);
      renderActiveVerifyBox();
      return { ok: false, error: e.message || String(e) };
    } finally {
      MV.busy = false;
      renderActiveVerifyBox();
    }
  }

  function renderActiveVerifyBox() {
    if (!MV.activeCard || !MV.activeCard.isConnected) return;
    const box = MV.activeCard.querySelector(".map-ver-box");
    if (!box) return;
    const rows = MV.activeCatRows || [];
    if (!rows.length) {
      box.remove();
      return;
    }
    const children = [mk("h4", { textContent: "Catalog verification" })];
    rows.forEach(catRow => {
      const bVer = mk("button", {
        className: catRow.verified ? "dt-btn" : "dt-btn on",
        textContent: catRow.verified ? "Unverify" : "Verify",
        title: "Shortcut: V"
      });
      bVer.disabled = MV.busy;
      bVer.addEventListener("click", () => verifyCatalogRow(catRow, !catRow.verified, false));

      const bNext = mk("button", {
        className: "dt-btn hot",
        textContent: "Verify & Next Unverified",
        title: "Shortcut: Shift+V"
      });
      bNext.disabled = MV.busy;
      bNext.addEventListener("click", () => verifyCatalogRow(catRow, true, true));

      children.push(mk("div", { className: "map-ver-row" },
        mk("div", { className: "cross-head" },
          mk("b", { textContent: catRow.name }),
          mk("span", { className: "dt-pill dim", textContent: catRow.file.replace(".json", "") }),
          mk("span", { className: pillClass(catRow.status), textContent: catRow.verified ? "verified" : (catRow.status || "unverified") })
        ),
        mk("div", { className: "row" }, bVer, bNext)
      ));
    });
    if (MV.statusMsg) {
      children.push(mk("div", { className: MV.statusMsg.startsWith("Verify failed") ? "warn" : "soft", textContent: MV.statusMsg }));
    }
    box.replaceChildren(...children);
  }

  function handleMapVerifyKey(e) {
    if (!e || e.ctrlKey || e.altKey || e.metaKey || e.repeat) return false;
    if (typeof document !== "undefined" && document.body && document.body.dataset && document.body.dataset.tab !== "map") return false;
    if (isTypingTarget(e.target)) return false;
    if (!MV.activeCard || (MV.activeCard.style && MV.activeCard.style.display === "none")) return false;
    if (!MV.activeCatRows || !MV.activeCatRows.length) return false;
    const key = String(e.key || "");
    if (key !== "v" && key !== "V") return false;
    const primary = MV.activeCatRows.find(r => !r.verified) || MV.activeCatRows[0];
    if (!primary) return false;
    if (e.preventDefault) e.preventDefault();
    if (e.shiftKey) verifyCatalogRow(primary, true, true);
    else verifyCatalogRow(primary, !primary.verified, false);
    return true;
  }

  async function fetchUncovered(mapName) {
    if (!mapName) {
      U.items = [];
      U.map = "";
      U.error = "";
      U.selectedHash = "";
      renderUncoveredPanel();
      return;
    }
    const seq = ++U.seq;
    U.loading = true;
    U.error = "";
    U.map = mapName;
    renderUncoveredPanel();
    const url = "/api/editor/uncovered?map=" + encodeURIComponent(mapName) + (U.includeScenery ? "&include_scenery=1" : "");
    try {
      const r = await fetch(url, { cache: "no-store" });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
      if (seq !== U.seq) return;
      U.items = j.items || [];
      if (U.selectedHash && !U.items.some(it => String(it.hash) === U.selectedHash)) U.selectedHash = "";
    } catch (e) {
      if (seq !== U.seq) return;
      U.error = e.message || String(e);
      U.items = [];
    } finally {
      if (seq === U.seq) {
        U.loading = false;
        renderUncoveredPanel();
        if (window.mapview && window.mapview.touch) window.mapview.touch();
      }
    }
  }

  function frameUncoveredItem(item) {
    if (!item) return;
    U.selectedHash = String(item.hash || "");
    const mv = window.mapview;
    if (mv && mv.S) {
      if (Array.isArray(item.pos) && item.pos.length === 3) {
        mv.S.t = item.pos.slice();
        mv.S.d = Math.min(mv.S.d || 30, 22);
      }
      const idx = (mv.S.rows || []).findIndex(r => r && String(r.h) === U.selectedHash);
      if (idx >= 0) {
        if (typeof reveal === "function") reveal(idx);
        mv.select(idx);
      } else if (mv.touch) {
        mv.touch();
      }
    }
    renderUncoveredPanel();
  }

  function renderUncoveredPanel() {
    const btn = byId("unc-btn");
    const badge = byId("unc-badge");
    const panel = byId("unc-panel");
    const visible = filterUncoveredItems(U.items, U.cats);
    if (btn && btn.classList) btn.classList.toggle("on", U.on);
    if (badge) badge.textContent = U.on ? (U.loading ? "..." : "(" + visible.length + ")") : "";
    if (!panel) return;
    if (!U.on) {
      if (panel.classList) panel.classList.remove("open");
      panel.replaceChildren();
      return;
    }
    if (panel.classList) panel.classList.add("open");

    const collapseBtn = mk("button", { textContent: U.collapsed ? "Expand" : "Collapse" });
    collapseBtn.addEventListener("click", () => { U.collapsed = !U.collapsed; renderUncoveredPanel(); });
    const closeBtn = mk("button", { textContent: "Close" });
    closeBtn.addEventListener("click", () => { U.on = false; renderUncoveredPanel(); if (window.mapview && window.mapview.touch) window.mapview.touch(); });

    const head = mk("div", { className: "unc-head" },
      mk("h3", { textContent: "Uncovered" + (U.map ? " — " + U.map : "") + " (" + visible.length + ")" }),
      mk("div", { className: "row" }, collapseBtn, closeBtn)
    );
    if (U.collapsed) {
      panel.replaceChildren(head);
      return;
    }

    const catRow = (cats, title) => {
      const checks = cats.map(c => {
        const cb = mk("input", { type: "checkbox", checked: U.cats.has(c) });
        cb.addEventListener("change", () => {
          if (cb.checked) U.cats.add(c); else U.cats.delete(c);
          renderUncoveredPanel();
          if (window.mapview && window.mapview.touch) window.mapview.touch();
        });
        return mk("label", {}, cb, mk("span", { textContent: c }));
      });
      return mk("div", { className: "unc-cats" }, mk("span", { className: "soft", textContent: title + ":" }), ...checks);
    };

    const sceneryCb = mk("input", { type: "checkbox", checked: U.includeScenery });
    sceneryCb.addEventListener("change", () => {
      U.includeScenery = sceneryCb.checked;
      if (U.map) fetchUncovered(U.map);
    });
    const sceneryRow = mk("label", { className: "unc-cats" }, sceneryCb, mk("span", { textContent: "Include scenery/DreamWorld" }));

    const listEl = mk("div", { className: "unc-list" });
    if (U.loading) {
      listEl.append(mk("div", { className: "soft", style: "padding:8px", textContent: "Scanning uncovered actors..." }));
    } else if (U.error) {
      listEl.append(mk("div", { className: "warn", style: "padding:8px", textContent: U.error }));
    } else if (!U.map) {
      listEl.append(mk("div", { className: "soft", style: "padding:8px", textContent: "Open a map to discover uncovered actors." }));
    } else if (!visible.length) {
      listEl.append(mk("div", { className: "soft", style: "padding:8px", textContent: "No uncovered actors match the selected categories." }));
    } else {
      visible.forEach(item => {
        const isSel = String(item.hash) === U.selectedHash;
        const dropName = (item.drop && item.drop.base_drop_names && item.drop.base_drop_names[0]) || (item.drop && item.drop.base_drop_actor) || (item.drop && item.drop.drop_table) || "";
        const rowEl = mk("div", { className: "unc-item" + (isSel ? " on" : "") },
          mk("div", { className: "unc-item-head" },
            mk("b", { textContent: item.gyaml }),
            mk("span", { className: "dt-pill dim", textContent: item.category }),
            item.room !== null && item.room !== undefined ? mk("span", { className: "dt-pill mk", textContent: "Rm " + item.room }) : null
          ),
          mk("div", { className: "soft", textContent: [dropName ? "Drop: " + dropName : "", item.region ? "Region: " + item.region : "", fmtPos(item.pos)].filter(Boolean).join(" · ") })
        );
        rowEl.addEventListener("click", () => frameUncoveredItem(item));
        listEl.append(rowEl);
      });
    }

    const createSlot = mk("div", { className: "unc-create-slot" });
    const selItem = visible.find(it => String(it.hash) === U.selectedHash);
    if (selItem) {
      const mv = window.mapview;
      const mapArea = mv && mv.S && mv.S.map ? mv.S.map.area : "";
      const bCreate = mk("button", { className: "on", textContent: "Create location..." });
      bCreate.addEventListener("click", () => {
        U.createOpenHash = U.createOpenHash === String(selItem.hash) ? "" : String(selItem.hash);
        renderUncoveredPanel();
      });
      createSlot.append(
        mk("div", { className: "cross-head" },
          mk("b", { textContent: selItem.gyaml }),
          mk("span", { className: "cross-code", textContent: selItem.hash }),
          bCreate
        )
      );
      if (U.createOpenHash === String(selItem.hash)) {
        const opts = uncoveredCreateOptions(selItem, U.map, mapArea, E.rows);
        opts.onClose = () => { U.createOpenHash = ""; renderUncoveredPanel(); };
        opts.onSaved = async () => {
          U.createOpenHash = "";
          U.selectedHash = "";
          await ensureLoaded(true);
          if (window.mapview && window.mapview.refreshMapActors) await window.mapview.refreshMapActors();
          await fetchUncovered(U.map);
        };
        createSlot.append(buildCreatePanel(opts));
      }
    }

    panel.replaceChildren(
      head,
      catRow(DEFAULT_UNCOVERED_CATS, "Default"),
      catRow(OPTIONAL_UNCOVERED_CATS, "Optional"),
      sceneryRow,
      listEl,
      createSlot
    );
  }

  function drawUncovered(F, g) {
    if (!U.on || !g || !window.mapview || !window.mapview.S || !window.mapview.S.map) return;
    if (U.map !== window.mapview.S.map.name) return;
    const dpr = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
    const visible = filterUncoveredItems(U.items, U.cats);
    for (const item of visible) {
      if (!Array.isArray(item.pos) || item.pos.length !== 3) continue;
      if (window.mapview.inCut && !window.mapview.inCut(item.pos[1])) continue;
      const p = window.mapview.project(F, item.pos);
      if (!p) continue;
      const isSel = String(item.hash) === U.selectedHash;
      g.strokeStyle = "#ff5ce6";
      g.lineWidth = (isSel ? 3 : 2) * dpr;
      g.beginPath();
      g.arc(p[0], p[1], (isSel ? 13 : 9) * dpr, 0, Math.PI * 2);
      g.stroke();
      if (isSel) {
        g.strokeStyle = "#ffffff";
        g.lineWidth = 1.5 * dpr;
        g.beginPath();
        g.arc(p[0], p[1], 16 * dpr, 0, Math.PI * 2);
        g.stroke();
      }
    }
  }

  function uncoveredClick(x, y) {
    if (!U.on || !window.mapview || !window.mapview.S || !window.mapview.S.map) return false;
    if (U.map !== window.mapview.S.map.name) return false;
    const dpr = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
    const F = window.mapview.frame();
    const visible = filterUncoveredItems(U.items, U.cats);
    let best = null;
    let bd = 12 * dpr;
    for (const item of visible) {
      if (!Array.isArray(item.pos) || item.pos.length !== 3) continue;
      if (window.mapview.inCut && !window.mapview.inCut(item.pos[1])) continue;
      const p = window.mapview.project(F, item.pos);
      if (!p) continue;
      const d = Math.hypot(p[0] - x, p[1] - y);
      if (d < bd) {
        bd = d;
        best = item;
      }
    }
    if (!best) return false;
    frameUncoveredItem(best);
    return true;
  }

  async function toggleUncovered() {
    U.on = !U.on;
    if (U.on) {
      const mv = window.mapview;
      const curMap = mv && mv.S && mv.S.map ? mv.S.map.name : "";
      if (curMap) await fetchUncovered(curMap);
      else renderUncoveredPanel();
    } else {
      renderUncoveredPanel();
      if (window.mapview && window.mapview.touch) window.mapview.touch();
    }
  }

  function onMapChange(mapName) {
    MV.activeCard = null;
    MV.activeMap = mapName || "";
    MV.activeRow = null;
    MV.activeCatRows = [];
    MV.statusMsg = "";
    if (!mapName) {
      U.items = [];
      U.map = "";
      U.selectedHash = "";
      U.createOpenHash = "";
      renderUncoveredPanel();
      updateMapVerifiedCounter();
      return;
    }
    if (!E.loaded && !E.loading) ensureLoaded(false);
    else updateMapVerifiedCounter();
    if (U.on) fetchUncovered(mapName);
    else renderUncoveredPanel();
  }

  function onMapActorsRefreshed() {
    updateMapVerifiedCounter();
    if (U.on && window.mapview && window.mapview.S && window.mapview.S.map) {
      fetchUncovered(window.mapview.S.map.name);
    }
  }

  async function attachCard(cardEl, mapName, row) {
    if (!cardEl || !mapName || !row || !row.h) return;
    const seq = ++C.cardSeq;
    MV.activeCard = cardEl;
    MV.activeMap = mapName;
    MV.activeRow = row;
    MV.activeCatRows = [];
    MV.statusMsg = "";

    const verBox = mk("div", { className: "map-ver-box" });
    const uncSlot = mk("div");
    const dropBox = mk("div", { className: "cross-box" },
      mk("h4", { textContent: "Base-game vanilla drop" }),
      mk("div", { className: "soft", textContent: "Checking base-game drop..." })
    );
    const box = mk("div", { className: "cross-box" },
      mk("h4", { textContent: "Cross-map matches (same area & spot)" }),
      mk("div", { className: "soft", textContent: "Checking sibling maps..." })
    );
    cardEl.append(verBox, uncSlot, dropBox, box);

    if (!E.loaded && !E.loading) {
      await ensureLoaded(false);
    }
    if (seq !== C.cardSeq || !cardEl.isConnected) return;

    const hStr = String(row.h);
    const matched = E.rows.filter(r => r && !r.retired && (r.hashes || []).some(h => String(h) === hStr));
    MV.activeCatRows = matched;
    if (matched.length) {
      renderActiveVerifyBox();
    } else {
      verBox.remove();
    }
    updateMapVerifiedCounter();

    const uncItem = U.on ? U.items.find(it => String(it.hash) === hStr) : null;
    if (uncItem) {
      const formSlot = mk("div");
      const bCreate = mk("button", { className: "on", textContent: "Create location..." });
      bCreate.addEventListener("click", () => {
        if (formSlot.childNodes.length) { formSlot.replaceChildren(); return; }
        const mv = window.mapview;
        const mapArea = mv && mv.S && mv.S.map ? mv.S.map.area : "";
        const opts = uncoveredCreateOptions(uncItem, mapName, mapArea, E.rows);
        opts.onClose = () => formSlot.replaceChildren();
        opts.onSaved = async () => {
          formSlot.replaceChildren();
          await ensureLoaded(true);
          if (window.mapview && window.mapview.refreshMapActors) await window.mapview.refreshMapActors(row.h);
          if (U.on) await fetchUncovered(mapName);
        };
        formSlot.replaceChildren(buildCreatePanel(opts));
      });
      uncSlot.replaceChildren(mk("div", { className: "cross-box" },
        mk("h4", { textContent: "Uncovered actor (" + uncItem.category + ")" }),
        mk("div", { className: "row" }, bCreate),
        formSlot
      ));
    } else {
      uncSlot.remove();
    }

    let j, dj = null;
    try {
      const [cr, dr] = await Promise.all([
        fetch("/api/cross/actor?map=" + encodeURIComponent(mapName) + "&hash=" + encodeURIComponent(row.h), { cache: "no-store" }),
        fetch("/api/drops/actor?map=" + encodeURIComponent(mapName) + "&hash=" + encodeURIComponent(row.h), { cache: "no-store" }).catch(() => null)
      ]);
      j = await cr.json();
      if (!cr.ok) throw new Error(j.error || ("HTTP " + cr.status));
      if (dr && dr.ok) dj = await dr.json();
    } catch (e) {
      if (seq === C.cardSeq) {
        if (dropBox.isConnected) dropBox.remove();
        if (box.isConnected) {
          box.replaceChildren(mk("h4", { textContent: "Cross-map matches" }), mk("div", { className: "warn", textContent: e.message || String(e) }));
        }
      }
      return;
    }
    if (seq !== C.cardSeq || !box.isConnected) return;

    if (dj && dj.found) {
      const dKids = [mk("h4", { textContent: "Base-game vanilla drop" })];
      if (dj.single_drop) {
        const namesStr = (dj.base_drop_names || []).length ? " → " + dj.base_drop_names.join(" / ") : "";
        dKids.push(mk("div", {},
          mk("span", { className: "cross-code", textContent: dj.base_drop_actor }),
          mk("span", { textContent: namesStr }),
          mk("span", { className: "soft", textContent: " (" + dj.drop_source + (dj.drop_table ? ": " + dj.drop_table : "") + ")" })
        ));
      } else if (dj.drop_table) {
        const poss = (dj.possible_drops || []).length ? ": " + dj.possible_drops.join(", ") : "";
        dKids.push(mk("div", { className: "soft", textContent: "Table " + dj.drop_table + " (" + dj.drop_source + ")" + poss }));
      } else {
        dKids.push(mk("div", { className: "soft", textContent: "No direct base-game drop or drop table on this actor." }));
      }
      (dj.locations || []).forEach(loc => {
        if (!loc.vanilla_json) return;
        const mismatch = dj.single_drop && !loc.matches;
        const rowEl = mk("div", { className: "cross-head" },
          mk("span", { className: mismatch ? "warn" : "soft", textContent: loc.name + " - vanilla.json: " + loc.vanilla_json }),
          mk("span", { className: mismatch ? "dt-pill warn" : "dt-pill ok", textContent: mismatch ? "mismatch" : "match" })
        );
        if (mismatch && window.DevTools) {
          const bFix = mk("button", { className: "dt-btn hot", textContent: "Fix in Vanilla Drops →" });
          bFix.addEventListener("click", () => window.DevTools.openLogic({ sub: "drops", vmode: "mm", vq: loc.name }));
          rowEl.append(bFix);
        }
        dKids.push(rowEl);
      });
      dropBox.replaceChildren(...dKids);
    } else {
      dropBox.remove();
    }

    const src = j.source;
    const matches = j.matches || [];
    const sameMaps = j.same_hash_maps || [];
    const areaCatalog = j.area_catalog || [];

    const kids = [mk("h4", { textContent: "Cross-map matches" + (matches.length ? " (" + matches.length + ")" : "") })];

    if (sameMaps.length) {
      const sameRow = mk("div", { className: "row" }, mk("span", { className: "soft", textContent: "Same hash also on:" }));
      sameMaps.forEach(m => {
        const b = mk("button", { className: "dt-btn", textContent: m });
        b.addEventListener("click", () => { if (window.DevTools) window.DevTools.openMapActor(m, row.h, {}); });
        sameRow.append(b);
      });
      kids.push(sameRow);
    }

    if (!matches.length) {
      kids.push(mk("div", { className: "soft", textContent: "No actors with the same name & position but a different hash on sibling maps." }));
    } else {
      matches.forEach(m => {
        const assocSlot = mk("div");
        const item = mk("div", { className: "cross-item" });

        const head = mk("div", { className: "cross-head" },
          mk("b", { textContent: m.map }),
          mk("span", { className: crossPillClass(m.relation), textContent: m.relation }),
          mk("span", { className: "soft", textContent: "Δ " + Number(m.dist || 0).toFixed(2) })
        );

        const hashLine = mk("div", { className: "cross-code", textContent: "Hash: " + m.hash });
        const metaParts = ["Pos: " + fmtPos(m.pos)];
        if (m.drop) metaParts.push("Drop: " + m.drop);
        const metaLine = mk("div", { className: "soft", textContent: metaParts.join(" · ") });
        const fileLine = mk("div", { className: "soft", textContent: m.file });

        const ootrrList = m.ootrr_names || [];
        const ootrrLine = ootrrList.length ? mk("div", {}, mk("b", { textContent: "OOTRR: " }), mk("span", { textContent: ootrrList.join(", ") })) : null;
        const catTexts = (m.catalog || []).map(c => c.file + ": " + c.name + " [" + c.kind + (c.age ? ", " + c.age : "") + (c.retired ? ", RETIRED" : "") + "]");
        const catLine = mk("div", { className: catTexts.length ? "" : "soft", textContent: catTexts.length ? "Catalog: " + catTexts.join(" | ") : "Catalog: (not in any catalog file)" });

        const bJump = mk("button", { className: "dt-btn hot", textContent: "Go to " + m.map });
        bJump.addEventListener("click", () => { if (window.DevTools) window.DevTools.openMapActor(m.map, m.hash, {}); });

        const bCopy = mk("button", { className: "dt-btn", textContent: "Copy hash" });
        bCopy.addEventListener("click", () => copyText(m.hash, bCopy));

        const bAssoc = mk("button", { className: "dt-btn on", textContent: m.relation === "linked" ? "Edit association…" : "Associate in catalog…" });
        bAssoc.addEventListener("click", () => {
          if (assocSlot.dataset.mode === "assoc") { assocSlot.dataset.mode = ""; assocSlot.replaceChildren(); return; }
          assocSlot.dataset.mode = "assoc";
          const panel = buildAssocPanel({
            actors: [src, m],
            areaCatalog,
            onClose: () => { assocSlot.dataset.mode = ""; assocSlot.replaceChildren(); },
            onSaved: async () => {
              if (window.mapview && window.mapview.refreshMapActors) {
                await window.mapview.refreshMapActors(row.h);
              }
            }
          });
          assocSlot.replaceChildren(panel);
        });

        const bCreate = mk("button", { className: "dt-btn", textContent: "+ New location…" });
        bCreate.addEventListener("click", () => {
          if (assocSlot.dataset.mode === "create") { assocSlot.dataset.mode = ""; assocSlot.replaceChildren(); return; }
          assocSlot.dataset.mode = "create";
          const panel = buildCreatePanel({
            actors: [src, m],
            areaCatalog,
            area: src.area,
            gyaml: src.gyaml,
            onClose: () => { assocSlot.dataset.mode = ""; assocSlot.replaceChildren(); },
            onSaved: async () => {
              if (window.mapview && window.mapview.refreshMapActors) {
                await window.mapview.refreshMapActors(row.h);
              }
            }
          });
          assocSlot.replaceChildren(panel);
        });

        item.append(head);
        if (ootrrLine) item.append(ootrrLine);
        item.append(hashLine, metaLine, fileLine, catLine, mk("div", { className: "row" }, bJump, bCopy, bAssoc, bCreate), assocSlot);
        kids.push(item);
      });
    }

    if (src && src.area && window.DevTools) {
      const bList = mk("button", { className: "dt-linkbtn", textContent: "View all cross-map matches in " + src.area + " →" });
      bList.addEventListener("click", () => window.DevTools.openLogic({ sub: "cross", crossArea: src.area }));
      kids.push(mk("div", { className: "row" }, bList));
    }

    box.replaceChildren(...kids);
    const locBox = mk("div", { className: "cross-box" });
    box.after(locBox);
    renderActorLocations(locBox, src, row, mapName, areaCatalog);
  }

  function renderActorLocations(locBox, src, row, mapName, areaCatalog) {
    if (!src) {
      locBox.replaceChildren(mk("h4", { textContent: "OOTRR locations for this actor" }), mk("div", { className: "soft", textContent: "Actor not found in the Banc files for this area." }));
      return;
    }
    const rerender = async () => {
      E.loaded = false;
      C.loaded = false;
      V.loaded = false;
      if (window.mapview && window.mapview.refreshMapActors) await window.mapview.refreshMapActors(row.h);
    };
    const editSlot = mk("div");
    const createSlot = mk("div");
    const listKids = [];
    const hits = (src.catalog || []);
    if (!hits.length) listKids.push(mk("div", { className: "soft", textContent: "(not in any catalog)" }));
    hits.forEach(c => {
      const full = E.rows.find(r => r.file === c.file && r.idx === c.idx);
      if (!full) return;
      const bEdit = mk("button", { className: "dt-btn", textContent: "Edit" });
      bEdit.addEventListener("click", () => {
        if (editSlot.dataset.key === rowKey(full)) { editSlot.dataset.key = ""; editSlot.replaceChildren(); return; }
        editSlot.dataset.key = rowKey(full);
        const form = buildEditForm(full);
        const status = mk("div", { className: "soft" });
        const save = mk("button", { className: "on", textContent: "Save to " + full.file });
        save.addEventListener("click", async () => {
          save.disabled = true;
          status.className = "soft";
          status.textContent = "Saving...";
          try {
            const edit = form.collect();
            const hasRename = edit.name && edit.name !== full.name;
            const body = hasRename ? { edits: [edit], cascade: true } : { edits: [edit] };
            const r = await fetch("/api/editor/apply", {
              method: "POST",
              headers: { "content-type": "application/json" },
              body: JSON.stringify(body)
            });
            const j = await r.json();
            if (!r.ok) throw saveError(r, j);
            status.className = "dt-pill ok";
            status.textContent = "Saved " + (edit.name || full.name);
            await rerender();
          } catch (e) {
            status.className = "warn";
            status.textContent = "Save failed: " + (e.message || e);
          } finally {
            save.disabled = false;
          }
        });
        const cancel = mk("button", { textContent: "Close" });
        cancel.addEventListener("click", () => { editSlot.dataset.key = ""; editSlot.replaceChildren(); });
        editSlot.replaceChildren(mk("div", { className: "cross-assoc" }, mk("b", { textContent: "Edit location" }), ...form.nodes, mk("div", { className: "row" }, save, cancel), status));
      });
      listKids.push(mk("div", { className: "row" },
        mk("span", { textContent: full.name }),
        mk("span", { className: "soft", textContent: " " + full.file + " #" + full.idx }),
        bEdit
      ));
    });

    const bNew = mk("button", { className: "dt-btn hot", textContent: "+ New location..." });
    bNew.addEventListener("click", () => {
      if (createSlot.childNodes.length) { createSlot.replaceChildren(); return; }
      createSlot.replaceChildren(buildCreatePanel({
        actors: [src],
        areaCatalog,
        area: src.area,
        gyaml: src.gyaml,
        onClose: () => createSlot.replaceChildren(),
        onSaved: rerender
      }));
    });
    locBox.replaceChildren(mk("h4", { textContent: "OOTRR locations for this actor" }), ...listKids, editSlot, mk("div", { className: "row" }, bNew), createSlot);
  }

  async function ensureCrossLoaded(force) {
    const key = C.scope + "|" + C.tol;
    if ((C.loaded && !force && C.fetchedKey === key) || C.loading) return;
    C.loading = true;
    C.error = "";
    const st = byId("le-status");
    if (st && E.sub === "cross") st.textContent = "Scanning sibling maps for cross-map actor / hash matches...";
    try {
      const parsedTol = parseFloat(C.tol);
      const tolNum = Number.isFinite(parsedTol) && parsedTol >= 0 ? parsedTol : 0.5;
      const url = "/api/cross/list?scope=" + encodeURIComponent(C.scope) + "&tol=" + encodeURIComponent(String(tolNum));
      const r = await fetch(url, { cache: "no-store" });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
      C.areas = j.areas || [];
      C.rows = j.rows || [];
      C.unread = j.unread || [];
      C.fetchedKey = key;
      C.loaded = true;
      fillCrossAreas();
    } catch (e) {
      C.error = e.message || String(e);
      C.rows = [];
    } finally {
      C.loading = false;
      renderCross();
    }
  }

  function fillCrossAreas() {
    const sel = byId("cross-area");
    if (!sel) return;
    sel.replaceChildren(
      mk("option", { value: "", textContent: "All areas (" + C.areas.length + ")" }),
      ...C.areas.map(a => mk("option", { value: a, textContent: a }))
    );
    sel.value = C.area;
  }

  function filteredCross() {
    const q = C.q.trim().toLowerCase();
    return C.rows.filter(r => {
      if (C.area && r.area !== C.area) return false;
      if (C.status === "needs" && r.status !== "partial" && r.status !== "split") return false;
      if (C.status !== "all" && C.status !== "needs" && r.status !== C.status) return false;
      if (q) {
        const hay = [
          r.area, r.gyaml, r.status,
          ...(r.ootrr_names || []),
          ...(r.actors || []).map(a => a.map + " " + a.hash + " " + a.drop + " " + (a.ootrr_names || []).join(" ")),
          ...(r.catalog || []).map(c => c.name + " " + c.file + " " + c.kind + " " + c.area)
        ].join(" ").toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function openCrossDrawer(group) {
    C.active = group;
    const box = byId("cross-drawer");
    if (!box) return;
    if (!group) { box.style.display = "none"; return; }
    box.style.display = "flex";

    const closeBtn = mk("button", { textContent: "Close" });
    closeBtn.addEventListener("click", () => openCrossDrawer(null));

    const refreshDrawer = async () => {
      if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.refreshMapActors) {
        await window.mapview.refreshMapActors();
      }
      await ensureCrossLoaded(true);
      const still = C.rows.find(x => x.area === group.area && x.gyaml === group.gyaml && (x.actors || []).some(a => (group.actors || []).some(g => g.hash === a.hash)));
      openCrossDrawer(still || null);
    };

    const actorCards = (group.actors || []).map(a => {
      const bMap = mk("button", { className: "dt-btn hot", textContent: "Open on " + a.map });
      bMap.addEventListener("click", () => { if (window.DevTools) window.DevTools.openMapActor(a.map, a.hash, {}); });
      const bCopy = mk("button", { className: "dt-btn", textContent: "Copy hash" });
      bCopy.addEventListener("click", () => copyText(a.hash, bCopy));
      const ootrrLine = (a.ootrr_names || []).length
        ? mk("div", {}, mk("b", { textContent: "OOTRR: " }), mk("span", { textContent: a.ootrr_names.join(", ") }))
        : null;
      const catNodes = (a.catalog || []).map(c => {
        const bRet = c.can_retire ? mk("button", { className: "dt-btn", textContent: c.retired ? "Unretire" : "Retire" }) : null;
        if (bRet) bRet.addEventListener("click", async () => {
          bRet.disabled = true;
          try { await postRetire(c.file, c.name, !c.retired); await refreshDrawer(); }
          catch (e) { bRet.textContent = "Err: " + (e.message || e); bRet.disabled = false; }
        });
        return mk("div", { className: "cross-head" },
          mk("span", { textContent: c.file + ": " + c.name + " [" + c.kind + (c.age ? ", " + c.age : "") + "]" }),
          c.retired ? mk("span", { className: "dt-pill warn", textContent: "retired" }) : null,
          bRet
        );
      });
      return mk("div", { className: "cross-item" },
        mk("div", { className: "cross-head" }, mk("b", { textContent: a.map }), mk("span", { className: "soft", textContent: fmtPos(a.pos) })),
        ootrrLine,
        mk("div", { className: "cross-code", textContent: a.hash }),
        mk("div", { className: "soft", textContent: a.file + (a.drop ? " · Drop: " + a.drop : "") }),
        ...(catNodes.length ? catNodes : [mk("div", { className: "soft", textContent: "(not in any catalog)" })]),
        mk("div", { className: "row" }, bMap, bCopy)
      );
    });

    const assocPanel = buildAssocPanel({
      actors: group.actors || [],
      areaCatalog: group.area_catalog || [],
      onSaved: refreshDrawer
    });

    const createSlot = mk("div");
    const bNewLoc = mk("button", { className: "dt-linkbtn", textContent: "+ Create New Location Entry…" });
    bNewLoc.addEventListener("click", () => {
      if (createSlot.childNodes.length) { createSlot.replaceChildren(); return; }
      createSlot.replaceChildren(buildCreatePanel({
        actors: group.actors || [],
        areaCatalog: group.area_catalog || [],
        area: group.area,
        gyaml: group.gyaml,
        onClose: () => createSlot.replaceChildren(),
        onSaved: refreshDrawer
      }));
    });

    const groupOotrr = (group.ootrr_names || []).length
      ? mk("div", {}, mk("b", { textContent: "OOTRR Location(s): " }), mk("span", { textContent: group.ootrr_names.join(", ") }))
      : mk("div", { className: "soft", textContent: "OOTRR Location(s): (none)" });

    box.replaceChildren(
      mk("div", { className: "le-dhead" },
        mk("b", { textContent: group.gyaml }),
        mk("span", { className: crossPillClass(group.status), textContent: group.status }),
        closeBtn
      ),
      mk("div", { className: "le-dbody" },
        mk("div", { className: "soft", textContent: "Area: " + group.area + " · Pos: " + fmtPos(group.pos) + " · Max Δ: " + Number(group.max_dist || 0).toFixed(2) }),
        groupOotrr,
        ...actorCards,
        assocPanel,
        mk("div", { className: "row" }, bNewLoc),
        createSlot
      )
    );
  }

  function renderCross() {
    const wrap = byId("cross-table"), st = byId("le-status");
    if (!wrap || E.sub !== "cross") return;
    if (C.error) {
      if (st) st.textContent = C.error;
      const bSet = mk("button", { className: "dt-linkbtn", textContent: "Open Game in Settings →" });
      bSet.addEventListener("click", () => { if (window.DevTools) window.DevTools.switchTab("settings", { push: true }); });
      wrap.replaceChildren(mk("div", { style: "padding:16px" }, mk("div", { className: "warn", textContent: C.error }), mk("div", { className: "row" }, bSet)));
      return;
    }
    if (!C.loaded) return;

    const list = filteredCross();
    const shown = list.slice(0, 400);
    const nPartial = C.rows.filter(r => r.status === "partial").length;
    const nSplit = C.rows.filter(r => r.status === "split").length;
    const nLinked = C.rows.filter(r => r.status === "linked").length;
    if (st) {
      st.textContent = shown.length + (list.length > shown.length ? " of " + list.length : "") +
        " cross-map matches (" + nPartial + " partial, " + nSplit + " split, " + nLinked + " linked)";
    }

    if (!shown.length) {
      wrap.replaceChildren(mk("div", { className: "soft", style: "padding:16px", textContent: "No cross-map actor / hash matches for the current filters." }));
      return;
    }

    const thead = mk("thead", {}, mk("tr", {},
      mk("th", { textContent: "Area" }),
      mk("th", { textContent: "Actor & Position" }),
      mk("th", { textContent: "Status" }),
      mk("th", { textContent: "OOTRR Location(s)" }),
      mk("th", { textContent: "Catalog Rows" }),
      mk("th", { textContent: "Sibling Maps & Hashes" }),
      mk("th", { textContent: "Actions" })
    ));

    const tbody = mk("tbody", {}, ...shown.map(r => {
      const ootrrCell = mk("div", { className: "cross-actor-list" });
      if ((r.ootrr_names || []).length) {
        r.ootrr_names.forEach(n => ootrrCell.append(mk("div", { textContent: n })));
      } else {
        ootrrCell.append(mk("span", { className: "soft", textContent: "(none)" }));
      }

      const catCell = mk("div", { className: "cross-actor-list" });
      if ((r.catalog || []).length) {
        r.catalog.forEach(c => {
          catCell.append(mk("div", {},
            mk("span", { textContent: c.name + " " }),
            mk("span", { className: "dt-pill dim", textContent: c.file.replace(".json", "") }),
            c.retired ? mk("span", { className: "dt-pill warn", textContent: "retired" }) : null
          ));
        });
      } else {
        catCell.append(mk("span", { className: "soft", textContent: "(unmapped)" }));
      }

      const actList = mk("div", { className: "cross-actor-list" });
      (r.actors || []).forEach(a => {
        const bJump = mk("button", { className: "dt-btn", textContent: a.map });
        bJump.addEventListener("click", () => { if (window.DevTools) window.DevTools.openMapActor(a.map, a.hash, {}); });
        actList.append(mk("div", { className: "cross-actor-chip" },
          bJump,
          mk("span", { className: "cross-code", textContent: a.hash }),
          a.drop ? mk("span", { className: "soft", textContent: "(" + a.drop + ")" }) : null
        ));
      });

      const bAssoc = mk("button", { className: "dt-btn hot", textContent: r.status === "linked" ? "Inspect / New" : "Associate / New" });
      bAssoc.addEventListener("click", () => openCrossDrawer(r));

      return mk("tr", {},
        mk("td", { textContent: r.area }),
        mk("td", {},
          mk("div", { textContent: r.gyaml }),
          mk("div", { className: "soft", textContent: fmtPos(r.pos) + " (Δ " + Number(r.max_dist || 0).toFixed(2) + ")" })
        ),
        mk("td", {}, mk("span", { className: crossPillClass(r.status), textContent: r.status })),
        mk("td", {}, ootrrCell),
        mk("td", {}, catCell),
        mk("td", {}, actList),
        mk("td", {}, mk("div", { className: "dt-acts" }, bAssoc))
      );
    }));

    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  async function ensureDropsLoaded(force) {
    if ((V.loaded && !force) || V.loading) return;
    V.loading = true;
    V.error = "";
    const st = byId("le-status");
    if (st && E.sub === "drops") st.textContent = "Scanning base-game drops against data/logic/vanilla.json...";
    try {
      const r = await fetch("/api/drops/audit", { cache: "no-store" });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
      V.mismatches = j.mismatches || [];
      V.unmatched = j.unmatched_vanilla || [];
      V.itemChoices = j.item_choices || [];
      V.catalogLocations = j.catalog_locations || [];
      V.loaded = true;
      fillDropSelects();
    } catch (e) {
      V.error = e.message || String(e);
      V.mismatches = [];
      V.unmatched = [];
    } finally {
      V.loading = false;
      renderDrops();
    }
  }

  function fillDropSelects() {
    const areas = new Set(), files = new Set();
    V.mismatches.forEach(r => { if (r.area) areas.add(r.area); if (r.file) files.add(r.file); });
    V.unmatched.forEach(r => { if (r.area) areas.add(r.area); });
    const fa = byId("vd-area"), ff = byId("vd-file");
    if (fa) { fa.replaceChildren(mk("option", { value: "", textContent: "All areas" }), ...[...areas].sort().map(a => mk("option", { value: a, textContent: a }))); fa.value = V.area; }
    if (ff) { ff.replaceChildren(mk("option", { value: "", textContent: "All catalog files" }), ...[...files].sort().map(f => mk("option", { value: f, textContent: f }))); ff.value = V.file; }
  }

  function openMismatchDrawer(row) {
    V.active = row;
    const box = byId("vd-drawer");
    if (!box) return;
    if (!row) { box.style.display = "none"; return; }
    box.style.display = "flex";

    const closeBtn = mk("button", { textContent: "Close" });
    closeBtn.addEventListener("click", () => openMismatchDrawer(null));

    const firstActor = (row.actors || [])[0] || {};
    const baseBestName = (firstActor.base_drop_names && firstActor.base_drop_names[0]) || "";

    const inpVanilla = mk("input", { type: "text", value: baseBestName || row.vanilla_json || "", placeholder: "Type to search drop item or actor..." });
    const inpItem = mk("input", { type: "text", value: firstActor.base_drop_actor || row.catalog_item || "", placeholder: "Optional catalog item actor (e.g. TBox_Rupee_Blue)" });
    const comboList = mk("div", { className: "vd-combo-list" });

    function renderCombo() {
      const q = inpVanilla.value.trim().toLowerCase();
      const hits = V.itemChoices.filter(c => !q || c.name.toLowerCase().includes(q) || (c.actors || []).some(a => a.toLowerCase().includes(q))).slice(0, 60);
      if (!hits.length) {
        comboList.replaceChildren(mk("div", { className: "soft", style: "padding:6px 8px", textContent: "No matching item in items.json (custom name allowed)." }));
        return;
      }
      comboList.replaceChildren(...hits.map(c => {
        const opt = mk("div", { className: "vd-combo-opt" + (c.name === inpVanilla.value.trim() ? " sel" : "") },
          mk("span", { textContent: c.name }),
          (c.actors || []).length ? mk("small", { textContent: c.actors.join(", ") }) : null
        );
        opt.addEventListener("click", () => {
          inpVanilla.value = c.name;
          if ((c.actors || []).length && !firstActor.base_drop_actor) inpItem.value = c.actors[0];
          else if ((c.actors || []).length) {
            const matchBase = c.actors.find(a => a === firstActor.base_drop_actor);
            inpItem.value = matchBase || c.actors[0];
          }
          renderCombo();
        });
        return opt;
      }));
    }
    inpVanilla.addEventListener("input", renderCombo);
    renderCombo();

    const cbCatalog = mk("input", { type: "checkbox", checked: true });
    const cbVJson = mk("input", { type: "checkbox", checked: true });
    const stLine = mk("div", { className: "soft" });

    const bUseBase = mk("button", { className: "dt-btn hot", textContent: baseBestName ? "Use Base Drop (" + baseBestName + ")" : "Use Base Actor" });
    bUseBase.addEventListener("click", () => {
      if (baseBestName) inpVanilla.value = baseBestName;
      if (firstActor.base_drop_actor) inpItem.value = firstActor.base_drop_actor;
      renderCombo();
    });
    const bUseVJson = mk("button", { className: "dt-btn", textContent: "Use vanilla.json (" + row.vanilla_json + ")" });
    bUseVJson.addEventListener("click", () => {
      inpVanilla.value = row.vanilla_json || "";
      renderCombo();
    });

    const saveBtn = mk("button", { className: "on", textContent: "Save Vanilla Drop" });
    saveBtn.addEventListener("click", async () => {
      const val = inpVanilla.value.trim();
      if (!val) { stLine.className = "warn"; stLine.textContent = "Enter or select a vanilla drop name."; return; }
      if (!cbCatalog.checked && !cbVJson.checked) { stLine.className = "warn"; stLine.textContent = "Select at least one file to update."; return; }
      const payload = {};
      if (cbCatalog.checked) payload.catalog = { file: row.file, idx: row.idx, was: row.name, vanilla: val, item: inpItem.value.trim() };
      if (cbVJson.checked) payload.vanilla_json = { name: row.name, vanilla: val };
      saveBtn.disabled = true;
      stLine.className = "soft";
      stLine.textContent = "Saving vanilla drop...";
      try {
        const r = await fetch("/api/editor/vanilla", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify(payload)
        });
        const j = await r.json();
        if (!r.ok) throw saveError(r, j);
        stLine.className = "dt-pill ok";
        stLine.textContent = "Saved to " + (j.files || []).join(", ");
        if ((j.dangling_refs && j.dangling_refs.length) || j.ap_notice) showDanglingBanner(j.dangling_refs, j.ap_notice);
        E.loaded = false;
        C.loaded = false;
        V.loaded = false;
        if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.refreshMapActors) {
          await window.mapview.refreshMapActors();
        }
        await ensureDropsLoaded(true);
        const still = V.mismatches.find(x => x.file === row.file && x.idx === row.idx);
        openMismatchDrawer(still || null);
      } catch (e) {
        stLine.className = "warn";
        stLine.textContent = "Save failed: " + (e.message || e);
      } finally {
        saveBtn.disabled = false;
      }
    });

    const actorNodes = (row.actors || []).map(a => {
      const bJump = mk("button", { className: "dt-btn hot", textContent: "Open on " + a.map });
      bJump.addEventListener("click", () => { if (window.DevTools) window.DevTools.openMapActor(a.map, a.hash, {}); });
      return mk("div", { className: "cross-item" },
        mk("div", { className: "cross-head" }, mk("b", { textContent: a.map }), mk("span", { className: "soft", textContent: a.gyaml })),
        mk("div", { className: "cross-code", textContent: "Hash: " + a.hash }),
        mk("div", {}, mk("b", { textContent: "Base drop: " }), mk("span", { textContent: a.base_drop_actor + ((a.base_drop_names || []).length ? " → " + a.base_drop_names.join(" / ") : "") })),
        mk("div", { className: "soft", textContent: "Source: " + a.drop_source + (a.drop_table ? " (" + a.drop_table + ")" : "") }),
        mk("div", { className: "row" }, bJump)
      );
    });

    box.replaceChildren(
      mk("div", { className: "le-dhead" }, mk("b", { textContent: row.name }), mk("span", { className: "dt-pill dim", textContent: row.file + " #" + row.idx }), closeBtn),
      mk("div", { className: "le-dbody" },
        mk("div", { className: "soft", textContent: "Area: " + (row.area || "(none)") + " · Kind: " + row.kind }),
        mk("div", {}, mk("b", { textContent: "data/logic/vanilla.json: " }), mk("span", { className: "warn", textContent: row.vanilla_json })),
        mk("div", {}, mk("b", { textContent: "Catalog vanilla / item: " }), mk("span", { textContent: (row.catalog_vanilla || "(empty)") + (row.catalog_item ? " / " + row.catalog_item : "") })),
        ...actorNodes,
        mk("div", { className: "row" }, bUseBase, bUseVJson),
        mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: "Search & select vanilla drop name" }), inpVanilla, comboList),
        mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: "Catalog item actor (optional)" }), inpItem),
        mk("label", {}, cbCatalog, mk("span", { textContent: "Update " + row.file + " #" + row.idx + " (vanilla & item)" })),
        mk("label", {}, cbVJson, mk("span", { textContent: "Update data/logic/vanilla.json" })),
        mk("div", { className: "row" }, saveBtn),
        stLine
      )
    );
  }

  function openUnmatchedDrawer(row) {
    V.active = row;
    const box = byId("vd-drawer");
    if (!box) return;
    if (!row) { box.style.display = "none"; return; }
    box.style.display = "flex";

    const closeBtn = mk("button", { textContent: "Close" });
    closeBtn.addEventListener("click", () => openUnmatchedDrawer(null));

    const searchInp = mk("input", { type: "search", placeholder: "Search catalog location to rename (name, area, hash, drop)..." });
    const listBox = mk("div", { className: "vd-combo-list" });
    const chosenBox = mk("div", { className: "soft", textContent: "Select a catalog location below." });
    const cbSyncVanilla = mk("input", { type: "checkbox", checked: true });
    const stLine = mk("div", { className: "soft" });
    let picked = null;

    function scoreLoc(c) {
      let s = 0;
      if (row.area && c.area && c.area.toLowerCase() === row.area.toLowerCase()) s += 4;
      if (row.vanilla && c.vanilla && c.vanilla.toLowerCase() === row.vanilla.toLowerCase()) s += 3;
      if ((row.expected_actors || []).some(a => c.item && c.item.toLowerCase() === a.toLowerCase())) s += 3;
      return s;
    }

    function renderPicked() {
      if (!picked) { chosenBox.textContent = "Select a catalog location above."; return; }
      const bMap = mk("button", { className: "dt-btn hot", textContent: "Show on Map" });
      bMap.addEventListener("click", () => {
        if (picked.hashes && picked.hashes[0] && window.DevTools) {
          window.DevTools.openMapActor(picked.folder || "", picked.hashes[0], {});
        } else if (window.DevTools) {
          window.DevTools.switchTab("map");
          if (typeof openCheck === "function") openCheck(picked.name);
        }
      });
      chosenBox.replaceChildren(
        mk("div", {}, mk("b", { textContent: "Selected: " }), mk("span", { textContent: picked.name })),
        mk("div", { className: "soft", textContent: picked.file + " #" + picked.idx + " · " + picked.area + " [" + picked.kind + "] · vanilla: " + (picked.vanilla || "?") }),
        mk("div", { className: "cross-code", textContent: "Hashes: " + ((picked.hashes || []).join(", ") || "(none)") }),
        mk("div", { className: "row" }, bMap)
      );
    }

    function renderLocList() {
      const q = searchInp.value.trim().toLowerCase();
      let hits = V.catalogLocations.filter(c => {
        if (!q) return true;
        return (c.name + " " + c.area + " " + c.kind + " " + c.vanilla + " " + c.item + " " + (c.hashes || []).join(" ")).toLowerCase().includes(q);
      });
      hits = hits.slice().sort((a, b) => scoreLoc(b) - scoreLoc(a) || a.name.localeCompare(b.name)).slice(0, 80);
      if (!hits.length) {
        listBox.replaceChildren(mk("div", { className: "soft", style: "padding:6px 8px", textContent: "No catalog locations match." }));
        return;
      }
      listBox.replaceChildren(...hits.map(c => {
        const isSel = picked && picked.file === c.file && picked.idx === c.idx;
        const opt = mk("div", { className: "vd-combo-opt" + (isSel ? " sel" : "") },
          mk("span", { textContent: c.name }),
          mk("small", { textContent: c.area + " · " + c.kind + " · " + c.file.replace(".json", "") + (c.vanilla ? " · vanilla: " + c.vanilla : "") })
        );
        opt.addEventListener("click", () => { picked = c; renderPicked(); renderLocList(); });
        return opt;
      }));
    }
    searchInp.addEventListener("input", renderLocList);
    renderLocList();

    const renameBtn = mk("button", { className: "on", textContent: "Rename Selected Location" });
    renameBtn.addEventListener("click", async () => {
      if (!picked) { stLine.className = "warn"; stLine.textContent = "Select a catalog location to rename first."; return; }
      const edit = { file: picked.file, idx: picked.idx, was: picked.name, name: row.name };
      if (cbSyncVanilla.checked && row.vanilla) edit.vanilla = row.vanilla;
      renameBtn.disabled = true;
      stLine.className = "soft";
      stLine.textContent = "Renaming " + picked.name + " → " + row.name + "...";
      try {
        const r = await fetch("/api/editor/apply", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ edits: [edit], cascade: true })
        });
        const j = await r.json();
        if (!r.ok) throw saveError(r, j);
        stLine.className = "dt-pill ok";
        stLine.textContent = "Renamed in " + (j.files || []).join(", ");
        if ((j.dangling_refs && j.dangling_refs.length) || j.ap_notice) showDanglingBanner(j.dangling_refs, j.ap_notice);
        E.loaded = false;
        C.loaded = false;
        V.loaded = false;
        if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.refreshMapActors) {
          await window.mapview.refreshMapActors();
        }
        await ensureDropsLoaded(true);
        openUnmatchedDrawer(null);
      } catch (e) {
        stLine.className = "warn";
        stLine.textContent = "Rename failed: " + (e.message || e);
      } finally {
        renameBtn.disabled = false;
      }
    });

    box.replaceChildren(
      mk("div", { className: "le-dhead" }, mk("b", { textContent: "Rename to Vanilla Location" }), closeBtn),
      mk("div", { className: "le-dbody" },
        mk("div", {}, mk("b", { textContent: "Target Name: " }), mk("span", { textContent: row.name })),
        mk("div", { className: "soft", textContent: "Area: " + (row.area || "(unknown)") + " · Vanilla Drop: " + row.vanilla }),
        (row.expected_actors || []).length ? mk("div", { className: "soft", textContent: "Expected actor(s): " + row.expected_actors.join(", ") }) : null,
        mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: "Search catalog location to rename" }), searchInp, listBox),
        chosenBox,
        mk("label", {}, cbSyncVanilla, mk("span", { textContent: "Also set catalog vanilla field to \"" + row.vanilla + "\"" })),
        mk("div", { className: "row" }, renameBtn),
        stLine
      )
    );
  }

  function renderDrops() {
    const wrap = byId("vd-table"), st = byId("le-status");
    const bMm = byId("vd-mode-mm"), bUnm = byId("vd-mode-unm"), ff = byId("vd-file");
    if (bMm) { bMm.classList.toggle("on", V.mode === "mm"); bMm.textContent = "Drop Mismatches" + (V.loaded ? " (" + V.mismatches.length + ")" : ""); }
    if (bUnm) { bUnm.classList.toggle("on", V.mode === "unm"); bUnm.textContent = "Unmatched Vanilla Drops" + (V.loaded ? " (" + V.unmatched.length + ")" : ""); }
    if (ff) ff.style.display = V.mode === "mm" ? "" : "none";
    if (!wrap || E.sub !== "drops") return;

    if (V.error) {
      if (st) st.textContent = V.error;
      const bSet = mk("button", { className: "dt-linkbtn", textContent: "Open Game in Settings →" });
      bSet.addEventListener("click", () => { if (window.DevTools) window.DevTools.switchTab("settings", { push: true }); });
      wrap.replaceChildren(mk("div", { style: "padding:16px" }, mk("div", { className: "warn", textContent: V.error }), mk("div", { className: "row" }, bSet)));
      return;
    }
    if (!V.loaded) return;

    const q = V.q.trim().toLowerCase();
    if (V.mode === "mm") {
      const list = V.mismatches.filter(r => {
        if (V.area && r.area !== V.area) return false;
        if (V.file && r.file !== V.file) return false;
        if (q) {
          const hay = [r.name, r.area, r.kind, r.file, r.vanilla_json, r.catalog_vanilla, r.catalog_item,
            ...(r.actors || []).map(a => a.map + " " + a.hash + " " + a.gyaml + " " + a.base_drop_actor + " " + (a.base_drop_names || []).join(" "))
          ].join(" ").toLowerCase();
          if (!hay.includes(q)) return false;
        }
        return true;
      });
      const shown = list.slice(0, 400);
      if (st) st.textContent = shown.length + (list.length > shown.length ? " of " + list.length : "") + " single-drop mismatch(es)";
      if (!shown.length) {
        wrap.replaceChildren(mk("div", { className: "soft", style: "padding:16px", textContent: "No single-drop mismatches found for the current filters." }));
        return;
      }
      const thead = mk("thead", {}, mk("tr", {},
        mk("th", { textContent: "Location" }),
        mk("th", { textContent: "Area / Kind" }),
        mk("th", { textContent: "vanilla.json" }),
        mk("th", { textContent: "Catalog vanilla / item" }),
        mk("th", { textContent: "Base-Game Single Drop" }),
        mk("th", { textContent: "Actions" })
      ));
      const tbody = mk("tbody", {}, ...shown.map(r => {
        const baseList = mk("div", { className: "cross-actor-list" });
        (r.actors || []).forEach(a => {
          const bJump = mk("button", { className: "dt-btn", textContent: a.map });
          bJump.addEventListener("click", () => { if (window.DevTools) window.DevTools.openMapActor(a.map, a.hash, {}); });
          const namesStr = (a.base_drop_names || []).length ? " (" + a.base_drop_names.join(" / ") + ")" : "";
          baseList.append(mk("div", { className: "cross-actor-chip" },
            bJump,
            mk("span", { className: "cross-code", textContent: a.base_drop_actor }),
            namesStr ? mk("span", { textContent: namesStr }) : null,
            mk("span", { className: "soft", textContent: "[" + a.hash + "]" })
          ));
        });
        const bEdit = mk("button", { className: "dt-btn hot", textContent: "Edit / Match" });
        bEdit.addEventListener("click", () => openMismatchDrawer(r));
        return mk("tr", {},
          mk("td", {}, mk("div", { textContent: r.name }), mk("span", { className: "dt-pill dim", textContent: r.file.replace(".json", "") })),
          mk("td", {}, mk("div", { textContent: r.area }), mk("span", { className: "dt-pill dim", textContent: r.kind })),
          mk("td", {}, mk("span", { className: "dt-pill warn", textContent: r.vanilla_json })),
          mk("td", { className: "soft", textContent: (r.catalog_vanilla || "-") + (r.catalog_item ? " / " + r.catalog_item : "") }),
          mk("td", {}, baseList),
          mk("td", {}, mk("div", { className: "dt-acts" }, bEdit))
        );
      }));
      wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
      return;
    }

    const list = V.unmatched.filter(r => {
      if (V.area && r.area !== V.area) return false;
      if (q) {
        const hay = [r.name, r.area, r.vanilla, r.reason, ...(r.expected_actors || [])].join(" ").toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
    const shown = list.slice(0, 400);
    if (st) st.textContent = shown.length + (list.length > shown.length ? " of " + list.length : "") + " unmatched vanilla.json location(s)";
    if (!shown.length) {
      wrap.replaceChildren(mk("div", { className: "soft", style: "padding:16px", textContent: "No unmatched vanilla drops for the current filters." }));
      return;
    }
    const thead = mk("thead", {}, mk("tr", {},
      mk("th", { textContent: "vanilla.json Location" }),
      mk("th", { textContent: "Area" }),
      mk("th", { textContent: "Vanilla Drop" }),
      mk("th", { textContent: "Expected Actor(s)" }),
      mk("th", { textContent: "Status" }),
      mk("th", { textContent: "Actions" })
    ));
    const tbody = mk("tbody", {}, ...shown.map(r => {
      const bRen = mk("button", { className: "dt-btn hot", textContent: "Rename Location…" });
      bRen.addEventListener("click", () => openUnmatchedDrawer(r));
      return mk("tr", {},
        mk("td", { textContent: r.name }),
        mk("td", { textContent: r.area || "(unknown)" }),
        mk("td", {}, mk("span", { className: "dt-pill mk", textContent: r.vanilla })),
        mk("td", { className: "cross-code", textContent: (r.expected_actors || []).join(", ") || "-" }),
        mk("td", { className: "soft", textContent: r.reason }),
        mk("td", {}, mk("div", { className: "dt-acts" }, bRen))
      );
    }));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  function isInside(node, root) {
    let cur = node;
    while (cur) {
      if (cur === root) return true;
      cur = cur.parentNode || cur.parent || null;
    }
    return false;
  }

  function renderLogicHelp() {
    const wrap = byId("logic-src-wrap"), helpBtn = byId("logic-help-btn"), pop = byId("logic-help");
    const isChecks = E.sub === "data_checks";
    if (!isChecks) DC.helpOpen = false;
    if (wrap) wrap.hidden = !isChecks;
    if (!helpBtn || !pop) return;
    helpBtn.title = "Sources — Reads from: logic/World/*.json, logic/*.json; Writes to: Read-only";
    if (helpBtn.classList && typeof helpBtn.classList.toggle === "function") {
      helpBtn.classList.toggle("on", isChecks && DC.helpOpen);
    }
    pop.hidden = !(isChecks && DC.helpOpen);
    if (!isChecks || !DC.helpOpen) {
      pop.replaceChildren();
      return;
    }
    pop.replaceChildren(
      mk("h4", { textContent: "Sources" }),
      mk("ul", {},
        mk("li", {},
          mk("b", { textContent: "Reads from: " }),
          mk("code", { textContent: "logic/World/*.json" }),
          ", ",
          mk("code", { textContent: "logic/*.json" })
        ),
        mk("li", {},
          mk("b", { textContent: "Writes to: " }),
          "Read-only"
        )
      )
    );
  }

  async function ensureDataChecksLoaded(force) {
    if ((DC.loaded && !force) || DC.loading) return;
    DC.loading = true;
    DC.error = "";
    const dcSt = byId("dc-status");
    if (dcSt && E.sub === "data_checks") dcSt.textContent = "Loading checks...";
    try {
      const r = await fetch("/api/search", { cache: "no-store" });
      let j = null;
      try { j = await r.json(); } catch {}
      if (!r.ok) throw new Error((j && j.error) || ("HTTP " + r.status));
      DC.rows = Array.isArray(j) ? j : ((j && j.checks) || []);
      DC.loaded = true;
    } catch (e) {
      DC.error = (e && e.message) ? e.message : String(e);
      DC.rows = [];
    } finally {
      DC.loading = false;
      renderDataChecks();
    }
  }

  function renderDataChecks() {
    const wrap = byId("dc-table"), st = byId("dc-status");
    if (!wrap || E.sub !== "data_checks") return;
    if (DC.error) {
      if (st) st.textContent = DC.error;
      wrap.replaceChildren(mk("div", { className: "warn", style: "padding:16px", textContent: DC.error }));
      return;
    }
    if (!DC.loaded) return;
    const q = DC.q.trim().toLowerCase();
    const rows = DC.rows.filter(r => !q || (
      (r.n || "") + " " + (r.area || "") + " " + (r.maps || []).join(" ") + " " + (r.h || []).join(" ") + " " + (r.more || []).join(" ")
    ).toLowerCase().includes(q));
    const shown = rows.slice(0, 400);
    if (st) {
      const unit = shown.length === 1 && rows.length === 1 ? "check" : "checks";
      st.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " " + unit;
    }
    const thead = mk("thead", {}, mk("tr", {},
      mk("th", { textContent: "Check" }),
      mk("th", { textContent: "Area" }),
      mk("th", { textContent: "Maps" }),
      mk("th", { textContent: "Open in" })
    ));
    const tbody = mk("tbody", {}, ...shown.map(r => {
      const bMap = mk("button", { className: "dt-btn hot", textContent: "Map", title: "Show check on 3D Map" });
      bMap.addEventListener("click", () => {
        if (window.DevTools && typeof window.DevTools.switchTab === "function") window.DevTools.switchTab("map");
        const openFn = typeof openCheck === "function" ? openCheck : (window && typeof window.openCheck === "function" ? window.openCheck : null);
        if (openFn) openFn(r.n);
      });
      const bLogic = mk("button", { className: "dt-btn", textContent: "Logic", title: "Filter Logic Editor to this check" });
      bLogic.addEventListener("click", () => {
        E.sub = "edit";
        E.q = r.n || "";
        E.kind = "";
        E.area = "";
        E.file = "";
        E.ver = "";
        if (byId("le-q")) byId("le-q").value = E.q;
        if (byId("le-kind")) byId("le-kind").value = "";
        if (byId("le-area")) byId("le-area").value = "";
        if (byId("le-file")) byId("le-file").value = "";
        if (byId("le-ver")) byId("le-ver").value = "";
        if (!E.loaded) ensureLoaded(false);
        render();
        syncHash(true);
      });
      return mk("tr", {},
        mk("td", { textContent: r.n || "" }),
        mk("td", { textContent: r.area || "" }),
        mk("td", { textContent: (r.maps || []).join(", ") }),
        mk("td", {}, mk("div", { className: "dt-acts" }, bMap, bLogic))
      );
    }));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  function render() {
    const wrap = byId("le-table"), st = byId("le-status");
    document.querySelectorAll("#logic-subtabs button").forEach(b => b.classList.toggle("on", b.dataset.sub === E.sub));
    if (byId("le-wrap")) byId("le-wrap").style.display = E.sub === "edit" ? "flex" : "none";
    if (byId("cross-wrap")) byId("cross-wrap").style.display = E.sub === "cross" ? "flex" : "none";
    if (byId("vd-wrap")) byId("vd-wrap").style.display = E.sub === "drops" ? "flex" : "none";
    if (byId("deps")) byId("deps").style.display = E.sub === "deps" ? "block" : "none";
    if (byId("dc-wrap")) byId("dc-wrap").style.display = E.sub === "data_checks" ? "flex" : "none";
    if (st) {
      st.style.display = (E.sub === "edit" || E.sub === "cross" || E.sub === "drops" || E.sub === "data_checks") ? "" : "none";
      if (E.sub === "data_checks") st.textContent = "";
    }
    renderLogicHelp();
    if (E.sub === "cross") { ensureCrossLoaded(false); renderCross(); return; }
    if (E.sub === "drops") { ensureDropsLoaded(false); renderDrops(); return; }
    if (E.sub === "data_checks") { ensureDataChecksLoaded(false); renderDataChecks(); return; }
    if (E.sub !== "edit" || !E.loaded || !wrap) return;

    const list = filtered();
    const shown = list.slice(0, 350);
    const verN = list.filter(r => r.verified).length;
    if (st) st.textContent = shown.length + (list.length > shown.length ? " of " + list.length : "") + " rows (" + verN + " verified, " + (list.length - verN) + " unverified)";

    const allChk = mk("input", { type: "checkbox", title: "Select all shown rows" });
    allChk.checked = shown.length > 0 && shown.every(r => E.selected.has(rowKey(r)));
    allChk.addEventListener("change", () => {
      shown.forEach(r => { if (allChk.checked) E.selected.add(rowKey(r)); else E.selected.delete(rowKey(r)); });
      updateBatchBar(); render();
    });

    const thead = mk("thead", {}, mk("tr", {},
      mk("th", {}, allChk),
      mk("th", { textContent: "Name" }),
      mk("th", { textContent: "Area" }),
      mk("th", { textContent: "Kind" }),
      mk("th", { textContent: "Status" }),
      mk("th", { textContent: "Region / Rule" }),
      mk("th", { textContent: "File" }),
      mk("th", { textContent: "Actions" })
    ));

    const tbody = mk("tbody", {}, ...shown.map(r => {
      const k = rowKey(r);
      const cb = mk("input", { type: "checkbox", checked: E.selected.has(k) });
      cb.addEventListener("change", () => {
        if (cb.checked) E.selected.add(k); else E.selected.delete(k);
        updateBatchBar();
      });
      const bEdit = mk("button", { className: "dt-btn hot", textContent: "Edit" });
      bEdit.addEventListener("click", () => openEditDrawer(r));
      const bMap = mk("button", { className: "dt-btn", textContent: "Map" });
      bMap.addEventListener("click", () => {
        if (r.hashes && r.hashes[0]) window.DevTools.openMapActor(r.folder || "", r.hashes[0], {});
        else { window.DevTools.switchTab("map"); if (typeof openCheck === "function") openCheck(r.name); }
      });
      const bDeps = mk("button", { className: "dt-btn", textContent: "Deps" });
      bDeps.addEventListener("click", () => { E.sub = "deps"; render(); if (typeof depShow === "function") depShow("check:" + r.name); });
      return mk("tr", { className: E.selected.has(k) ? "le-sel" : "" },
        mk("td", {}, cb),
        mk("td", { textContent: r.name }),
        mk("td", { textContent: r.area }),
        mk("td", {}, mk("span", { className: "dt-pill dim", textContent: r.kind })),
        mk("td", {}, mk("span", { className: pillClass(r.status), textContent: r.status })),
        mk("td", { className: "soft", textContent: [r.region, r.rule].filter(Boolean).join(" · ") }),
        mk("td", { className: "soft", textContent: r.file.replace(".json", "") }),
        mk("td", {}, mk("div", { className: "dt-acts" }, bEdit, bMap, bDeps))
      );
    }));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
    updateBatchBar();
  }

  function syncHash(push) {
    if (window.DevTools && window.DevTools.currentTab() === "logic") window.DevTools.syncHash(!!push);
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (E.sub === "deps") {
      p.set("sub", "deps");
      if (typeof D !== "undefined" && D.root) p.set("dep", D.root);
      return p.toString();
    }
    if (E.sub === "cross") {
      p.set("sub", "cross");
      if (C.area) p.set("carea", C.area);
      if (C.scope && C.scope !== "locations") p.set("cscope", C.scope);
      if (C.status && C.status !== "needs") p.set("cstatus", C.status);
      if (C.tol && C.tol !== "0.5") p.set("ctol", C.tol);
      if (C.q) p.set("cq", C.q);
      return p.toString();
    }
    if (E.sub === "drops") {
      p.set("sub", "drops");
      if (V.mode && V.mode !== "mm") p.set("vmode", V.mode);
      if (V.area) p.set("varea", V.area);
      if (V.file) p.set("vfile", V.file);
      if (V.q) p.set("vq", V.q);
      return p.toString();
    }
    if (E.sub === "data_checks") {
      p.set("sub", "data_checks");
      if (DC.q) p.set("q", DC.q);
      return p.toString();
    }
    if (E.q) p.set("q", E.q);
    if (E.kind) p.set("kind", E.kind);
    if (E.area) p.set("area", E.area);
    if (E.file) p.set("file", E.file);
    if (E.ver) p.set("ver", E.ver);
    return p.toString();
  }

  async function applyHash(p) {
    const rawSub = (p.get("sub") || "").toLowerCase();
    const sub = (rawSub === "deps" || (p.get("tab") || "").toLowerCase() === "deps") ? "deps"
      : (rawSub === "cross" ? "cross"
      : (rawSub === "drops" ? "drops"
      : ((rawSub === "data_checks" || rawSub === "checks") ? "data_checks" : "edit")));
    E.sub = sub;
    const qParam = p.get("q");
    const fParam = p.get("filter");
    const resolvedQ = qParam !== null ? qParam : (fParam !== null ? fParam : "");
    E.q = sub === "edit" ? resolvedQ : "";
    E.kind = p.get("kind") || "";
    E.area = p.get("area") || "";
    E.file = p.get("file") || "";
    E.ver = p.get("ver") || "";
    if (byId("le-q")) byId("le-q").value = E.q;
    if (byId("le-ver")) byId("le-ver").value = E.ver;
    if (sub === "data_checks") {
      DC.q = resolvedQ;
      if (byId("dc-q")) byId("dc-q").value = DC.q;
      render();
      await ensureDataChecksLoaded(false);
      renderDataChecks();
      return;
    }
    if (sub === "cross") {
      C.area = p.get("carea") || "";
      C.scope = p.get("cscope") || "locations";
      C.status = p.get("cstatus") || "needs";
      C.tol = p.get("ctol") || "0.5";
      C.q = p.get("cq") || "";
      if (byId("cross-q")) byId("cross-q").value = C.q;
      if (byId("cross-scope")) byId("cross-scope").value = C.scope;
      if (byId("cross-status")) byId("cross-status").value = C.status;
      if (byId("cross-tol")) byId("cross-tol").value = C.tol;
      render();
      await ensureCrossLoaded(false);
      if (byId("cross-area")) byId("cross-area").value = C.area;
      renderCross();
      return;
    }
    if (sub === "drops") {
      V.mode = p.get("vmode") === "unm" ? "unm" : "mm";
      V.area = p.get("varea") || "";
      V.file = p.get("vfile") || "";
      V.q = p.get("vq") || "";
      if (byId("vd-q")) byId("vd-q").value = V.q;
      render();
      await ensureDropsLoaded(false);
      if (byId("vd-area")) byId("vd-area").value = V.area;
      if (byId("vd-file")) byId("vd-file").value = V.file;
      renderDrops();
      return;
    }
    await ensureLoaded(false);
    if (byId("le-kind")) byId("le-kind").value = E.kind;
    if (byId("le-area")) byId("le-area").value = E.area;
    if (byId("le-file")) byId("le-file").value = E.file;
    render();
    if (sub === "deps") {
      const dep = p.get("dep") || "";
      if (typeof D !== "undefined") D.on = true;
      if (dep) {
        if (typeof P !== "undefined" && P.checks && P.checks.length && typeof depRoot === "function") depRoot(dep);
        else if (typeof D !== "undefined") D.want = dep;
      }
    }
  }

  function initEditor() {
    document.querySelectorAll("#logic-subtabs button").forEach(b => {
      b.addEventListener("click", () => {
        E.sub = b.dataset.sub;
        if (E.sub === "edit" && !E.loaded) ensureLoaded(false);
        render();
        syncHash(true);
      });
    });
    const bind = (id, key, ev) => {
      const e = byId(id);
      if (e) e.addEventListener(ev || "change", () => { E[key] = e.value; render(); syncHash(false); });
    };
    bind("le-q", "q", "input"); bind("le-kind", "kind"); bind("le-area", "area"); bind("le-file", "file"); bind("le-ver", "ver");
    const pat = byId("le-pat"), st = byId("le-start");
    if (pat) pat.addEventListener("input", updateBatchBar);
    if (st) st.addEventListener("input", updateBatchBar);

    const clr = byId("le-clear");
    if (clr) clr.addEventListener("click", () => {
      E.q = E.kind = E.area = E.file = E.ver = "";
      ["le-q", "le-kind", "le-area", "le-file", "le-ver"].forEach(id => { const x = byId(id); if (x) x.value = ""; });
      render();
      syncHash(false);
    });

    const qUnvGs = byId("le-preset-gs");
    if (qUnvGs) qUnvGs.addEventListener("click", () => {
      E.kind = "gs"; E.ver = "unverified";
      if (byId("le-kind")) byId("le-kind").value = "gs";
      if (byId("le-ver")) byId("le-ver").value = "unverified";
      render();
      syncHash(true);
    });

    const bRename = byId("le-apply-name");
    if (bRename) bRename.addEventListener("click", () => {
      const list = selectedRows(), p = (byId("le-pat").value || "").trim();
      const start = Math.max(0, parseInt(byId("le-start").value || "1", 10) || 1);
      if (!list.length || !p) return;
      const edits = list.map((r, i) => ({ file: r.file, idx: r.idx, was: r.name, name: p + " " + (start + i) }));
      postEdits(edits, "Batch renamed " + edits.length + " locations");
    });

    const bVer = byId("le-apply-ver");
    if (bVer) bVer.addEventListener("click", () => {
      const list = selectedRows();
      if (!list.length) return;
      postEdits(list.map(r => ({ file: r.file, idx: r.idx, was: r.name, verified: true })), "Marked verified");
    });

    const bUnv = byId("le-apply-unver");
    if (bUnv) bUnv.addEventListener("click", () => {
      const list = selectedRows();
      if (!list.length) return;
      postEdits(list.map(r => ({ file: r.file, idx: r.idx, was: r.name, verified: false })), "Marked unverified");
    });

    const bArea = byId("le-apply-area");
    if (bArea) bArea.addEventListener("click", () => {
      const list = selectedRows();
      const areaVal = (byId("le-batch-area") && byId("le-batch-area").value || "").trim();
      if (!list.length || !areaVal) return;
      const edits = buildBatchAreaEdits(list, areaVal);
      postEdits(edits, "Updated area to " + areaVal + " on " + edits.length + " row(s)");
    });

    const bRenArea = byId("le-rename-area-btn");
    if (bRenArea) bRenArea.addEventListener("click", async () => {
      RA.open = !RA.open;
      if (RA.open && !E.loaded) await ensureLoaded(false);
      renderRenameAreaPanel();
    });

    const bUnc = byId("unc-btn");
    if (bUnc) bUnc.addEventListener("click", () => { toggleUncovered(); });

    if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
      window.addEventListener("keydown", handleMapVerifyKey);
    }

    const bClearSel = byId("le-clearsel");
    if (bClearSel) bClearSel.addEventListener("click", () => { E.selected.clear(); updateBatchBar(); render(); });

    const cq = byId("cross-q"), ca = byId("cross-area"), cs = byId("cross-scope"), cst = byId("cross-status"), ctol = byId("cross-tol"), cref = byId("cross-refresh"), cclr = byId("cross-clear");
    if (cq) cq.addEventListener("input", () => { C.q = cq.value; renderCross(); syncHash(false); });
    if (ca) ca.addEventListener("change", () => { C.area = ca.value; renderCross(); syncHash(false); });
    if (cst) cst.addEventListener("change", () => { C.status = cst.value; renderCross(); syncHash(false); });
    if (cs) cs.addEventListener("change", () => { C.scope = cs.value; ensureCrossLoaded(true); syncHash(false); });
    if (ctol) ctol.addEventListener("change", () => { C.tol = ctol.value || "0.5"; ensureCrossLoaded(true); syncHash(false); });
    if (cref) cref.addEventListener("click", () => { ensureCrossLoaded(true); });
    if (cclr) cclr.addEventListener("click", () => {
      C.q = ""; C.area = ""; C.status = "needs"; C.scope = "locations"; C.tol = "0.5";
      if (cq) cq.value = "";
      if (ca) ca.value = "";
      if (cst) cst.value = "needs";
      if (cs) cs.value = "locations";
      if (ctol) ctol.value = "0.5";
      openCrossDrawer(null);
      ensureCrossLoaded(false);
      renderCross();
      syncHash(false);
    });

    const vmm = byId("vd-mode-mm"), vunm = byId("vd-mode-unm"), vq = byId("vd-q"), va = byId("vd-area"), vf = byId("vd-file"), vref = byId("vd-refresh"), vclr = byId("vd-clear");
    if (vmm) vmm.addEventListener("click", () => { V.mode = "mm"; openMismatchDrawer(null); renderDrops(); syncHash(true); });
    if (vunm) vunm.addEventListener("click", () => { V.mode = "unm"; openMismatchDrawer(null); renderDrops(); syncHash(true); });
    if (vq) vq.addEventListener("input", () => { V.q = vq.value; renderDrops(); syncHash(false); });
    if (va) va.addEventListener("change", () => { V.area = va.value; renderDrops(); syncHash(false); });
    if (vf) vf.addEventListener("change", () => { V.file = vf.value; renderDrops(); syncHash(false); });
    if (vref) vref.addEventListener("click", () => { ensureDropsLoaded(true); });
    if (vclr) vclr.addEventListener("click", () => {
      V.q = ""; V.area = ""; V.file = "";
      if (vq) vq.value = "";
      if (va) va.value = "";
      if (vf) vf.value = "";
      openMismatchDrawer(null);
      renderDrops();
      syncHash(false);
    });

    const dq = byId("dc-q"), dclr = byId("dc-clear");
    if (dq) dq.addEventListener("input", () => { DC.q = dq.value; renderDataChecks(); syncHash(false); });
    if (dclr) dclr.addEventListener("click", () => {
      DC.q = "";
      if (dq) dq.value = "";
      renderDataChecks();
      syncHash(false);
    });

    const helpBtn = byId("logic-help-btn"), helpPop = byId("logic-help");
    if (helpBtn && helpPop) {
      renderLogicHelp();
      helpBtn.addEventListener("click", e => {
        if (e && e.stopPropagation) e.stopPropagation();
        if (E.sub !== "data_checks") return;
        DC.helpOpen = !DC.helpOpen;
        renderLogicHelp();
      });
      if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
        document.addEventListener("click", e => {
          if (!DC.helpOpen) return;
          const t = e && e.target;
          if (isInside(t, helpBtn) || isInside(t, helpPop)) return;
          DC.helpOpen = false;
          renderLogicHelp();
        });
        document.addEventListener("keydown", e => {
          if (e && e.key === "Escape" && DC.helpOpen) {
            DC.helpOpen = false;
            renderLogicHelp();
          }
        });
      }
      if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
        window.addEventListener("keydown", e => {
          if (e && e.key === "Escape" && DC.helpOpen) {
            DC.helpOpen = false;
            renderLogicHelp();
          }
        });
      }
    }
  }

  window.CrossMap = {
    attachCard
  };

  window.LogicEditor = {
    open: async function (opts, filter) {
      if (typeof opts === "string") {
        opts = filter !== undefined ? { sub: opts, q: String(filter || "") } : { sub: opts };
      } else {
        opts = opts || {};
      }
      if (opts.sub) E.sub = opts.sub === "checks" ? "data_checks" : opts.sub;
      if (E.sub === "data_checks") {
        const nextQ = opts.q !== undefined ? opts.q : opts.filter;
        if (nextQ !== undefined) {
          DC.q = String(nextQ || "");
          if (byId("dc-q")) byId("dc-q").value = DC.q;
        }
        render();
        await ensureDataChecksLoaded(false);
        renderDataChecks();
        syncHash(false);
        return;
      }
      if (E.sub === "cross") {
        if (opts.crossArea !== undefined) {
          C.area = opts.crossArea || "";
          if (byId("cross-area")) byId("cross-area").value = C.area;
        }
        render();
        await ensureCrossLoaded(false);
        if (byId("cross-area")) byId("cross-area").value = C.area;
        renderCross();
        syncHash(false);
        return;
      }
      if (E.sub === "drops") {
        if (opts.vmode) V.mode = opts.vmode;
        if (opts.vq !== undefined) { V.q = opts.vq || ""; if (byId("vd-q")) byId("vd-q").value = V.q; }
        if (opts.varea !== undefined) { V.area = opts.varea || ""; if (byId("vd-area")) byId("vd-area").value = V.area; }
        render();
        await ensureDropsLoaded(false);
        if (byId("vd-area")) byId("vd-area").value = V.area;
        renderDrops();
        syncHash(false);
        return;
      }
      await ensureLoaded(false);
      if (opts.hashes && opts.hashes.length) {
        E.sub = "edit";
        E.selected.clear();
        const want = new Set(opts.hashes.map(String));
        E.rows.forEach(r => { if ((r.hashes || []).some(h => want.has(String(h)))) E.selected.add(rowKey(r)); });
        E.q = ""; if (byId("le-q")) byId("le-q").value = "";
        if (opts.area) { E.area = opts.area; if (byId("le-area")) byId("le-area").value = opts.area; }
      } else {
        const nextQ = opts.q !== undefined ? opts.q : opts.filter;
        if (E.sub === "edit" && nextQ !== undefined) {
          E.q = String(nextQ || "");
          if (byId("le-q")) byId("le-q").value = E.q;
        }
      }
      render();
      syncHash(false);
    },
    reload: function () {
      E.loaded = false;
      C.loaded = false;
      V.loaded = false;
      DC.loaded = false;
      W_REGIONS = null;
      if (window.DevTools && window.DevTools.currentTab() === "logic") {
        if (E.sub === "edit") ensureLoaded(true);
        else if (E.sub === "cross") ensureCrossLoaded(true);
        else if (E.sub === "drops") ensureDropsLoaded(true);
        else if (E.sub === "data_checks") ensureDataChecksLoaded(true);
      }
    },
    onLogicWinSaved: async function () {
      E.loaded = false;
      C.loaded = false;
      V.loaded = false;
      W_REGIONS = null;
      if (window.DevTools && window.DevTools.currentTab() === "logic" && E.sub === "edit") {
        await ensureLoaded(true);
        if (E.editing) {
          const updated = E.rows.find(x => x.file === E.editing.file && x.idx === E.editing.idx);
          if (updated) openEditDrawer(updated);
        }
      }
      if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.refreshMapActors) {
        await window.mapview.refreshMapActors();
      }
    },
    getHashParams,
    applyHash,
    onMapChange,
    onMapActorsRefreshed,
    drawUncovered,
    uncoveredClick,
    toggleUncovered,
    updateMapVerifiedCounter,
    handleMapVerifyKey,
    verifyCatalogRow,
    showDanglingBanner,
    submitRenameArea,
    helpers: {
      filterUncoveredItems,
      uncoveredCreateOptions,
      orderByTour,
      findNextUnverifiedOnMap,
      mapCatalogStats,
      areaSummary,
      buildBatchAreaEdits,
      isTypingTarget,
      applyVerifiedSnapshot,
      usesWorldLogic,
      defaultRegionForArea,
      suggestLogicRegion,
      buildRegionPicker,
      buildEditForm,
      buildCreatePanel,
      DEFAULT_UNCOVERED_CATS,
      OPTIONAL_UNCOVERED_CATS
    },
    _state: { E, U, MV, RA }
  };
  document.addEventListener("DOMContentLoaded", initEditor);
})();
