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
