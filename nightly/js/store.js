import { defaults, sanitize } from "./rules.js";

const KEY = "ootrr.v1";
const RKEY = "ootrr.result";

export const state = {
  schema: null,
  info: null,
  vals: {},
  seed: "",
  plando: [],
  paths: { game: "", update: "", mod: "/zip/mods", dev: "", merge: "", name: "OOTRR-<seed>", host: "eden" },
  include_update: false,
  cosmetic: { music_on: true, music_reroll: false, music_style: "grouped", fanfares: true, sfx: "off", custom_music: "", n64_rom: "", music_picks: {}, music_locks: {}, music_blocked: {}, battle: true, now_playing: false, seed: "", title: true, icon: true, flair: false, parts: {}, locks: {}, reroll: false, style: "random" },
  game_check: null,
  mod_check: null,
  result: null,
  hide_spoiler: false,
  spoiler_log: true,
  race_seed: false,
  delete_others: false,
  install_folder: false,
};

const subs = new Set();

export function on_change(fn) {
  subs.add(fn);
  return () => subs.delete(fn);
}

function put(store, key, v) {
  try {
    store.setItem(key, JSON.stringify(v));
  } catch {
    return;
  }
}

function take(store, key) {
  try {
    return JSON.parse(store.getItem(key) || "null");
  } catch {
    return null;
  }
}

export function save() {
  put(localStorage, KEY, { vals: state.vals, seed: state.seed, plando: state.plando, paths: state.paths, cosmetic: state.cosmetic, hide_spoiler: state.hide_spoiler, spoiler_log: state.spoiler_log, race_seed: state.race_seed,delete_others: state.delete_others, install_folder: state.install_folder, include_update: state.include_update });
  put(sessionStorage, RKEY, state.result);
}

export function touch() {
  for (const f of subs) f();
  save();
}

// A stored place map of the music editor: place keys to values `ok` accepts, at most 100.
function music_map(o, ok, most = 100) {
  const out = {};
  if (!o || typeof o !== "object" || Array.isArray(o)) return out;
  for (const [k, v] of Object.entries(o).slice(0, most)) if (/^BGM_\w{1,60}$/.test(k) && ok(v)) out[k] = v;
  return out;
}

export function restore(schema) {
  state.schema = schema;
  const s = take(localStorage, KEY);
  state.vals = sanitize(schema, s && s.vals);
  if (s && typeof s.seed === "string") state.seed = s.seed.slice(0, 100);
  if (s && typeof s.hide_spoiler === "boolean") state.hide_spoiler = s.hide_spoiler;
  if (s && typeof s.spoiler_log === "boolean") state.spoiler_log = s.spoiler_log;
  if (s && typeof s.race_seed === "boolean") state.race_seed = s.race_seed;
  if (s && typeof s.delete_others === "boolean") state.delete_others = s.delete_others;
  if (s && typeof s.install_folder === "boolean") state.install_folder = s.install_folder;
  if (s && typeof s.include_update === "boolean") state.include_update = s.include_update;
  if (s && Array.isArray(s.plando)) {
    state.plando = s.plando
      .filter((p) => p && typeof p.location === "string" && typeof p.item === "string")
      .slice(0, 200)
      .map((p) => ({ location: p.location.slice(0, 120), item: p.item.slice(0, 120) }));
  }
  if (s && s.paths && typeof s.paths === "object") {
    for (const k of ["game", "update", "mod", "dev", "merge", "name", "host"]) {
      if (typeof s.paths[k] === "string") state.paths[k] = s.paths[k].slice(0, 1000);
    }
    state.paths.name = "OOTRR-<seed>";
    state.paths.mod = "";
    if (!["eden", "hookshot", "longshot", "nx2navi"].includes(state.paths.host)) state.paths.host = "eden";
    state.paths.mod = "/zip/mods";
  }
  if (s && s.cosmetic && typeof s.cosmetic === "object") {
    if (["off", "grouped", "anywhere"].includes(s.cosmetic.sfx)) state.cosmetic.sfx = s.cosmetic.sfx;
    if (typeof s.cosmetic.custom_music === "string") state.cosmetic.custom_music = s.cosmetic.custom_music.slice(0, 1024);
    if (typeof s.cosmetic.n64_rom === "string") state.cosmetic.n64_rom = s.cosmetic.n64_rom.slice(0, 1024);
    state.cosmetic.music_picks = music_map(s.cosmetic.music_picks, (v) => typeof v === "string" && /^BGM_\w{1,60}$/.test(v));
    state.cosmetic.music_locks = music_map(s.cosmetic.music_locks, (v) => v === true);
    state.cosmetic.music_blocked = music_map(s.cosmetic.music_blocked, (v) => v === true, 20000);
    restore_music(s.cosmetic);
    if (typeof s.cosmetic.fanfares === "boolean") state.cosmetic.fanfares = s.cosmetic.fanfares;
    if (typeof s.cosmetic.battle === "boolean") state.cosmetic.battle = s.cosmetic.battle;
    if (typeof s.cosmetic.now_playing === "boolean") state.cosmetic.now_playing = s.cosmetic.now_playing;
    if (typeof s.cosmetic.seed === "string") state.cosmetic.seed = s.cosmetic.seed.slice(0, 64);
    if (typeof s.cosmetic.title === "boolean") state.cosmetic.title = s.cosmetic.title;
    if (typeof s.cosmetic.icon === "boolean") state.cosmetic.icon = s.cosmetic.icon;
    if (typeof s.cosmetic.flair === "boolean") state.cosmetic.flair = s.cosmetic.flair;
    restore_colors(s.cosmetic);
  }
  const r = take(sessionStorage, RKEY);
  if (r && typeof r.seed_text === "string") state.result = r;
  if (!state.vals) state.vals = defaults(schema);
}

