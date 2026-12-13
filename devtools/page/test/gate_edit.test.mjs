import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");

function createFakeDom() {
  const winListeners = new Map();
  const docListeners = new Map();

  function addReg(reg, type, fn, cap) {
    if (!reg.has(type)) reg.set(type, []);
    reg.get(type).push({ fn, cap: !!cap });
  }

  function fireReg(reg, ev) {
    const list = (reg.get(ev.type) || []).slice();
    for (const item of list) {
      if (ev._stopImm) break;
      item.fn(ev);
    }
  }

  function makeEvent(init) {
    const ev = {
      type: "",
      button: 0,
      clientX: 0,
      clientY: 0,
      shiftKey: false,
      ctrlKey: false,
      metaKey: false,
      altKey: false,
      key: "",
      pointerId: 1,
      repeat: false,
      defaultPrevented: false,
      _stop: false,
      _stopImm: false,
      preventDefault() { ev.defaultPrevented = true; },
      stopPropagation() { ev._stop = true; },
      stopImmediatePropagation() { ev._stopImm = true; ev._stop = true; },
      ...(init || {}),
    };
    return ev;
  }

  let root = null;

  function mkEl(tag, props, ...kids) {
    const listeners = [];
    const styleObj = {};
    let text = "";
    const node = {
      tagName: String(tag).toUpperCase(),
      id: "",
      className: "",
      value: "",
      checked: false,
      disabled: false,
      title: "",
      type: "",
      placeholder: "",
      size: 0,
      width: 800,
      height: 600,
      parentNode: null,
      children: [],
      dataset: {},
      attrs: {},
      classList: { toggle() {}, add() {}, remove() {}, contains() { return false; } },
      setAttribute(k, v) { node.attrs[k] = String(v); },
      getAttribute(k) { return node.attrs[k]; },
      setPointerCapture() {},
      focus() {},
      getBoundingClientRect() { return { left: 0, top: 0, width: node.width || 800, height: node.height || 600 }; },
      addEventListener(type, fn, cap) { listeners.push({ type, fn, cap: !!cap }); },
      dispatchEvent(init) {
        const ev = makeEvent({ target: node, ...(init || {}) });
        for (const l of listeners.slice()) {
          if (l.type === ev.type && l.cap) {
            l.fn(ev);
            if (ev._stopImm) return !ev.defaultPrevented;
          }
        }
        if (!ev._stop) {
          for (const l of listeners.slice()) {
            if (l.type === ev.type && !l.cap) {
              l.fn(ev);
              if (ev._stopImm) return !ev.defaultPrevented;
            }
          }
        }
        return !ev.defaultPrevented;
      },
      click() { node.dispatchEvent({ type: "click" }); },
      contains(other) {
        let cur = other;
        while (cur) {
          if (cur === node) return true;
          cur = cur.parentNode;
        }
        return false;
      },
      querySelectorAll(sel) {
        const out = [];
        const walk = cur => {
          for (const ch of cur.children || []) {
            if (sel.startsWith(".") && String(ch.className || "").split(/\s+/).includes(sel.slice(1))) out.push(ch);
            else if (sel.startsWith("#") && ch.id === sel.slice(1)) out.push(ch);
            walk(ch);
          }
        };
        walk(node);
        return out;
      },
      remove() {
        if (!node.parentNode) return;
        const prev = node.parentNode.children;
        const idx = prev.indexOf(node);
        if (idx >= 0) prev.splice(idx, 1);
        node.parentNode = null;
      },
      append(...args) {
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          if (child.parentNode) {
            const prev = child.parentNode.children;
            const idx = prev.indexOf(child);
            if (idx >= 0) prev.splice(idx, 1);
          }
          child.parentNode = node;
          node.children.push(child);
        }
      },
      replaceChildren(...args) {
        for (const c of node.children) c.parentNode = null;
        node.children = [];
        text = "";
        node.append(...args);
      },
      before(...args) {
        const p = node.parentNode;
        if (!p) return;
        const idx = p.children.indexOf(node);
        if (idx < 0) return;
        const add = [];
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          if (child.parentNode) {
            const prev = child.parentNode.children;
            const prevIdx = prev.indexOf(child);
            if (prevIdx >= 0) prev.splice(prevIdx, 1);
          }
          child.parentNode = p;
          add.push(child);
        }
        p.children.splice(idx, 0, ...add);
      },
    };
    Object.defineProperty(node, "isConnected", {
      enumerable: true,
      get() {
        let cur = node;
        while (cur) {
          if (cur === root) return true;
          cur = cur.parentNode;
        }
        return false;
      },
    });
    Object.defineProperty(node, "style", {
      enumerable: true,
      get() { return styleObj; },
      set(v) {
        if (typeof v === "string") {
          styleObj.cssText = v;
          for (const part of v.split(";")) {
            const idx = part.indexOf(":");
            if (idx < 0) continue;
            const k = part.slice(0, idx).trim().replace(/-([a-z])/g, (_, c) => c.toUpperCase());
            const val = part.slice(idx + 1).trim();
            if (k) styleObj[k] = val;
          }
        } else if (v && typeof v === "object") Object.assign(styleObj, v);
      },
    });
    Object.defineProperty(node, "textContent", {
      enumerable: true,
      get() {
        if (node.children.length) return text + node.children.map(c => c.textContent).join("");
        return text;
      },
      set(v) {
        for (const c of node.children) c.parentNode = null;
        node.children = [];
        text = v === null || v === undefined ? "" : String(v);
      },
    });
    if (props) Object.assign(node, props);
    if (kids.length) node.append(...kids);
    return node;
  }

  root = mkEl("body", { dataset: { tab: "map" } });
  const gl = mkEl("canvas", { id: "gl", width: 800, height: 600 });
  const emBtn = mkEl("button", { id: "em-btn" });
  const emPanel = mkEl("div", { id: "em-panel" },
    mkEl("div", { id: "em-place" }),
    mkEl("div", { id: "em-pal" }),
    mkEl("div", { id: "em-origins" }),
    mkEl("div", { id: "em-marks" }),
    mkEl("div", { id: "em-info" }),
    mkEl("select", { id: "em-fill" }),
    mkEl("span", { id: "em-fill-note" }),
    mkEl("button", { id: "em-export-btn" }),
    mkEl("pre", { id: "em-export-out" }),
    mkEl("span", { id: "em-export-state" }),
  );
  const svPanel = mkEl("div", { id: "sv-panel" }, mkEl("div", { id: "sv-gates" }));
  root.append(gl, emBtn, emPanel, svPanel);

  function findById(node, id) {
    if (node.id === id) return node;
    for (const c of node.children) {
      const hit = findById(c, id);
      if (hit) return hit;
    }
    return null;
  }

  const document = {
    body: root,
    createElement: tag => mkEl(tag),
    getElementById: id => findById(root, id),
    addEventListener: (type, fn, cap) => addReg(docListeners, type, fn, cap),
    dispatchEvent: init => {
      const ev = makeEvent({ target: root, ...(init || {}) });
      fireReg(docListeners, ev);
      return !ev.defaultPrevented;
    },
  };

  const windowObj = {
    addEventListener: (type, fn, cap) => addReg(winListeners, type, fn, cap),
    dispatchEvent: init => {
      const ev = makeEvent({ target: root, ...(init || {}) });
      fireReg(winListeners, ev);
      return !ev.defaultPrevented;
    },
  };

  return {
    windowObj,
    document,
    $: id => document.getElementById(id),
    el: (tag, props, ...kids) => {
      const e = Object.assign(document.createElement(tag), props || {});
      e.append(...kids);
      return e;
    },
    gl,
    emBtn,
  };
}

