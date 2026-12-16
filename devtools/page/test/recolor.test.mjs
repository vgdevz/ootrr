import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const recolorPath = path.resolve(here, "..", "recolor.js");

function loadRecolor(extra) {
  const code = fs.readFileSync(recolorPath, "utf8");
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
    URLSearchParams,
    Error,
    setTimeout,
    clearTimeout,
    ...(extra || {})
  };
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "recolor.js" });
  return sandbox;
}

test("rcColorToVec4 converts hex, HDR boost, and optional alpha", () => {
  const ctx = loadRecolor();
  assert.deepEqual(Array.from(ctx.rcColorToVec4("#ff0000", 2, 0.75, true)), [2, 0, 0, 0.75]);
  assert.deepEqual(Array.from(ctx.rcColorToVec4("#336699", 1, 0.5, false)), [0.2, 0.4, 0.6]);
});

test("rcFilterParams deduplicates, filters curated vs all vs search, and sorts changed first", () => {
  const ctx = loadRecolor();
  const mats = [
    {
      name: "Mt_Body",
      params: [
        { name: "p_alpha", kind: "float", curated: false, changed: false },
        { name: "ns_param_color0", kind: "vec4", curated: true, changed: false },
        { name: "p_model_blend_color", kind: "vec4", curated: true, changed: true }
      ]
    },
    {
      name: "Mt_Eyes",
      params: [
        { name: "ns_param_color0", kind: "vec4", curated: true, changed: true }
      ]
    }
  ];
  const curated = ctx.rcFilterParams(mats, "*", false, "");
  assert.equal(curated.total, 3);
  assert.deepEqual(Array.from(curated.list, p => p.name), ["ns_param_color0", "p_model_blend_color"]);
  assert.equal(curated.list[0].changed, true);

  const bodyOnly = ctx.rcFilterParams(mats, "Mt_Body", false, "");
  assert.deepEqual(Array.from(bodyOnly.list, p => p.name), ["p_model_blend_color", "ns_param_color0"]);

  const all = ctx.rcFilterParams(mats, "*", true, "");
  assert.equal(all.list.length, 3);

  const search = ctx.rcFilterParams(mats, "*", false, "alpha");
  assert.deepEqual(Array.from(search.list, p => p.name), ["p_alpha"]);
});

test("rcRustSnippet formats scale, extra_color, and shader param entries with no comments", () => {
  const ctx = loadRecolor();
  const text = ctx.rcRustSnippet({
    file: "Enemy_Beamos",
    scale: [1.5, 1.5, 1.5],
    extra_color: [1, 0, 0, 0.5],
    materials: {
      Mt_Body: {
        p_death_petrified_ratio: 0.65,
        ns_param_color0: [0.88, 0.84, 0.76, 1]
      }
    }
  });
  assert.ok(!text.includes("//"), "Rust snippet must contain no comments");
  assert.ok(text.includes("const SCALE: [f32; 3] = [1.5000f32, 1.5000f32, 1.5000f32];"));
  assert.ok(text.includes("const EXTRA_COLOR: [f32; 4] = [1.0000f32, 0.0000f32, 0.0000f32, 0.5000f32];"));
  assert.ok(text.includes('("Mt_Body", "p_death_petrified_ratio", &[0.6500f32])'));
  assert.ok(text.includes('("Mt_Body", "ns_param_color0", &[0.8800f32, 0.8400f32, 0.7600f32, 1.0000f32])'));
  assert.equal(ctx.rcRustSnippet({}), "");
});

test("rcPresetCalls starts with reset then scale, extra_color, and per-material sets", () => {
  const ctx = loadRecolor();
  const calls = JSON.parse(JSON.stringify(ctx.rcPresetCalls("42.1", {
    scale: [1.5, 1.5, 1.5],
    extra_color: [0.1, 0.2, 0.3, 0.8],
    materials: { Mt_Body: { p_death_petrified_ratio: 0.6 } }
  })));
  assert.deepEqual(calls, [
    { op: "reset", key: "42.1" },
    { op: "set", key: "42.1", param: "scale", value: [1.5, 1.5, 1.5] },
    { op: "set", key: "42.1", param: "extra_color", value: [0.1, 0.2, 0.3, 0.8] },
    { op: "set", key: "42.1", material: "Mt_Body", param: "p_death_petrified_ratio", value: 0.6 }
  ]);
});

test("rcParseHash validates optional kind parameter", () => {
  const ctx = loadRecolor();
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.rcParseHash("tab=recolor&kind=Enemy_Beamos"))), { kind: "Enemy_Beamos" });
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.rcParseHash("tab=recolor&kind=--bad!"))), { kind: "" });
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.rcParseHash("tab=actor_mod&sub=color&kind=Enemy_Beamos"))), { kind: "Enemy_Beamos" });
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.rcParseHash("tab=actor_mod&sub=scale"))), { kind: "" });
});

test("rcApiJson serializes /api/recolor/game calls and retries 409 already running", async () => {
  let inFlight = 0;
  let maxInFlight = 0;
  let attempts = 0;
  const seen = [];
  const fetchMock = async (_url, opts) => {
    inFlight += 1;
    if (inFlight > maxInFlight) maxInFlight = inFlight;
    const req = JSON.parse(opts.body);
    seen.push(req.op);
    attempts += 1;
    try {
      if (attempts === 1) {
        return {
          ok: false,
          status: 409,
          json: async () => ({ error: "a recolor command is already running" })
        };
      }
      return { ok: true, status: 200, json: async () => ({ ok: true, op: req.op }) };
    } finally {
      inFlight -= 1;
    }
  };
  const ctx = loadRecolor({ fetch: fetchMock });
  const [a, b] = await Promise.all([
    ctx.rcApiJson("/api/recolor/game", { op: "set", key: "1.2", param: "scale", value: 1 }),
    ctx.rcApiJson("/api/recolor/game", { op: "diff", key: "1.2" })
  ]);
  assert.equal(maxInFlight, 1);
  assert.equal(a.op, "set");
  assert.equal(b.op, "diff");
  assert.deepEqual(seen, ["set", "set", "diff"]);
});