export function color_groups() {
  const groups = new Map();
  for (const p of (state.info && state.info.color_parts) || []) {
    if (!groups.has(p.group)) groups.set(p.group, []);
    groups.get(p.group).push(p);
  }
  return groups;
}

const PICK = /^(random|#[0-9a-f]{6})$/;

function old_picks(o) {
  const out = {};
  const own = o.parts && typeof o.parts === "object" ? o.parts : {};
  const gs = o.groups && typeof o.groups === "object" ? o.groups : {};
  for (const [g, ps] of color_groups()) {
    const mode = g === "Other" ? "custom" : gs[g] || "original";
    for (const p of ps) {
      if (mode === "random") out[p.id] = "random";
      else if (mode === "custom" && typeof own[p.id] === "string" && PICK.test(own[p.id])) out[p.id] = own[p.id];
    }
  }
  return out;
}

export function restore_colors(o) {
  const cos = state.cosmetic;
  const known = new Set(((state.info && state.info.color_parts) || []).map((p) => p.id));
  if (typeof o.reroll !== "boolean") {
    if (o.colors === "random" || o.colors === "shared") {
      cos.reroll = true;
      cos.style = o.colors;
    } else if (o.colors === "custom") cos.parts = old_picks(o);
    return;
  }
  cos.reroll = o.reroll;
  cos.style = o.style === "shared" ? "shared" : "random";
  if (o.parts && typeof o.parts === "object") {
    for (const [k, v] of Object.entries(o.parts).slice(0, 64)) if (known.has(k) && typeof v === "string" && PICK.test(v)) cos.parts[k] = v;
  }
  if (o.locks && typeof o.locks === "object") {
    for (const [k, v] of Object.entries(o.locks).slice(0, 64)) if (known.has(k) && v === true) cos.locks[k] = true;
  }
}

export function color_request(cos) {
  const parts = cos.parts || {};
  const out = {};
  if (cos.reroll) {
    for (const [k, v] of Object.entries(cos.locks || {})) if (v) out[k] = parts[k] || "original";
    return { colors: cos.style === "shared" ? "shared" : "random", color_parts: out };
  }
  for (const [k, v] of Object.entries(parts)) if (PICK.test(v)) out[k] = v;
  return { colors: Object.keys(out).length ? "custom" : "off", color_parts: out };
}

const STYLES = ["grouped", "anywhere"];

// The music settings of a stored state. States saved before the music editor took over kept a
// Music shuffle choice: a shuffle becomes re-rolling at each build, with the places picked then
// locked so they keep playing their picks; No Music becomes the music turned off.
function restore_music(o) {
  const cos = state.cosmetic;
  if (typeof o.music_on === "boolean") cos.music_on = o.music_on;
  if (typeof o.music_reroll === "boolean") cos.music_reroll = o.music_reroll;
  if (STYLES.includes(o.music_style)) cos.music_style = o.music_style;
  if (typeof o.music_reroll === "boolean" || typeof o.music_on === "boolean") return;
  if (o.music === "none") cos.music_on = false;
  if (STYLES.includes(o.music)) {
    cos.music_reroll = true;
    cos.music_style = o.music;
    for (const k of Object.keys(cos.music_picks)) cos.music_locks[k] = true;
  }
}

// Whether the build changes any music, so the song card and custom music can matter.
export function music_off(cos) {
  return cos.music_on === false;
}

// The music part of a build request, from the music editor: what it shows is what the seed
// plays. With re-rolling on, the locked places keep what they show (their own track when they
// have no pick) and every other place is dealt again at each build, like the part colors.
export function music_request(cos) {
  if (music_off(cos)) return { music: "none", music_picks: {}, music_blocked: [], custom_music: "", n64_rom: "", now_playing: false };
  const picks = cos.music_picks || {};
  let out = {};
  if (cos.music_reroll) {
    for (const [k, v] of Object.entries(cos.music_locks || {})) if (v) out[k] = picks[k] || k;
  } else out = { ...picks };
  const folder = (cos.custom_music || "").trim();
  return {
    music: cos.music_reroll ? (STYLES.includes(cos.music_style) ? cos.music_style : "grouped") : "off",
    music_picks: out,
    music_blocked: Object.keys(cos.music_blocked || {}),
    custom_music: folder,
    n64_rom: folder ? (cos.n64_rom || "").trim() : "",
    now_playing: cos.now_playing === true,
  };
}
