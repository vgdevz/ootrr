import { h, fill, toast } from "./dom.js";
import { post } from "./api.js";
import { state, touch } from "./store.js";
import { ib } from "./cosmetics.js";

// The music editor: every place music plays at, the track it gets, and the tracks it may get
// (game tracks of its kind and the songs of the custom music folder). A place with no pick is
// left to the Music shuffle; with the shuffle off it keeps its own track.

let info = null; // { groups, places, songs } from /api/music/places
let asked = null; // the folder info was read for
let open = null;
let redraw = null;

const SHUFFLES = ["grouped", "anywhere"];

async function load(folder) {
  const r = await post("/api/music/places", { folder });
  info = r;
  asked = folder;
}

// Mirrors music_places::fits: a place may play its own track, a song (not at a fanfare), or a
// game track another place gives of the same fanfare-ness.
function fits(place, track) {
  if (track === place.key) return true;
  const song = info.songs.find((s) => s.key === track);
  if (song) return !!song.fanfare === (place.kind === "fanfare");
  const t = info.places.find((p) => p.key === track);
  return !!t && t.gives && (t.kind === "fanfare") === (place.kind === "fanfare");
}

function label_of(track) {
  const p = info.places.find((x) => x.key === track);
  if (p) return p.label;
  const s = info.songs.find((x) => x.key === track);
  if (s) return s.file.replace(/\.wav$/i, "").replace(/\.(otr|o2r): /i, ": ");
  return `${track} (not in the folder)`;
}

// Called by the custom music folder row and the Music shuffle choice.
export function music_changed() {
  if (redraw) redraw();
}

