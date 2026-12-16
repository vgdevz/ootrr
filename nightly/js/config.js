import { h, fill, debounce } from "./dom.js";
import { get, q } from "./api.js";
import { state, touch } from "./store.js";
import { effective } from "./rules.js";
import { colour_editor } from "./cosmetics.js";
import { music_editor, music_changed } from "./music.js";
import { pick_folder, pick_package } from "./picker.js";
import { drop_zone } from "./drop.js";
import { pick_file } from "./picker.js";
import { tip_button } from "./tooltip.js";
import { marked } from "./controls.js";

const NAME_RE = /^[A-Za-z0-9 _\-!.]{1,64}$/;

export function name_ok(s) {
  const t = s.replaceAll("<seed>", "seed");
  return NAME_RE.test(t) && !t.includes("..") && t.trim() === t;
}

export function gen_missing() {
  const miss = [];
  if (!state.paths.game.trim()) miss.push("the extracted game folder");
  if (install_on() && !(state.paths.dev || "").trim()) miss.push("the install folder");
  else if (update_needed() && !state.paths.update.trim()) miss.push("the v1.1.1 update folder");
  return miss.join(" and ");
}

export function install_on() {
  return !!state.install_folder || !!(state.info && state.info.dev);
}

export function update_needed() {
  const r = state.game_check;
  return !!(r && r.needs_update && !r.update_auto);
}

export function update_used() {
  const r = state.game_check;
  return !!(r && r.ok && r.update);
}

export function mod_target() {
  const base = state.paths.mod.trim();
  if (!base || !state.info) return "";
  const sep = state.info.sep;
  const flat = ["hookshot", "nx2navi"].includes(state.paths.host);
  const mid = flat ? "" : `${state.info.title_id}${sep}`;
  return `${state.paths.name}, in the zip`;
}

const HOSTS = [
  { id: "eden", label: "Lichii / Eden" },
  { id: "hookshot", label: "Hookshot" },
  { id: "longshot", label: "Longshot" },
  { id: "nx2navi", label: "NX2navi" },
];
const SHUFFLE = (what) => [
  { id: "off", label: `Off, keep the original ${what}` },
  { id: "grouped", label: `Shuffle within each kind of ${what === "music" ? "track" : "sound"}` },
  { id: "anywhere", label: `Shuffle across all ${what === "music" ? "tracks" : "sounds"}` },
];

const CONFIG = { id: "config", label: "Configuration", heading: "Configuration" };
const COSMETICS = { id: "cosmetics", label: "Cosmetics", heading: "Configuration" };
const MUSIC = { id: "music", label: "Music", heading: "Configuration" };
const MODS = { id: "mods", label: "Mods", heading: "Mods" };