function loadApp(mockFetch, extra) {
  const dom = createFakeDom();
  const frameObj = { w: 800, h: 600, e: [0, 50, 0], f: [0, -1, 0], r: [1, 0, 0], u: [0, 0, 1], ax: 5, k: 5 };
  const add = (a, b, k) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
  const project = (F, p) => {
    const dz = F.e[1] - p[1];
    if (dz <= 0.1) return null;
    return [(p[0] / dz * F.ax + 1) * F.w / 2, (1 - p[2] / dz * F.k) * F.h / 2];
  };
  const pickGround = (x, y) => {
    const dx = (x / frameObj.w * 2 - 1) / frameObj.ax;
    const dy = (1 - y / frameObj.h * 2) / frameObj.k;
    return [dx * frameObj.e[1], 0, dy * frameObj.e[1]];
  };

  const sandbox = {
    console,
    Math,
    Number,
    String,
    Array,
    Object,
    Set,
    Map,
    JSON,
    BigInt,
    Error,
    DataView,
    Uint8Array,
    TextDecoder,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    requestAnimationFrame: () => 1,
    cancelAnimationFrame: () => {},
    devicePixelRatio: 1,
    window: dom.windowObj,
    document: dom.document,
    $: dom.$,
    el: dom.el,
    S: {
      map: { name: "KokiriForest_Child" },
      maps: [{ name: "KokiriForest_Child", age: "child" }],
      look: { boxes: false },
    },
    drag: null,
    add,
    frame: () => frameObj,
    project,
    pickGround,
    pickHit: (x, y) => ({ at: pickGround(x, y), normal: [0, 1, 0] }),
    rightv: () => [1, 0, 0],
    fwd: () => [0, 0, 1],
    inCut: () => true,
    isEnemy: () => false,
    touch: () => {},
    rebuild: () => {},
    gsClose: () => {},
    svClose: () => {},
    cpButtons: () => {},
    fetch: mockFetch || (async () => ({ ok: true, status: 200, json: async () => ({}) })),
    ...(extra || {}),
  };

  vm.createContext(sandbox);
  for (const f of ["api.js", "enemies.js", "gate-edit.js", "undo.js", "move.js"]) {
    const code = fs.readFileSync(path.join(pageDir, f), "utf8");
    vm.runInContext(code, sandbox, { filename: f });
  }
  vm.runInContext(
    "this.EM = EM; this.GED = GED; this.UNDO = UNDO; this.MV = MV; this.undoBase = undoBase; this.emRec = emRec; this.gedRow = gedRow; this.gedKey = gedKey; this.emGuard = emGuard; this._setEmAim = v => { emAim = v; }; this._getEmAim = () => emAim;",
    sandbox
  );
  sandbox._dom = dom;
  sandbox._frame = frameObj;
  sandbox._project = p => project(frameObj, p);
  return sandbox;
}

