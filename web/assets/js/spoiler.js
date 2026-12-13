import { h, fill, save_text } from "./dom.js";
import { viewer, aligned, has_kinds } from "./viewer.js";
import { color_request, music_request } from "./store.js";
import { effective, enabled, match_preset, value_label } from "./rules.js";

const RULE = "=".repeat(60);

function rows_text(rows) {
  if (!has_kinds(rows)) return { head: [], line: ([a, b]) => `  ${a}: ${b}` };
  const al = aligned(rows);
  return { head: [`  ${al.head}`], line: (r) => `  ${al.line(r)}` };
}

export function full_text(res, ctx) {
  const schema = ctx.schema;
  const vals = effective(schema, res.settings || ctx.vals);
  const by_id = new Map(schema.settings.map((s) => [s.id, s]));
  const preset = match_preset(schema, vals);
  const sp = res.spoiler || {};
  const locs = sp.locations && sp.locations.length ? sp.locations : res.placements || [];
  const steps = sp.playthrough || [];
  const out = [
    "OOTRR spoiler log",
    RULE,
    `OOTRR version:   ${ctx.version || "unknown"}`,
    `Seed:            ${res.seed}`,
    `Settings string: ${res.settings_string || ""}`,
    `Checksum:        ${res.checksum || ""}`,
    `Preset:          ${preset ? schema.presets.find((p) => p.id === preset).name : "Custom"}`,
    `Made by:         ${res.generator || "unknown"}`,
    "",
    "Settings",
    RULE,
  ];
  for (const p of ctx.pages) {
    const rows = [];
    for (const sec of p.sections) {
      for (const id of sec.ids) {
        const s = by_id.get(id);
        if (!s || !enabled(s, vals)) continue;
        rows.push(`  ${s.label}: ${value_label(s, vals[id], vals)}`);
      }
    }
    if (rows.length) out.push(`[${p.heading} › ${p.label}]`, ...rows, "");
  }
  const cos = ctx.cosmetic || {};
  const col = color_request(cos);
  const mus = music_request(cos);
  const mode = { none: "no music", off: "as picked", grouped: "re-rolled at each build, within each kind of track", anywhere: "re-rolled at each build, across all tracks" }[mus.music] || mus.music;
  out.push("[Cosmetics]", `  Music: ${mode}`, `  Music picks: ${Object.keys(mus.music_picks).length}`, `  Fanfares: ${cos.fanfares === false ? "muted" : "on"}`, `  Sound effect shuffle: ${cos.sfx || "off"}`, `  Color mode: ${col.colors}`);
  for (const [k, v] of Object.entries(col.color_parts)) out.push(`  Color of ${k}: ${v}`);
  if (cos.seed) out.push(`  Cosmetic seed: ${cos.seed}`);
  out.push("");
  if (ctx.plando && ctx.plando.length) {
    out.push(`Plandomizer (${ctx.plando.length})`, RULE, ...ctx.plando.map((p) => `  ${p.location}: ${p.item}`), "");
  }
  if (sp.loot_pool) out.push(sp.loot_pool.trimEnd(), "");
  else out.push("Loot pool changes", RULE, "  Unavailable for this seed.", "", "Total Heart Pool", RULE, "  Unavailable for this seed.", "");
  const doors = res.entrances || [];
  if (doors.length) {
    out.push(`Entrances (${doors.length})`, RULE, ...doors.map(([a, b]) => `  ${a} -> ${b}`), "");
  }
  const bosses = res.bosses || [];
  if (bosses.length) {
    out.push("Boss Doors", RULE, ...bosses.map(([a, b]) => `  ${a} -> ${b}`), "");
  }
  const grottos = res.grottos || [];
  if (grottos.length) {
    out.push(`Grottos (${grottos.length})`, RULE, ...grottos.map(([a, b]) => `  ${a} -> ${b}`), "");
  }
  if (steps.length) {
    const t = rows_text(steps.flat());
    out.push(`Playthrough (${steps.length} steps)`, RULE, ...t.head);
    steps.forEach((step, i) => {
      out.push(`Step ${i + 1}`);
      for (const r of step) out.push(t.line(r));
    });
    out.push("");
  }
  const lt = rows_text(locs);
  out.push(`Locations (${locs.length})`, RULE, ...lt.head);
  for (const r of locs) out.push(lt.line(r));
  return out.join("\n") + "\n";
}

export function text(res) {
  const sp = res.spoiler || {};
  const locs = sp.locations && sp.locations.length ? sp.locations : res.placements || [];
  const lines = ["OOTRR spoiler", `Seed: ${res.seed}`, `Checksum: ${res.checksum}`, ""];
  if (sp.loot_pool) lines.push(sp.loot_pool.trimEnd(), "");
  else lines.push("Loot pool changes", "  Unavailable for this seed.", "", "Total Heart Pool", "  Unavailable for this seed.", "");
  lines.push("Placements");
  const lt = rows_text(locs);
  lines.push(...lt.head);
  for (const r of locs) lines.push(lt.line(r));
  const doors = res.entrances || [];
  if (doors.length) {
    lines.push("", "Entrances");
    for (const [a, b] of doors) lines.push(`  ${a} -> ${b}`);
  }
  const bosses = res.bosses || [];
  if (bosses.length) {
    lines.push("", "Boss Doors");
    for (const [a, b] of bosses) lines.push(`  ${a} -> ${b}`);
  }
  const grottos = res.grottos || [];
  if (grottos.length) {
    lines.push("", "Grottos");
    for (const [a, b] of grottos) lines.push(`  ${a} -> ${b}`);
  }
  const steps = sp.playthrough || [];
  const pt = rows_text(steps.flat());
  steps.forEach((step, i) => {
    lines.push("", `Step ${i + 1}`, ...pt.head);
    for (const r of step) lines.push(pt.line(r));
  });
  return lines.join("\n") + "\n";
}

function name(res) {
  const safe = String(res.seed || "seed").replace(/[^A-Za-z0-9._-]/g, "-").slice(0, 60);
  return `${safe}-spoiler.txt`;
}

export function panel(res, hidden) {
  if (!hidden) return viewer(res);
  const body = h("div", { class: "stack" });
  function closed() {
    fill(
      body,
      h("p", { class: "muted" }, "The spoiler is hidden. It is still saved with this seed, so you can open it later or keep a copy."),
      h(
        "div",
        { class: "row" },
        h("button", { type: "button", class: "btn", onclick: open }, "Show the spoiler"),
        h("button", { type: "button", class: "btn", onclick: () => save_text(name(res), text(res), "text/plain") }, "Download a copy of the spoiler"),
      ),
    );
  }
  function open() {
    fill(body, h("div", { class: "row" }, h("button", { type: "button", class: "btn", onclick: closed }, "Hide the spoiler again")), viewer(res));
  }
  closed();
  return body;
}