export const FIELDS = [
  { id: "game", page: CONFIG, section: "Folders", label: "Extracted game folder (v1.1.1)",
    tip: "Your extracted game, version 1.1.1, or the game as a .nup or .nx. The game is only read, never changed." },
  { id: "install", page: CONFIG, section: "Folders", label: "Install directly to a folder",
    tip: "Build the seed straight into your mods folder instead of downloading a zip." },
  { id: "dev", page: CONFIG, section: "Folders", label: "Install folder",
    tip: "The folder your mods go in. For Longshot, the profile's mods folder: the seed is added to that profile and switched on. For Lichii or Eden, right click the game and choose Open Mod Data Location." },
  { id: "delete_others", page: CONFIG, section: "Folders", label: "Delete other OOTRR seeds",
    tip: "Delete the other OOTRR seeds in the install folder after each build. Other mods are left alone. When off, they stay, and Longshot switches them off so only the new seed is on." },
  { id: "merge", page: MODS, section: "Mods", label: "Mods folder to merge with",
    tip: "Optional. The folder your other mods are in. The seed is merged with the mods that are on, so model, voice and text mods keep working. Keep them on, and build again if you change them. Experimental." },
  { id: "seed", page: CONFIG, section: "Seed", label: "Seed",
    tip: "Type a seed to make the same game again, or leave it empty for a random one." },
  { id: "spoiler_log", page: CONFIG, section: "Seed", label: "Include Spoiler Log",
    tip: "Write Spoiler.txt and Seed.ootrr next to the mod. The spoiler lists where every item is." },
  { id: "race_seed", page: CONFIG, section: "Seed", label: "Generate a race seed",
    tip: "A seed nobody can see the items of. Share its Seed.ootrr: everyone builds the same seed and sees the same five icons on the title screen. Everyone needs the same app version." },
  { id: "music", page: MUSIC, section: "Music and sound", label: "Music",
    tip: "Turn it off for no music at all: background music, fanfares and jingles, including the Lost Woods music that guides you. Which track plays where is set in Music by place." },
  { id: "custom_music", page: MUSIC, section: "Music and sound", label: "Custom music folder",
    tip: "Optional. A folder of .wav and .ogg (Vorbis or Opus) songs, and of Ship of Harkinian .otr or .o2r music packs (sequence packs need the N64 ROM; streamed-audio packs, with their left and right channels joined, do not), that join the music shuffle. An .ogg song loops at its LOOPSTART/LOOPEND tags when it has them. A song or pack tune whose name ends in _fanfare plays at fanfare places. Each song is encoded once, when a seed first uses it, and kept in the app's data folder; a seed carries only the songs it plays, as links to those files when it is on the same drive, so they take no extra disk space. Pick songs for places in Music by place, or let it re-roll the places at each build: then every song gets a place while places last. Untested in game." },
  { id: "n64_rom", page: MUSIC, section: "Music and sound", label: "N64 ROM for music packs",
    tip: "Only for .otr and .o2r music packs: they hold the notes of each tune, and the instruments come from your own Ocarina of Time N64 ROM (NTSC 1.0, .z64, .n64 or .v64). Leave it empty if the ROM is in the custom music folder." },
  { id: "battle_music", page: MUSIC, section: "Music and sound", label: "Battle music",
    tip: "Turn it off and ordinary enemies no longer start the battle music, so the area music plays on through fights. Mini-bosses and bosses keep their music. Untested in game." },
  { id: "fanfares", page: MUSIC, section: "Music and sound", label: "Fanfares",
    tip: "Turn it off to mute the fanfares: item gets, puzzle solved, boss cleared, game over and the like. The area music still pauses for them as usual. Untested in game." },
  { id: "now_playing", page: MUSIC, section: "Music and sound", label: "Song title card",
    tip: "When the music of an area starts, a small card in the corner names the song, a little after the card that names the place. It needs a music shuffle, music picks or custom music; battle, boss and fanfare music show no card. Untested in game." },
  { id: "sfx", page: MUSIC, section: "Music and sound", label: "Sound effect shuffle", choices: SHUFFLE("sounds"), tip: "Shuffle the sound effects." },
  { id: "title_logo", page: COSMETICS, section: "Title screen", label: "Randomizer line under the logo",
    tip: "Show a Randomizer line under the title logo. Turn it off if another mod changes the title screen." },
  { id: "hud_icon", page: COSMETICS, section: "Buttons", label: "OOTRR icon on the item button",
    tip: "Show an OOTRR icon in place of the amiibo icon on the item button. Turn it off if another mod changes the menus. Untested in game." },
  { id: "flair", page: COSMETICS, section: "Flair", label: "Show Flair Scores",
    tip: "Show Randomness and Difficulty scores on the HUD, Pause, Game Over and ending screens. Turn Subtitles off in the game options to hide them during play. Untested in game." },
  { id: "colors", page: COSMETICS, section: "Colors", label: "Part colors",
    tip: "Recolor the tunics, swords, shields, Navi, hair and more. Pick a color or roll one, and lock the parts you want to keep." },
  { id: "cosseed", page: COSMETICS, section: "Colors", label: "Cosmetic seed", tip: "Leave it empty for new random music, sounds and colors each build. Type a cosmetic seed from the build notes to repeat them." },
  { id: "music_places", page: MUSIC, section: "Music by place", label: "Tracks",
    tip: "The track each place plays: its own, another game track of its kind, or one of your songs. The seed plays exactly what is shown here. Turn on re-rolling to deal new tracks to the unlocked places at each build, the way part colors re-roll." },
].map((f) => ({ ...f, page_label: f.page.label, heading: f.page.heading, page: f.page.id }));