export function music_editor() {
  const cos = state.cosmetic;
  cos.music_picks = cos.music_picks || {};
  cos.music_locks = cos.music_locks || {};
  const box = h("div", { class: "ced med", id: "f_music_places" });
  let busy = false;

  const changed = () => {
    touch();
    draw();
  };
  const groups = () => info.groups.map((g) => [g, info.places.filter((p) => p.group === g)]).filter(([, ps]) => ps.length);
  const unlocked = (ps) => ps.filter((p) => !cos.music_locks[p.key]);
  const roll_into = async (ps) => {
    if (busy) return;
    busy = true;
    try {
      const r = await post("/api/music/roll", { music: SHUFFLES.includes(cos.music) ? cos.music : "grouped", folder: (cos.custom_music || "").trim() });
      for (const p of ps) if (r.music && r.music[p.key]) cos.music_picks[p.key] = r.music[p.key];
      changed();
    } catch (e) {
      toast(e.message);
    } finally {
      busy = false;
    }
  };
  const said = (p) => {
    const v = cos.music_picks[p.key];
    if (!v) return SHUFFLES.includes(cos.music) ? "shuffled at each build" : "original";
    if (v === p.key) return "original, kept";
    return fits(p, v) ? "picked" : "not available";
  };

  const row = (g, p) => {
    const lk = !!cos.music_locks[p.key];
    const v = cos.music_picks[p.key] || "";
    const sel = h("select", { "aria-label": `Track for ${p.label}` });
    sel.append(h("option", { value: "" }, SHUFFLES.includes(cos.music) ? "Shuffle decides" : "Original (not picked)"));
    sel.append(h("option", { value: p.key }, `Original: ${p.label}`));
    const game = info.places.filter((t) => t.key !== p.key && fits(p, t.key));
    if (game.length) sel.append(h("optgroup", { label: "Game tracks" }, game.map((t) => h("option", { value: t.key }, t.label))));
    const songs = info.songs.filter((s) => !!s.fanfare === (p.kind === "fanfare"));
    if (songs.length) sel.append(h("optgroup", { label: "Your songs" }, songs.map((s) => h("option", { value: s.key }, label_of(s.key)))));
    if (v && ![...sel.options].some((o) => o.value === v)) sel.append(h("option", { value: v }, label_of(v)));
    sel.value = v;
    sel.addEventListener("change", () => {
      if (sel.value) cos.music_picks[p.key] = sel.value;
      else delete cos.music_picks[p.key];
      changed();
    });
    const bad = v && !fits(p, v);
    return h("div", { class: `crow mrow${lk ? " lk" : ""}` },
      h("div", { class: "cname" }, h("span", null, p.label), h("span", { class: `chex${v ? " on" : ""}${bad ? " err" : ""}` }, said(p))),
      sel,
      h("div", { class: "cacts" },
        p.kind === "fanfare" && !SHUFFLES.includes(cos.music) && !game.length ? null : ib("die", `Shuffle ${p.label}`, () => roll_into([p])),
        ib("reset", `Reset ${p.label}`, () => {
          delete cos.music_picks[p.key];
          changed();
        }),
        ib(lk ? "lock" : "open", lk ? `Unlock ${p.label}` : `Lock ${p.label}`, () => {
          if (lk) delete cos.music_locks[p.key];
          else cos.music_locks[p.key] = true;
          changed();
        }, lk)));
  };

  const fold = ([g, ps]) => {
    const n = ps.filter((p) => cos.music_locks[p.key]).length;
    const picked = ps.filter((p) => cos.music_picks[p.key]).length;
    const all = n === ps.length;
    const d = h("details", { class: "cfold" },
      h("summary", null,
        h("span", { class: "cgname" }, g),
        h("small", null, [`${ps.length} places`, picked ? `${picked} picked` : "", n ? `${n} locked` : ""].filter(Boolean).join(" · ")),
        h("span", { class: "csp" }),
        ib(all ? "lock" : "open", all ? `Unlock ${g}` : `Lock ${g}`, (e) => {
          e.preventDefault();
          for (const p of ps) {
            if (all) delete cos.music_locks[p.key];
            else cos.music_locks[p.key] = true;
          }
          changed();
        }, all)),
      h("div", { class: "crows" }, ps.map((p) => row(g, p))));
    d.open = open.has(g);
    d.addEventListener("toggle", () => {
      if (d.open) open.add(g);
      else open.delete(g);
    });
    return d;
  };

  const draw = () => {
    if (!info) return;
    const gs = groups();
    if (!open) open = new Set();
    const ps = info.places;
    const n = ps.filter((p) => cos.music_locks[p.key]).length;
    const picked = ps.filter((p) => cos.music_picks[p.key]).length;
    const on = SHUFFLES.includes(cos.music);
    const hint = cos.music === "none"
      ? "No Music is on, so nothing here is used."
      : on
        ? "Places with a pick play it in every build. The Music shuffle deals the rest at each build. Shuffle unlocked shows a whole shuffle you can then change."
        : "Music shuffle is off: places with a pick play it, the rest keep their own music. Shuffle unlocked picks a whole shuffle you can then change.";
    const songs = info.songs.length;
    fill(box,
      h("div", { class: "cedbar" },
        h("button", { type: "button", class: "btn", onclick: () => roll_into(unlocked(ps)) }, "Shuffle unlocked"),
        h("button", { type: "button", class: "btn", onclick: () => {
          for (const p of unlocked(ps)) cos.music_picks[p.key] = p.key;
          changed();
        } }, "Original for unlocked"),
        h("button", { type: "button", class: "btn", onclick: () => {
          for (const p of unlocked(ps)) delete cos.music_picks[p.key];
          changed();
        } }, "Reset unlocked"),
        h("span", { class: "csp" }),
        h("span", { class: "hint" }, `${picked} picked · ${n} locked`),
        h("button", { type: "button", class: "btn", onclick: () => {
          if (n === ps.length) cos.music_locks = {};
          else for (const p of ps) cos.music_locks[p.key] = true;
          changed();
        } }, n === ps.length ? "Unlock all" : "Lock all")),
      h("div", { class: "cfolds" }, gs.map(fold)),
      h("p", { class: "hint" }, hint, songs ? ` ${songs} song${songs === 1 ? "" : "s"} from your custom music folder can be picked.` : " Set a custom music folder to pick your own songs too."));
  };

  redraw = async () => {
    const folder = (cos.custom_music || "").trim();
    if (!info || folder !== asked) {
      try {
        await load(folder);
      } catch (e) {
        if (!info) return fill(box, h("p", { class: "why err" }, e.message));
        info.songs = [];
        asked = folder;
      }
      if (folder !== (cos.custom_music || "").trim()) return;
    }
    draw();
  };
  fill(box, h("p", { class: "hint" }, "Reading the music places…"));
  redraw();
  return box;
}