function makeServer(init) {
  const state = {
    placements: JSON.parse(JSON.stringify((init && init.placements) || [])),
    gates: JSON.parse(JSON.stringify((init && init.gates) || {})),
    pVer: 1,
    gVer: 1,
    pRev: 1,
    gRev: 1,
    calls: [],
    failPlacementEdit: (init && init.failPlacementEdit) || null,
    failGateEdit: (init && init.failGateEdit) || null,
  };
  const pRevs = () => Object.fromEntries(state.placements.map(r => [r.id, r._rev || `pr${state.pRev}`]));
  const gRevs = () => Object.fromEntries(Object.entries(state.gates).map(([k, v]) => [k, v._rev || `gr${state.gRev}`]));
  const stripRev = r => {
    const c = JSON.parse(JSON.stringify(r));
    delete c._rev;
    return c;
  };
  const gateRows = map => {
    const base = map.replace(/_(Adult|Child).*$/, "");
    return Object.entries(state.gates)
      .filter(([, g]) => (g.barrier ? g.barrier.map === map : (g.map === map || g.map === base)))
      .map(([id, g]) => ({
        id,
        name: (g.barrier && g.barrier.name) ?? g.name ?? null,
        walls: (g.barrier && g.barrier.walls) || g.walls || [],
        zone: (g.barrier && g.barrier.zone) || null,
        held: (g.barrier && g.barrier.held) ?? null,
        spot: (g.barrier && g.barrier.spot) ?? null,
        watches: (g.watches || []).map(w => (typeof w === "string" ? w : w.placement)),
        opens: g.opens ?? null,
      }));
  };

  const fetch = async (url, opts) => {
    const method = (opts && opts.method) || "GET";
    const body = opts && opts.body ? JSON.parse(opts.body) : null;
    state.calls.push({ method, url, body });

    if (url.startsWith("/api/placements/edit")) {
      if (state.failPlacementEdit) {
        const err = state.failPlacementEdit(body, state);
        if (err) return { ok: false, status: err.status || 409, json: async () => ({ error: err.error }) };
      }
      if (body.op === "delete") {
        const index = state.placements.findIndex(r => r.id === body.id);
        if (index < 0) return { ok: false, status: 404, json: async () => ({ error: `not found ${body.id}` }) };
        const [removed] = state.placements.splice(index, 1);
        state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ version: `pv${state.pVer}`, index, text: JSON.stringify(stripRev(removed)), changed: true }) };
      }
      if (body.op === "add") {
        const rec = JSON.parse(body.raw || JSON.stringify(body.record));
        rec._rev = `pr${++state.pRev}`;
        const idx = typeof body.index === "number" ? body.index : state.placements.length;
        state.placements.splice(idx, 0, rec);
        state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: rec.id, version: `pv${state.pVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
      if (body.op === "update") {
        const rec = state.placements.find(r => r.id === body.id);
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: `not found ${body.id}` }) };
        Object.assign(rec, body.record || {});
        for (const k of body.unset || []) delete rec[k];
        rec._rev = `pr${++state.pRev}`;
        state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: rec.id, version: `pv${state.pVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
    }

    if (url.startsWith("/api/placements?")) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          version: `pv${state.pVer}`,
          revs: pRevs(),
          placements: state.placements.map(stripRev),
        }),
      };
    }

    if (url.startsWith("/api/enemies/placements?")) {
      return {
        ok: true,
        status: 200,
        json: async () => ({ rows: state.placements.map(stripRev), behaviors: {} }),
      };
    }

    if (url.startsWith("/api/enemies/gates?")) {
      const m = new URLSearchParams(url.split("?")[1]).get("map");
      return { ok: true, status: 200, json: async () => ({ map: m, rows: gateRows(m) }) };
    }

    if (url.startsWith("/api/gates/zone-check?")) {
      return { ok: true, status: 200, json: async () => ({ level: "ok", text: "ok" }) };
    }

    if (url.startsWith("/api/gates/edit")) {
      if (state.failGateEdit) {
        const err = state.failGateEdit(body, state);
        if (err) return { ok: false, status: err.status || 409, json: async () => ({ error: err.error }) };
      }
      if (body.op === "update") {
        const rec = state.gates[body.id];
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: `gate ${body.id} missing` }) };
        Object.assign(rec, body.record || {});
        for (const k of body.unset || []) delete rec[k];
        rec._rev = `gr${++state.gRev}`;
        state.gVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: body.id, version: `gv${state.gVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
      if (body.op === "delete") {
        const rec = state.gates[body.id];
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: `gate ${body.id} missing` }) };
        delete state.gates[body.id];
        state.gVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: body.id, version: `gv${state.gVer}`, rev: null, record: null, changed: true, text: JSON.stringify(stripRev(rec)) }) };
      }
    }

    if (url.startsWith("/api/gates?")) {
      const revs = gRevs();
      const gates = Object.fromEntries(Object.entries(state.gates).map(([k, v]) => [k, stripRev(v)]));
      return { ok: true, status: 200, json: async () => ({ version: `gv${state.gVer}`, revs, gates }) };
    }

    return { ok: true, status: 200, json: async () => ({}) };
  };

  return { state, fetch };
}

function seedGateState(ctx, srv, mapName = "KokiriForest_Child") {
  const base = ctx.undoBase(mapName);
  ctx.EM.open = true;
  ctx.EM.name = mapName;
  ctx.EM.baseRows = srv.state.placements.map(r => ctx.emRec(r));
  ctx.emSyncRows();
  ctx.GED.ver = `gv${srv.state.gVer}`;
  ctx.GED.revs = Object.fromEntries(Object.keys(srv.state.gates).map(k => [k, srv.state.gates[k]._rev || "gr1"]));
  ctx.GED.recs = JSON.parse(JSON.stringify(srv.state.gates));
  ctx.EM.gates = Object.entries(srv.state.gates).map(([id, rec]) => ctx.gedRow(id, rec));
  return base;
}

test("1. zone yaw rotation is disabled in handles/drag and nonzero yaw warns with reset button", async () => {
  const srv = makeServer({
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: {
          name: "Turned Gate",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: true,
          spot: [0, 0, -2],
          zone: { center: [0, 0, 0], half: [2, 2], height: 8, yaw: Math.PI / 4 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const z0 = ctx.EM.gates[0].zone;
  const oldTurnVec = [Math.sin(z0.yaw) * (z0.half[1] + 3), Math.cos(z0.yaw) * (z0.half[1] + 3)];
  const oldTurnPt = ctx._project([z0.center[0] + oldTurnVec[0], z0.center[1], z0.center[2] + oldTurnVec[1]]);
  assert.equal(ctx.gedHandle(oldTurnPt[0], oldTurnPt[1]), null);

  const cornerPt = ctx._project([0, 0, Math.SQRT2 * 2]);
  const cornerHit = ctx.gedHandle(cornerPt[0], cornerPt[1]);
  assert.ok(cornerHit);
  assert.equal(cornerHit.mode, "corner");

  ctx.GED.mg = "extra/gate_01";
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: cornerPt[0], clientY: cornerPt[1] });
  assert.equal(ctx.GED.drag, null);
  ctx.GED.mg = "";

  const gt = ctx.EM.gates.find(g => g.id === "extra/gate_01");
  ctx.gedZoneDrag({ id: "extra/gate_01", zone: true, mode: "move", from: JSON.parse(JSON.stringify(gt.zone)), start: [0, 0, 0] }, [1, 0, 1]);
  assert.equal(gt.zone.yaw, 0);

  gt.zone.yaw = Math.PI / 4;
  ctx.gedZoneDrag({ id: "extra/gate_01", zone: true, mode: "corner", corner: 2, from: JSON.parse(JSON.stringify(gt.zone)) }, [3, 0, 3]);
  assert.equal(gt.zone.yaw, 0);

  gt.zone.yaw = Math.PI / 4;
  ctx.GED.chk["extra/gate_01"] = { key: ctx.gedKey(gt.zone), level: "ok", text: "ok" };
  ctx.emInfo();
  const note = ctx.$("ged-zone-note");
  const resetBtn = ctx.$("ged-zone-reset-yaw");
  assert.ok(resetBtn);
  assert.match(note.textContent, /Zone rotation \(45 deg\) is ignored by the randomizer; keep yaw 0/);
  assert.equal(note.style.color, "#ff4d4d");

  resetBtn.dispatchEvent({ type: "click" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(srv.state.gates["extra/gate_01"].barrier.zone.yaw, 0);
  assert.equal(ctx.EM.gates[0].zone.yaw, 0);
  assert.equal(ctx.$("ged-zone-reset-yaw"), null);
});

test("2. hovering an enemy while EM.gsel is set keeps Gate Editor controls and #ged-name intact", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: {
          name: "Forest Exit",
          map: "KokiriForest_Child",
          walls: [[[0, 0, -3], [4, 0, -3]]],
          held: false,
          zone: { center: [2, 0, 2], half: [1, 1], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const nameInput = ctx.$("ged-name");
  const hoverBox = ctx.$("em-gate-hover");
  assert.ok(nameInput);
  assert.ok(hoverBox);
  assert.equal(hoverBox.style.display, "none");
  nameInput.value = "Unsaved Typed Gate";

  const p1Screen = ctx._project([0, 0, 0]);
  ctx._dom.gl.dispatchEvent({ type: "pointermove", clientX: p1Screen[0], clientY: p1Screen[1] });
  assert.equal(ctx.EM.hover.id, "p1");
  assert.equal(ctx.$("ged-name"), nameInput);
  assert.equal(ctx.$("ged-name").value, "Unsaved Typed Gate");
  assert.equal(hoverBox.style.display, "");
  assert.equal(hoverBox.textContent, "Pointing at Enemy_Keese (hand, guard of extra/gate_01)");

  const emptyScreen = ctx._project([8, 0, 8]);
  ctx._dom.gl.dispatchEvent({ type: "pointermove", clientX: emptyScreen[0], clientY: emptyScreen[1] });
  assert.equal(ctx.EM.hover, null);
  assert.equal(ctx.$("ged-name"), nameInput);
  assert.equal(ctx.$("ged-name").value, "Unsaved Typed Gate");
  assert.equal(hoverBox.style.display, "none");
  assert.equal(hoverBox.textContent, "");
});

test("3. emGuard and emGuards recognize both r.gate and watch-only placements", async () => {
  const srv = makeServer({
    placements: [
      { id: "p_direct", kind: "Enemy_Stalfos", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p_baba_1", kind: "Enemy_DekuBaba", origin: "vanilla", pos: [2, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p_other", kind: "Enemy_Keese", origin: "hand", pos: [4, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -2], [2, 0, -2]]], held: false },
      },
      "extra/gate_06": {
        map: "KokiriForest",
        watches: [{ placement: "p_baba_1", reads: ["Dead", "Logic_Alive"], counted: true }, { placement: "p_baba_2", reads: ["Dead", "Logic_Alive"], counted: true }],
        barrier: { name: "Deku Path", map: "KokiriForest_Child", walls: [[[2, 0, -2], [4, 0, -2]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const fillRow = { id: "p_baba_2", kind: "Enemy_DekuBaba", origin: "fill", fill: 1, pos: [3, 0, 0], rot_y: 0, age: "child", room: 0 };
  const draftRow = { id: "p_baba_2", kind: "Enemy_DekuBaba", origin: "preview", draft: true, pos: [3, 0, 0], rot_y: 0, age: "child", room: 0 };
  ctx.EM.fillRows = [fillRow];
  ctx.EM.previewRows = [draftRow];
  ctx.emSyncRows();

  const direct = ctx.EM.rows.find(r => r.id === "p_direct");
  const baba1 = ctx.EM.rows.find(r => r.id === "p_baba_1");
  const other = ctx.EM.rows.find(r => r.id === "p_other");
  const gate01 = ctx.EM.gates.find(g => g.id === "extra/gate_01");
  const gate06 = ctx.EM.gates.find(g => g.id === "extra/gate_06");

  assert.equal(ctx.emGuard(direct), true);
  assert.equal(ctx.emGuard(baba1), true);
  assert.equal(ctx.emGuard(other), false);
  assert.equal(ctx.emGuard(fillRow), false);
  assert.equal(ctx.emGuard(draftRow), false);

  assert.deepEqual(Array.from(ctx.emGuards(gate01), r => r.id), ["p_direct"]);
  assert.deepEqual(Array.from(ctx.emGuards(gate06), r => r.id), ["p_baba_1"]);
  assert.deepEqual(Array.from(ctx.emGuardOf(baba1)), ["extra/gate_06"]);
  assert.match(ctx.emHoverText(baba1), /guard of extra\/gate_06/);

  ctx.GED.mg = "extra/gate_06";
  await ctx.gedGuardToggle(gate06, baba1);
  assert.deepEqual(srv.state.gates["extra/gate_06"].watches.map(w => w.placement), ["p_baba_2"]);
  assert.equal(srv.state.calls.some(c => c.url.startsWith("/api/placements/edit")), false);
  await ctx.undoRun();
  assert.deepEqual(srv.state.gates["extra/gate_06"].watches.map(w => w.placement), ["p_baba_1", "p_baba_2"]);
  ctx.GED.mg = "";
});

test("4. gedRun / gedSync sync name and held, require extra/gate/NN/0 to un-hold, and preserve Not saved across gedReload", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: {
          name: "Old Name",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: true,
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  let heldCb = ctx.$("ged-held");
  assert.equal(heldCb.checked, true);
  heldCb.checked = false;
  heldCb.dispatchEvent({ type: "change" });
  assert.equal(heldCb.checked, true);
  assert.equal(ctx.GED.msg, "Cannot un-hold gate_01: the randomizer requires placement extra/gate/01/0 when un-held.");
  assert.equal(srv.state.calls.filter(c => c.url.startsWith("/api/gates/edit")).length, 0);

  srv.state.gates["extra/gate_01"].barrier.spot = [1, 0, 1];
  ctx.GED.recs["extra/gate_01"].barrier.spot = [1, 0, 1];
  ctx.EM.gates[0].spot = [1, 0, 1];
  ctx.EM.baseRows[0].gate = "extra/gate_01";
  ctx.emSyncRows();
  ctx.emInfo();
  heldCb = ctx.$("ged-held");
  heldCb.checked = false;
  heldCb.dispatchEvent({ type: "change" });
  assert.equal(heldCb.checked, true);
  assert.equal(ctx.GED.msg, "Cannot un-hold gate_01: the randomizer requires placement extra/gate/01/0 when un-held.");
  assert.equal(srv.state.calls.filter(c => c.url.startsWith("/api/gates/edit")).length, 0);

  const ownSlot = { id: "extra/gate/01/0", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [1, 0, 1], rot_y: 0, age: "child", room: 0 };
  srv.state.placements.push(ownSlot);
  ctx.EM.baseRows.push(ownSlot);
  ctx.emSyncRows();
  ctx.emInfo();
  heldCb = ctx.$("ged-held");
  heldCb.checked = false;
  heldCb.dispatchEvent({ type: "change" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.EM.gates[0].held, false);
  assert.equal(ctx.GED.recs["extra/gate_01"].barrier.held, false);
  assert.equal(ctx.UNDO.steps.length, 1);

  await ctx.undoRun();
  assert.equal(ctx.EM.gates[0].held, true);
  assert.equal(ctx.GED.recs["extra/gate_01"].barrier.held, true);
  assert.equal(ctx.$("ged-held").checked, true);

  ctx.$("ged-name").value = "Renamed Gate";
  ctx.$("ged-name-save").dispatchEvent({ type: "click" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.EM.gates[0].name, "Renamed Gate");
  assert.equal(ctx.$("ged-name").value, "Renamed Gate");
  assert.equal(ctx.$("ged-msg").textContent, "Saved: renamed gate to Renamed Gate.");

  await ctx.undoRun();
  assert.equal(ctx.EM.gates[0].name, "Old Name");
  assert.equal(ctx.$("ged-name").value, "Old Name");

  srv.state.failGateEdit = () => ({ status: 409, error: "gate changed on disk" });
  await ctx.gedRun("extra/gate_01", { name: "Conflict Name" }, "renamed gate to Conflict Name");
  assert.equal(ctx.GED.msg, "Not saved: gate changed on disk");
  assert.equal(ctx.$("ged-msg").textContent, "Not saved: gate changed on disk");
  assert.ok(srv.state.calls.some(c => c.url.startsWith("/api/enemies/gates?")));
});

test("5. #gl pointerdown in move.js does not start MV.drag when GED.add, GED.nw, GED.mg, or GED.drag is active", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -4], [4, 0, -4]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const pt = ctx._project([0, 0, 0]);

  ctx.GED.add = { id: "extra/gate_01", p1: null };
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.add = null;

  ctx.GED.nw = { name: "New Gate", map: "KokiriForest_Child", pts: [] };
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.nw = null;

  ctx.EM.gsel = "extra/gate_01";
  ctx.GED.mg = "extra/gate_01";
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.mg = "";
  ctx.EM.gsel = "";

  ctx.GED.drag = { id: "extra/gate_01", wi: 0, end: 0, from: [[[0, 0, -4], [4, 0, -4]]], moved: false };
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.drag = null;

  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.ok(ctx.MV.drag);
  assert.equal(ctx.MV.drag.kind, "move");
});

test("6. mvDelete detaches deleted guard IDs from gate watches, records combined undo step, and handles errors", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p2", kind: "Enemy_Stalfos", origin: "hand", gate: "extra/gate_01", pos: [1, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p3", kind: "Enemy_DekuBaba", origin: "hand", pos: [2, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [{ placement: "p1", reads: ["Dead", "Logic_Alive"], counted: true }, { placement: "p2", reads: ["Dead", "Logic_Alive"], counted: true }],
        barrier: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -2], [2, 0, -2]]], held: false },
      },
      "extra/gate_06": {
        map: "KokiriForest",
        watches: [{ placement: "p3", reads: ["Dead", "Logic_Alive"], counted: true }],
        barrier: { name: "Gate 6", map: "KokiriForest_Child", walls: [[[2, 0, -2], [4, 0, -2]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.MV.map = "KokiriForest_Child";
  ctx.MV.picked = new Set(["p1", "p3"]);

  await ctx.mvDelete();
  assert.deepEqual(Array.from(ctx.EM.baseRows, r => r.id), ["p2"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_01"].watches, w => w.placement), ["p2"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_06"].watches, w => w.placement), []);
  assert.deepEqual(Array.from(ctx.EM.gates.find(g => g.id === "extra/gate_01").watches), ["p2"]);
  assert.deepEqual(Array.from(ctx.EM.gates.find(g => g.id === "extra/gate_06").watches), []);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.deepEqual(
    Array.from(ctx.UNDO.steps[0].recs, r => `${r.kind}:${r.id}`),
    ["placement:p1", "placement:p3", "gate:extra/gate_01", "gate:extra/gate_06"]
  );
  assert.equal(ctx.EM.said.text, "Deleted 2. Ctrl+Z brings them back.");

  await ctx.undoRun();
  assert.equal(ctx.UNDO.steps.length, 0);
  assert.deepEqual(Array.from(ctx.EM.baseRows, r => r.id).sort(), ["p1", "p2", "p3"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_01"].watches, w => w.placement), ["p1", "p2"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_06"].watches, w => w.placement), ["p3"]);
  assert.deepEqual(Array.from(ctx.EM.gates.find(g => g.id === "extra/gate_01").watches), ["p1", "p2"]);

  ctx.MV.picked = new Set(["p1", "p2"]);
  const secondId = ctx.mvRows()[1].id;
  const firstId = ctx.mvRows()[0].id;
  srv.state.failPlacementEdit = body => (body.op === "delete" && body.id === secondId ? { status: 409, error: `${secondId} conflict` } : null);
  await ctx.mvDelete();
  assert.equal(ctx.EM.said.bad, true);
  assert.equal(ctx.EM.said.text, `Not saved: ${secondId} conflict (1 of 2 were deleted and can be undone)`);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_01"].watches, w => w.placement), [secondId]);
  assert.deepEqual(Array.from(ctx.UNDO.steps[0].recs, r => `${r.kind}:${r.id}`), [`placement:${firstId}`, "gate:extra/gate_01"]);
  await ctx.undoRun();
  srv.state.failPlacementEdit = null;

  srv.state.failGateEdit = () => ({ status: 500, error: "gate write failed" });
  ctx.MV.picked = new Set(["p1"]);
  await ctx.mvDelete();
  assert.equal(ctx.EM.said.bad, true);
  assert.match(ctx.EM.said.text, /gate write failed.*\(1 of 1 were deleted and can be undone\)/);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.deepEqual(Array.from(ctx.UNDO.steps[0].recs, r => `${r.kind}:${r.id}`), ["placement:p1"]);
});

test("7. closing #em-btn clears active GED.add, GED.mg, and GED.nw via gedCancelTools", () => {
  const srv = makeServer({
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emShow();

  ctx.GED.add = { id: "extra/gate_01", p1: [1, 0, 1] };
  ctx.GED.mg = "extra/gate_01";
  ctx.GED.nw = { name: "New", map: "KokiriForest_Child", pts: [[0, 0, 0]] };
  ctx.GED.msg = "Working";
  ctx.EM.sel = new Set(["Enemy_Keese"]);

  ctx._dom.emBtn.dispatchEvent({ type: "click" });
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.GED.add, null);
  assert.equal(ctx.GED.mg, "");
  assert.equal(ctx.GED.nw, null);
  assert.equal(ctx.GED.msg, "");
  assert.equal(ctx.EM.sel.size, 0);
});

test("8. Ctrl+Z respects drag/aim/new-gate guards, cancels GED.add/GED.mg before undo, and undoSync clears always", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "special", always: true, pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: { name: "Old", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);

  ctx.undoPush("edit 1", [{ kind: "gate", map: "KokiriForest", id: "extra/gate_01", before: { barrier: { name: "Old" } }, after: { barrier: { name: "New" } }, rev: "gr1" }]);
  srv.state.gates["extra/gate_01"].barrier.name = "New";

  ctx.MV.drag = { kind: "move" };
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  assert.equal(ctx.UNDO.steps.length, 1);
  ctx.MV.drag = null;

  ctx._setEmAim({ kind: "Enemy_Keese" });
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  assert.equal(ctx.UNDO.steps.length, 1);
  ctx._setEmAim(null);

  ctx.GED.nw = { name: "Draft", map: "KokiriForest_Child", pts: [[0, 0, 0]] };
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.ok(ctx.GED.nw);
  ctx.GED.nw = null;

  ctx.GED.add = { id: "extra/gate_01", p1: [1, 0, 1] };
  ctx.GED.mg = "extra/gate_01";
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.GED.add, null);
  assert.equal(ctx.GED.mg, "");
  assert.equal(ctx.UNDO.steps.length, 0);

  ctx.undoSync(
    { kind: "placement", map: "KokiriForest", id: "p1", before: { origin: "generated" } },
    { record: { id: "p1", kind: "Enemy_Keese", origin: "generated", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 } }
  );
  assert.equal("always" in ctx.EM.baseRows[0], false);
  assert.equal(ctx.EM.baseRows[0].origin, "generated");
});

test("9. window.openMapGate switches to Map, closes SV/GS, opens Enemies, loads gates, and selects gateId", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: { name: "Gate One", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false },
      },
      "extra/gate_02": {
        map: "KokiriForest",
        watches: [],
        barrier: { name: "Gate Two", map: "KokiriForest_Child", walls: [[[6, 0, 0], [8, 0, 0]]], held: true },
      },
    },
  });
  let tab = "data";
  let tabOpts = null;
  let svOpen = true;
  let gsOpen = true;
  let loadedMap = "";
  const ctx = loadApp(srv.fetch, {
    S: {
      map: { name: "LostWoods" },
      maps: [
        { name: "KokiriForest_Child", age: "child", area: "Kokiri Forest" },
        { name: "LostWoods", age: "child", area: "Lost Woods" },
      ],
      look: { boxes: false },
    },
    DevTools: {
      switchTab(next, opts) { tab = next; tabOpts = opts; },
    },
    loadMap: async name => {
      loadedMap = name;
      ctx.S.map = { name };
    },
    svClose: () => { svOpen = false; },
    gsClose: () => { gsOpen = false; },
  });
  assert.equal(typeof ctx._dom.windowObj.openMapGate, "function");

  await ctx._dom.windowObj.openMapGate("KokiriForest", "extra/gate_02");
  assert.equal(tab, "map");
  assert.deepEqual(JSON.parse(JSON.stringify(tabOpts)), { push: true });
  assert.equal(loadedMap, "KokiriForest_Child");
  assert.equal(svOpen, false);
  assert.equal(gsOpen, false);
  assert.equal(ctx.EM.open, true);
  assert.equal(ctx.EM.gshow, true);
  assert.equal(ctx.EM.name, "KokiriForest_Child");
  assert.equal(ctx.EM.gsel, "extra/gate_02");
  assert.equal(ctx.GED.mode, "enemies");
  assert.equal(ctx.GED.host, ctx.$("em-panel"));

  const items = ctx.$("ged-list").querySelectorAll(".ged-item");
  assert.deepEqual(items.map(x => x.title), ["extra/gate_01", "extra/gate_02"]);
  assert.equal(items[0].className.split(/\s+/).includes("on"), false);
  assert.equal(items[1].className.split(/\s+/).includes("on"), true);
  assert.equal(ctx.$("ged-name").value, "Gate Two");
  assert.ok(ctx.$("ged-mg"));
});

test("10. drawEnemyDots and emPickGate in silver mode draw and pick gates without drawing enemy dots", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [8, 0, 8], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        barrier: {
          name: "Gate One",
          map: "KokiriForest_Child",
          walls: [[[0, 0, -4], [4, 0, -4]]],
          held: false,
          zone: { center: [2, 0, -2], half: [1, 1], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.open = false;
  ctx.EM.gshow = false;
  ctx.SV = { open: true };
  ctx.gedMount(ctx.$("sv-gates"), { mode: "silver" });

  const arcs = [];
  const texts = [];
  let lineMoves = 0;
  const gSpy = {
    globalAlpha: 1,
    strokeStyle: "",
    fillStyle: "",
    lineWidth: 1,
    font: "",
    textAlign: "",
    textBaseline: "",
    setLineDash() {},
    beginPath() {},
    closePath() {},
    moveTo() { lineMoves++; },
    lineTo() {},
    rect() {},
    arc(x, y, r) { arcs.push([Math.round(x), Math.round(y), r]); },
    stroke() {},
    fill() {},
    strokeText(t, x, y) { texts.push({ t, x, y }); },
    fillText() {},
  };

  ctx.drawEnemyDots(ctx._frame, gSpy);
  assert.ok(lineMoves > 0);
  assert.equal(texts.some(x => x.t === "gate_01"), true);

  const enemyPt = ctx._project([8, 0, 8]);
  assert.equal(arcs.some(([x, y]) => Math.hypot(x - enemyPt[0], y - enemyPt[1]) < 2), false);
  assert.equal(ctx.emPick(enemyPt[0], enemyPt[1]), null);

  const gatePt = ctx._project([2, 2, -4]);
  const picked = ctx.emPickGate(gatePt[0], gatePt[1]);
  assert.ok(picked);
  assert.equal(picked.id, "extra/gate_01");

  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: gatePt[0], clientY: gatePt[1] });
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: gatePt[0], clientY: gatePt[1] });
  assert.equal(ctx.EM.gsel, "extra/gate_01");
  assert.equal(ctx.EM.open, false);

  ctx.SV.open = false;
  texts.length = 0;
  lineMoves = 0;
  ctx.drawEnemyDots(ctx._frame, gSpy);
  assert.equal(lineMoves, 0);
  assert.equal(texts.length, 0);
  assert.equal(ctx.emPickGate(gatePt[0], gatePt[1]), null);
});

test("11. Ctrl+Z in silver mode undoes gate edits cleanly and refuses non-gate undo steps", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [{ placement: "p1", reads: ["Dead", "Logic_Alive"], counted: true }],
        barrier: { name: "Old Name", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: true },
      },
    },
  });
  const svState = { open: true, said: null };
  const ctx = loadApp(srv.fetch, {
    SV: svState,
    svSay(text, bad) { svState.said = text ? { text, bad: !!bad } : null; },
  });
  seedGateState(ctx, srv);
  ctx.EM.open = false;
  ctx.gedMount(ctx.$("sv-gates"), { mode: "silver" });
  ctx.EM.gsel = "extra/gate_01";
  ctx.gedRefresh();

  ctx.$("ged-name").value = "New Silver Name";
  ctx.$("ged-name-save").click();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.equal(srv.state.gates["extra/gate_01"].barrier.name, "New Silver Name");

  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.UNDO.steps.length, 0);
  assert.equal(srv.state.gates["extra/gate_01"].barrier.name, "Old Name");
  assert.equal(ctx.EM.gates[0].name, "Old Name");
  assert.equal(ctx.$("ged-name").value, "Old Name");
  assert.equal(ctx.$("ged-msg").textContent, "Undone: renamed gate to New Silver Name.");
  assert.equal(svState.said.text, "Undone: renamed gate to New Silver Name.");
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.$("em-panel").className, "");

  ctx.GED.add = { id: "extra/gate_01", p1: [0, 0, 0] };
  ctx.$("ged-name").value = "Second Name";
  ctx.$("ged-name-save").click();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.UNDO.steps.length, 1);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.GED.add, null);
  assert.equal(ctx.UNDO.steps.length, 0);
  assert.equal(srv.state.gates["extra/gate_01"].barrier.name, "Old Name");

  ctx.undoPush("moved Enemy_Keese", [
    { kind: "placement", map: "KokiriForest", id: "p1", before: { pos: [0, 0, 0] }, after: { pos: [5, 0, 5] }, rev: "pr1" },
  ]);
  const callsBefore = srv.state.calls.length;
  const placementsBefore = JSON.stringify(srv.state.placements);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(srv.state.calls.length, callsBefore);
  assert.equal(JSON.stringify(srv.state.placements), placementsBefore);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.equal(svState.said.bad, true);
  assert.match(svState.said.text, /Open Enemies to undo it/);
  assert.match(ctx.$("ged-msg").textContent, /Open Enemies to undo it/);
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.$("em-panel").className, "");

  ctx.UNDO.steps.pop();
  ctx.undoPush("deleted gate gate_01 and cleared 1 guard", [
    { kind: "placement", map: "KokiriForest", id: "p1", before: { gate: "extra/gate_01" }, after: {}, rev: "pr1" },
    { kind: "gate", map: "KokiriForest", id: "extra/gate_01", before: { barrier: { name: "Old Name" } }, after: null },
  ]);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(srv.state.calls.length, callsBefore);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.equal(svState.said.bad, true);

  ctx.UNDO.steps.pop();
  ctx.EM.name = "";
  ctx.EM.open = true;
  ctx.undoSync(
    { kind: "placement", map: "KokiriForest", id: "p1", before: { pos: [0, 0, 0] } },
    { record: { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [1, 0, 2], rot_y: 0, age: "child", room: 0 } }
  );
  assert.deepEqual(Array.from(ctx.EM.baseRows[0].pos), [1, 0, 2]);
});

test("12. gedLoadMap ignores stale in-flight /api/gates response from previous map", async () => {
  let resolveSlowGate = null;
  const ctx = loadApp(async url => {
    if (url === "/api/enemies/gates?map=MapA_Child") {
      return { ok: true, status: 200, json: async () => ({ rows: [] }) };
    }
    if (url === "/api/gates?map=MapA") {
      return new Promise(r => { resolveSlowGate = r; });
    }
    if (url === "/api/enemies/gates?map=MapB_Child") {
      return { ok: true, status: 200, json: async () => ({ rows: [{ id: "extra/gate_02", name: "Gate B", walls: [], held: true }] }) };
    }
    if (url === "/api/gates?map=MapB") {
      return {
        ok: true,
        status: 200,
        json: async () => ({ version: "vB", revs: { "extra/gate_02": "rB" }, gates: { "extra/gate_02": { map: "MapB", barrier: { name: "Gate B" } } } }),
      };
    }
    throw new Error("unexpected " + url);
  });
  const pA = ctx.gedLoadMap("MapA_Child");
  await new Promise(r => setTimeout(r, 0));
  const pB = ctx.gedLoadMap("MapB_Child");
  await pB;
  assert.equal(ctx.GED.ver, "vB");
  assert.ok(ctx.GED.recs["extra/gate_02"]);
  resolveSlowGate({
    ok: true,
    status: 200,
    json: async () => ({ version: "vA", revs: { "extra/gate_01": "rA" }, gates: { "extra/gate_01": { map: "MapA", barrier: { name: "Gate A" } } } }),
  });
  await pA;
  assert.equal(ctx.GED.ver, "vB");
  assert.equal(ctx.GED.recs["extra/gate_01"], undefined);
  assert.ok(ctx.GED.recs["extra/gate_02"]);
});