function set_status(el, kind, title) {
  el.className = `stat ${kind}`;
  el.textContent = kind === "ok" ? "✓" : kind === "bad" ? "✗" : "";
  el.title = title;
  el.setAttribute("aria-label", title);
  el.hidden = kind === "none";
}

// Fields that are one checkbox: drawn as the box with its label beside it.
const CHECKS = new Set(["install", "delete_others", "spoiler_log", "race_seed", "music", "fanfares", "battle_music", "now_playing", "title_logo", "hud_icon", "flair"]);

function row(f, terms, control, extra, badge) {
  const tip = tip_button(f.label, () => f.tip);
  const check = CHECKS.has(f.id);
  const head = check
    ? h("div", { class: "wl" }, h("label", { class: "chk", for: `f_${f.id}` }, control, h("span", null, marked(f.label, terms))), tip)
    : h("div", { class: "wl" }, h("label", { for: `f_${f.id}` }, marked(f.label, terms)), tip, badge || null);
  return h("div", { class: "w", "data-id": f.id }, head, check ? null : control, extra);
}

function select(id, choices, value, onchange) {
  const sel = h("select", { id: `f_${id}` }, choices.map((c) => h("option", { value: c.id }, c.label)));
  sel.value = value;
  sel.addEventListener("change", () => onchange(sel.value));
  return sel;
}

const PACKAGE = /\.(nup|nx|z64|n64|v64)$/i;

// Where a picker starts: the folder itself, or the folder holding a picked package file.
function start_of(v) {
  const t = v.trim();
  if (!PACKAGE.test(t)) return t;
  const i = Math.max(t.lastIndexOf("/"), t.lastIndexOf("\\"));
  return i > 0 ? t.slice(0, i) : "";
}

function pick_button(label, aria, pick, start, title, done) {
  const b = h("button", { type: "button", class: "btn", "aria-label": aria, onclick: async () => {
    b.disabled = true;
    let v = null;
    try {
      v = await pick(start_of(start()), title);
    } finally {
      b.disabled = false;
    }
    if (v) done(v);
  } }, label);
  return b;
}