test("rcUpdateConnBadge toggles #rc-control-btn and Control button posts /api/live/control", async () => {
  const els = new Map();
  const mk = id => {
    const handlers = {};
    const node = {
      id,
      className: "",
      textContent: "",
      style: {},
      addEventListener(ev, fn) { (handlers[ev] = handlers[ev] || []).push(fn); },
      dispatch(ev) { for (const fn of handlers[ev] || []) fn({ target: node }); }
    };
    els.set(id, node);
    return node;
  };
  for (const id of ["rc-dot", "rc-conn", "rc-control-btn", "rc-actor-badge", "rc-status"]) mk(id);
  const posts = [];
  let controlled = false;
  const ctx = loadRecolor({
    document: { getElementById: id => els.get(id) || null },
    window: {},
    fetch: async (url, opts) => {
      if (url === "/api/live?probe=1") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            live: true,
            pid: 4242,
            map: "KokiriForest",
            warp: controlled ? { ok: true, why: "" } : { ok: false, why: "not user's own" }
          })
        };
      }
      if (url === "/api/live/control") {
        posts.push(JSON.parse(opts.body));
        controlled = true;
        return { ok: true, status: 200, json: async () => ({ ok: true, pid: 4242 }) };
      }
      throw new Error("unexpected " + url);
    }
  });

  await ctx.rcPollLive();
  assert.equal(els.get("rc-dot").className, "rc-dot warn");
  assert.equal(els.get("rc-control-btn").style.display, "");
  assert.equal(els.get("rc-control-btn").textContent, "Control pid 4242");

  await els.get("rc-control-btn").dispatch("click");
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(posts, [{ pid: 4242 }]);
  assert.equal(els.get("rc-dot").className, "rc-dot ok");
  assert.equal(els.get("rc-control-btn").style.display, "none");
});

test("rcRefreshGames populates #rc-pid-select and change posts /api/live/select", async () => {
  const els = new Map();
  const makeNode = (tag, id = "") => {
    const handlers = {};
    const children = [];
    const node = {
      tagName: tag.toUpperCase(),
      id,
      className: "",
      textContent: "",
      value: "",
      style: {},
      children,
      get firstChild() { return children[0] || null; },
      appendChild(c) { children.push(c); return c; },
      removeChild(c) {
        const i = children.indexOf(c);
        if (i >= 0) children.splice(i, 1);
        return c;
      },
      append(...kids) { for (const k of kids) children.push(k); },
      setAttribute(k, v) { node[k] = v; },
      addEventListener(ev, fn) { (handlers[ev] = handlers[ev] || []).push(fn); },
      dispatch(ev) { for (const fn of handlers[ev] || []) fn({ target: node }); }
    };
    if (id) els.set(id, node);
    return node;
  };
  for (const id of ["rc-dot", "rc-conn", "rc-control-btn", "rc-actor-badge", "rc-status", "rc-pid-select"]) {
    makeNode(id === "rc-pid-select" ? "select" : "span", id);
  }
  const selects = [];
  let targetPid = null;
  let attachedPid = 1001;
  const ctx = loadRecolor({
    document: {
      getElementById: id => els.get(id) || null,
      createElement: tag => makeNode(tag),
      createTextNode: text => ({ textContent: String(text) })
    },
    window: {},
    fetch: async (url, opts) => {
      if (url === "/api/live/games") {
        return {
          ok: true,
          status: 200,
          json: async () => ({
            target_pid: targetPid,
            attached_pid: attachedPid,
            games: [
              { pid: 1001, user: "hands-on", takeover: false, pipe: "\\\\.\\pipe\\a" },
              { pid: 2002, user: "", takeover: true, pipe: "\\\\.\\pipe\\b" }
            ]
          })
        };
      }
      if (url === "/api/live/select") {
        const body = JSON.parse(opts.body);
        selects.push(body);
        targetPid = body.pid;
        attachedPid = body.pid || 1001;
        return { ok: true, status: 200, json: async () => ({ ok: true, target_pid: targetPid }) };
      }
      if (url === "/api/live?probe=1") {
        return {
          ok: true,
          status: 200,
          json: async () => ({ live: true, pid: attachedPid, target_pid: targetPid, map: "HyruleField", warp: { ok: true, why: "" } })
        };
      }
      throw new Error("unexpected " + url);
    }
  });

  await ctx.rcPollLive();
  await ctx.rcRefreshGames();
  const sel = els.get("rc-pid-select");
  assert.deepEqual(sel.children.map(o => o.value), ["", "1001", "2002"]);
  assert.equal(sel.value, "");
  assert.ok(sel.children[1].textContent.includes("1001") && sel.children[1].textContent.includes("hands-on"));
  assert.ok(sel.children[2].textContent.includes("2002") && sel.children[2].textContent.includes("takeover"));

  sel.value = "2002";
  await sel.dispatch("change");
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(selects, [{ pid: 2002 }]);
  assert.equal(sel.value, "2002");

  sel.value = "";
  await sel.dispatch("change");
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(selects, [{ pid: 2002 }, { pid: null }]);
  assert.equal(sel.value, "");
});