// The v1.1.1 update folder and the "add it to the mod" box. They belong to the game folder
// field and are only shown when they matter: the folder only for a v1.0.0 game, the box
// only while a separate update is in use.
function update_box(recheck) {
  const p = state.paths;
  const out = h("div", { class: "why err", "aria-live": "polite" });
  const stat = h("span", { class: "stat", role: "img", hidden: true });
  const inp = h("input", { type: "text", id: "f_update", value: p.update, spellcheck: "false", autocomplete: "off", placeholder: "Folder, .nup or .nx with the v1.1.1 update" });
  const later = debounce(recheck, 350);
  inp.addEventListener("input", () => {
    p.update = inp.value;
    touch();
    later();
  });
  const set = (v) => {
    inp.value = v;
    p.update = v;
    touch();
    recheck();
  };
  const from = () => inp.value.trim() || p.game.trim();
  const browse = pick_button("Browse", "Browse for the v1.1.1 update folder", pick_folder, from, "Pick the v1.1.1 update folder", set);
  const pack = pick_button("Package…", "Pick the v1.1.1 update as a .nup or .nx file", pick_package, from, "Pick the v1.1.1 update .nup or .nx", set);
  // One click to use an update found next to the game folder; shown only while the field is empty.
  const use = h("button", { type: "button", class: "btn small", onclick: () => use.dataset.path && set(use.dataset.path) });
  const hint = h("div", { class: "pathrow", hidden: true }, use);
  const tip = tip_button("v1.1.1 update folder", () => "Needed only because the game above is version 1.0.0. Pick the folder with the 1.1.1 update's files, the one holding its romfs folder (only the files the update changes are needed), or the update packed as a .nup or .nx (Package…). A folder is laid over the 1.0.0 files using links in the app's data folder, so no game files are copied; from a package, only the files the build reads are unpacked for each build and deleted afterwards. It is only read, never changed.");
  const folder = h("div", { class: "w sub", hidden: true },
    h("div", { class: "wl" }, h("label", { for: "f_update" }, "v1.1.1 update folder or package (required)"), tip, stat),
    h("div", { class: "pathrow" }, inp, browse, pack), hint, out);
  const box = h("input", { type: "checkbox", id: "f_include_update", checked: state.include_update });
  box.addEventListener("change", () => {
    state.include_update = box.checked;
    touch();
  });
  const btip = tip_button("Include the v1.1.1 update in the mod", () => "Adds the 1.1.1 update's own romfs and exefs files to the mod folder, under the randomizer's files, so the mod also works where only version 1.0.0 is installed. Leave it off if your emulator already has the 1.1.1 update installed. The files are copied, never linked; on APFS, Btrfs and ReFS drives the copies take no extra space. A mod built this way holds game files: never share it.");
  const include = h("div", { class: "w sub", hidden: true },
    h("div", { class: "wl" }, h("label", { class: "chk", for: "f_include_update" }, box, h("span", null, "Include the v1.1.1 update in the mod")), btip));
  const show = (r) => {
    const need = !!(r && r.needs_update);
    folder.hidden = !need || !!(r && r.update_auto);
    include.hidden = !(r && r.ok && r.update);
    out.textContent = "";
    const sug = !folder.hidden && !p.update.trim() && r && r.update_hint;
    hint.hidden = !sug;
    if (sug) {
      const parts = r.update_hint.split(/[\\/]/).filter(Boolean);
      use.textContent = `Use ${parts.slice(-2).join("/")}`;
      use.title = r.update_hint;
      use.setAttribute("aria-label", `Use the v1.1.1 update found at ${r.update_hint}`);
      use.dataset.path = r.update_hint;
    }
    if (!need || folder.hidden || !p.update.trim()) return set_status(stat, "none", "");
    if (r.update_problems && r.update_problems.length) {
      set_status(stat, "bad", "This is not a usable v1.1.1 update folder");
      out.textContent = r.update_problems.join(" ");
    } else if (r.update) set_status(stat, "ok", `v1.1.1 update found at ${r.update}`);
    else set_status(stat, "none", "");
  };
  return { el: h("div", null, folder, include), show };
}

function found_text(r) {
  const what = r.pack ? `${r.pack} package` : "Game folder";
  if (!r.update) return `${what} found at ${r.romfs}`;
  if (r.update === r.romfs) return `${what} found at ${r.romfs}, with its v1.1.1 update inside`;
  return `v1.0.0 game at ${r.romfs}, with the v1.1.1 update at ${r.update}`;
}

let recheck_songs = null;

export function field_el(f, terms = []) {
  const p = state.paths;
  const cos = state.cosmetic;
  if (f.id === "host") {
    return row(f, terms, select("host", HOSTS, p.host || "eden", (v) => {
      p.host = v;
      touch();
    }));
  }
  if (f.id === "mod") return row(f, terms, h("p", { class: "muted" }, "In the browser the mod is built in memory on your computer and offered as a zip download when it is ready. Unzip it into the game's mod folder. In Lichii or Eden, right click the game and choose Open Mod Data Location."));
  if (f.id === "game" || f.id === "mod" || f.id === "dev") {
    const out = h("div", { class: "why err", "aria-live": "polite" });
    const upd = f.id === "game" ? update_box(() => check()) : null;
    const stat = h("span", { class: "stat", role: "img", hidden: true });
    const inp = h("input", { type: "text", id: `f_${f.id}`, value: p[f.id], spellcheck: "false", autocomplete: "off",
      placeholder: f.id === "game" ? "Folder with the extracted game files, or a .nup or .nx" : f.id === "dev" ? "Folder every build goes to, made if it is missing" : "Folder the game loads mods from" });
    const check = async () => {
      const v = p[f.id].trim();
      out.textContent = "";
      if (!v) {
        if (upd) {
          state.game_check = null;
          upd.show(null);
        }
        return set_status(stat, "none", "");
      }
      set_status(stat, "wait", "Checking the folder");
      try {
        if (f.id === "game") {
          const u = p.update.trim();
          const r = await get(`/api/validate?path=${q(v)}${u ? `&update=${q(u)}` : ""}`);
          if (v !== p.game.trim() || u !== p.update.trim()) return;
          state.game_check = r;
          if (r.ok) set_status(stat, "ok", found_text(r));
          else {
            set_status(stat, "bad", "This is not a usable game folder");
            out.textContent = r.problems.join(" ");
          }
          upd.show(r);
          touch();
        } else {
          await get(`/api/fs?path=${q(v)}`);
          if (v !== p[f.id].trim()) return;
          state.mod_check = { ok: true };
          set_status(stat, "ok", "Folder found");
        }
      } catch (e) {
        if (f.id === "mod") state.mod_check = { ok: false };
        if (upd) upd.show(null);
        set_status(stat, "bad", e.message);
        out.textContent = e.message;
      }
    };
    const later = debounce(check, 350);
    inp.addEventListener("input", () => {
      p[f.id] = inp.value;
      touch();
      later();
    });
    const set = (v) => {
      inp.value = v;
      p[f.id] = v;
      touch();
      check();
    };
    const from = () => inp.value.trim();
    const browse = pick_button(f.id === "game" ? "Browse for Extracted" : "Browse", f.id === "game" ? "Browse for the game folder" : "Browse for the mod folder", pick_folder, from, f.id === "game" ? "Pick the game folder" : "Pick the mod folder", set);
    const pack = f.id === "game" ? pick_button("Browse for .nup", "Pick the game as a .nup or .nx file", pick_package, from, "Pick the game .nup or .nx", set) : null;
    check();
    const el = row(f, terms, h("div", { class: "pathrow" }, inp, browse, pack), [out, f.id === "game" ? drop_zone(set) : null, upd && upd.el], stat);
    if (f.id === "dev") {
      el.classList.add("sub");
      el.hidden = !install_on();
    }
    return el;
  }
  if (f.id === "install") {
    const dev = !!(state.info && state.info.dev);
    const box = h("input", { type: "checkbox", id: "f_install", checked: install_on(), disabled: dev, title: dev ? "Always on in developer mode" : null });
    box.addEventListener("change", () => {
      state.install_folder = box.checked;
      for (const el of document.querySelectorAll('.w[data-id="dev"], .w[data-id="delete_others"]')) el.hidden = !box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "merge") {
    const out = h("div", { class: "why err", "aria-live": "polite" });
    const stat = h("span", { class: "stat", role: "img", hidden: true });
    const inp = h("input", { type: "text", id: "f_merge", value: p.merge || "", spellcheck: "false", autocomplete: "off", placeholder: "Leave empty to merge with the mods in the mod folder" });
    const check = async () => {
      const v = (p.merge || "").trim();
      out.textContent = "";
      if (!v) return set_status(stat, "none", "");
      set_status(stat, "wait", "Checking the folder");
      try {
        await get(`/api/fs?path=${q(v)}`);
        if (v !== (p.merge || "").trim()) return;
        set_status(stat, "ok", "Folder found");
      } catch (e) {
        set_status(stat, "bad", e.message);
        out.textContent = e.message;
      }
    };
    const later = debounce(check, 350);
    inp.addEventListener("input", () => {
      p.merge = inp.value;
      touch();
      later();
    });
    const set = (v) => {
      inp.value = v;
      p.merge = v;
      touch();
      check();
    };
    const browse = pick_button("Browse", "Browse for the folder your other mods are in", pick_folder, () => inp.value.trim(), "Pick the mods to merge with", set);
    check();
    return row(f, terms, h("div", { class: "pathrow" }, inp, browse), [out], stat);
  }
  if (f.id === "custom_music") return row(f, terms, h("p", { class: "muted" }, "Custom music needs the OOTRR app: the browser cannot read a folder of songs."));
  if (f.id === "custom_music") {
    const out = h("div", { class: "why", "aria-live": "polite" });
    const stat = h("span", { class: "stat", role: "img", hidden: true });
    const inp = h("input", { type: "text", id: "f_custom_music", value: cos.custom_music || "", spellcheck: "false", autocomplete: "off", placeholder: "Leave empty for the game's music only" });
    const check = async () => {
      const v = (cos.custom_music || "").trim();
      out.textContent = "";
      out.classList.remove("err");
      if (!v) {
        music_changed();
        return set_status(stat, "none", "");
      }
      set_status(stat, "wait", "Checking the folder");
      try {
        const r = await get(`/api/fs?path=${q(v)}`);
        if (v !== (cos.custom_music || "").trim()) return;
        const files = (r.entries || []).filter((e) => e.kind === "file");
        const songs = files.filter((e) => /\.(wav|ogg)$/i.test(e.name)).length;
        const packs = files.filter((e) => /\.(otr|o2r)$/i.test(e.name)).length;
        const rom = files.some((e) => /\.(z64|n64|v64)$/i.test(e.name));
        if (!songs && !packs) {
          set_status(stat, "bad", "No songs");
          out.classList.add("err");
          out.textContent = "This folder has no songs. Put .wav or .ogg songs, or .otr/.o2r music packs, in it.";
          return;
        }
        set_status(stat, "ok", "Folder found");
        const parts = [];
        if (songs) parts.push(`${songs} song${songs === 1 ? "" : "s"}`);
        if (packs) parts.push(`${packs} music pack${packs === 1 ? "" : "s"}${rom ? " and an N64 ROM" : ""}`);
        const need = packs && !rom && !(cos.n64_rom || "").trim() ? " Sequence music packs need your N64 ROM (streamed-audio packs do not): set it below, or put it in this folder." : "";
        out.textContent = `${parts.join(" and ")} found.${need}${cos.music_reroll ? "" : " Pick them in Music by place, or turn on re-rolling there, to use them."}`;
        music_changed();
      } catch (e) {
        set_status(stat, "bad", e.message);
        out.classList.add("err");
        out.textContent = e.message;
      }
    };
    const later = debounce(check, 350);
    inp.addEventListener("input", () => {
      cos.custom_music = inp.value;
      touch();
      later();
    });
    const set = (v) => {
      inp.value = v;
      cos.custom_music = v;
      touch();
      check();
    };
    recheck_songs = check;
    const browse = pick_button("Browse", "Browse for the folder your songs are in", pick_folder, () => inp.value.trim(), "Pick the folder of songs", set);
    check();
    return row(f, terms, h("div", { class: "pathrow" }, inp, browse), [out], stat);
  }
  if (f.id === "n64_rom") return null;
  if (f.id === "n64_rom") {
    const inp = h("input", { type: "text", id: "f_n64_rom", value: cos.n64_rom || "", spellcheck: "false", autocomplete: "off", placeholder: "Only for .otr/.o2r packs; empty uses a ROM in the song folder" });
    const set = (v) => {
      inp.value = v;
      cos.n64_rom = v;
      touch();
      if (recheck_songs) recheck_songs();
    };
    const later = debounce(() => {
      if (recheck_songs) recheck_songs();
    }, 350);
    inp.addEventListener("input", () => {
      cos.n64_rom = inp.value;
      touch();
      later();
    });
    const browse = pick_button("Browse", "Browse for your Ocarina of Time N64 ROM", (start, title) => pick_file(start, title, "rom"), () => inp.value.trim(), "Pick your Ocarina of Time N64 ROM", set);
    const el = row(f, terms, h("div", { class: "pathrow" }, inp, browse));
    el.classList.add("sub");
    return el;
  }
  if (f.id === "name") {
    const out = h("div", { class: "hint", "aria-live": "polite" });
    const inp = h("input", { type: "text", id: "f_name", value: p.name, spellcheck: "false", autocomplete: "off", maxlength: "64" });
    const show = () => {
      if (!name_ok(p.name)) return fill(out, h("span", { class: "mark bad" }, "Use 1 to 64 letters, digits, spaces and _ - ! . characters, with no spaces at the ends."));
      const t = mod_target();
      fill(out, t ? `The mod will go to ${t}` : "");
    };
    inp.addEventListener("input", () => {
      p.name = inp.value;
      touch();
      show();
    });
    show();
    return row(f, terms, inp, out);
  }
  if (f.id === "seed") {
    const inp = h("input", { type: "text", id: "f_seed", value: state.seed, maxlength: "100", spellcheck: "false", autocomplete: "off", placeholder: "Leave empty for a random seed" });
    inp.addEventListener("input", () => {
      state.seed = inp.value;
      touch();
    });
    return row(f, terms, inp);
  }
  if (f.id === "delete_others") {
    const box = h("input", { type: "checkbox", id: "f_delete_others", checked: !!state.delete_others });
    box.addEventListener("change", () => {
      state.delete_others = box.checked;
      touch();
    });
    const el = row(f, terms, box);
    el.classList.add("sub");
    el.hidden = !install_on();
    return el;
  }
  if (f.id === "spoiler_log") {
    const box = h("input", { type: "checkbox", id: "f_spoiler_log", checked: state.spoiler_log });
    box.addEventListener("change", () => {
      state.spoiler_log = box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "race_seed") {
    const box = h("input", { type: "checkbox", id: "f_race_seed", checked: !!state.race_seed });
    box.addEventListener("change", () => {
      state.race_seed = box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "title_logo") {
    const box = h("input", { type: "checkbox", id: "f_title_logo", checked: cos.title !== false });
    box.addEventListener("change", () => {
      cos.title = box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "music" || f.id === "fanfares") {
    const key = f.id === "music" ? "music_on" : "fanfares";
    const box = h("input", { type: "checkbox", id: `f_${f.id}`, checked: cos[key] !== false });
    box.addEventListener("change", () => {
      cos[key] = box.checked;
      touch();
      if (f.id === "music") music_changed();
    });
    return row(f, terms, box);
  }
  if (f.id === "battle_music") {
    const need = !!(state.schema && effective(state.schema, state.vals).no_bottles_in_combat);
    const box = h("input", { type: "checkbox", id: "f_battle_music", checked: need || cos.battle !== false, disabled: need, title: need ? "Kept on while No bottles in combat is on" : null });
    box.addEventListener("change", () => {
      if (need) return;
      cos.battle = box.checked;
      touch();
    });
    return row(f, terms, box, need ? [h("div", { class: "why" }, "Kept on while No bottles in combat is on.")] : []);
  }
  if (f.id === "now_playing") {
    const box = h("input", { type: "checkbox", id: "f_now_playing", checked: cos.now_playing === true });
    box.addEventListener("change", () => {
      cos.now_playing = box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "hud_icon") {
    const box = h("input", { type: "checkbox", id: "f_hud_icon", checked: cos.icon !== false });
    box.addEventListener("change", () => {
      cos.icon = box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "flair") {
    const box = h("input", { type: "checkbox", id: "f_flair", checked: cos.flair === true });
    box.addEventListener("change", () => {
      cos.flair = box.checked;
      touch();
    });
    return row(f, terms, box);
  }
  if (f.id === "colors") return row(f, terms, colour_editor());
  if (f.id === "music_places") return row(f, terms, music_editor());
  if (f.id === "sfx") {
    return row(f, terms, select(f.id, f.choices, cos[f.id], (v) => {
      cos[f.id] = v;
      touch();
    }));
  }
  const inp = h("input", { type: "text", id: "f_cosseed", value: cos.seed, spellcheck: "false", autocomplete: "off", maxlength: "64", placeholder: "Leave empty for new music and colors each build" });
  inp.addEventListener("input", () => {
    cos.seed = inp.value;
    touch();
  });
  return row(f, terms, inp);
}

export function gen_line() {
  const line = h("p", { class: "genline", "aria-live": "polite" });
  const draw = () => {
    const miss = gen_missing();
    line.classList.toggle("ready", !miss);
    line.textContent = miss
      ? `Fill in ${miss}, then use Generate at the top right.`
      : install_on()
      ? `Generate, at the top right, builds the seed straight into the install folder${state.race_seed ? ", a race seed with no spoiler log" : ""}.`
      : `Generate, at the top right, builds the seed and downloads the mod as a zip${state.race_seed ? ", a race seed with no spoiler log, with the race file Seed.ootrr inside" : state.spoiler_log ? ", with Spoiler.txt and Seed.ootrr inside" : ""}.`;
  };
  draw();
  return { el: line, draw };
}

export function page_fields(page) {
  const secs = new Map();
  for (const f of FIELDS.filter((x) => x.page === page)) {
    if (!secs.has(f.section)) secs.set(f.section, []);
    secs.get(f.section).push(f);
  }
  return secs;
}
