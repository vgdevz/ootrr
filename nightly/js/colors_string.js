// The colors string: every part color, lock and re-roll choice of the Colors page in one short
// line that can be shared and loaded again, like the settings string.
//
// After the tag it is base64url of: one header byte (bit 0 re-roll, bit 1 shades of one color,
// bit 2 the rest is deflated), then the count of parts that follow, then 3 bits per part in the
// order of PARTS (2 bits: 0 unset, 1 random, 2 a color; 1 bit: locked), then 3 bytes of red,
// green and blue for each part that has a color. Parts after the last one set or locked are left
// out.
import { h, fill, notice, copy, toast } from "./dom.js";
import { state, restore_colors } from "./store.js";

const TAG = "OOTRRC1-";

// The order parts are written in. Add new parts at the end only: strings already shared keep
// their meaning that way.
const PARTS = [
  "kokiri", "kokiri_cloth", "kokiri_ropes", "kokiri_pants", "kokiri_shirt", "kokiri_belt", "feathers", "goron",
  "goron_trim", "goron_belt", "goron_beads", "zora", "zora_pattern", "zora_ropes", "zora_belt", "zora_shirt",
  "zora_scales", "zora_feather", "boots", "gloves", "leather_trim", "kokiri_sword", "kokiri_hilt", "kokiri_sheath",
  "master_sword", "master_blade", "master_sheath", "master_sheath_gold", "biggoron_sword", "biggoron_gold",
  "biggoron_sheath", "deku_shield", "hylian_shield", "mirror_shield", "mirror_face", "golden_gauntlets",
  "goron_bracelet", "bracelet_gem", "hair", "eyes", "navi", "hearts", "echo_gem", "echo_gem_frame",
];

const REROLL = 1;
const SHARED = 2;
const DEFLATED = 4;
const HEX = /^#[0-9a-f]{6}$/;

function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function unb64url(t) {
  const s = atob(t.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(s, (c) => c.charCodeAt(0));
}

async function through(bytes, stream) {
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(stream)).arrayBuffer());
}

/// The colors string of the colors `cos` holds.
export async function encode(cos) {
  const parts = cos.parts || {};
  const locks = cos.locks || {};
  const kind = (id) => (parts[id] === "random" ? 1 : HEX.test(parts[id] || "") ? 2 : 0);
  let n = PARTS.length;
  while (n > 0 && !kind(PARTS[n - 1]) && !locks[PARTS[n - 1]]) n--;
  const bits = new Uint8Array(Math.ceil((3 * n) / 8));
  const rgb = [];
  for (let i = 0; i < n; i++) {
    const id = PARTS[i];
    const v = kind(id) | (locks[id] ? 4 : 0);
    for (let b = 0; b < 3; b++) if (v & (1 << b)) bits[(3 * i + b) >> 3] |= 1 << ((3 * i + b) & 7);
    if (kind(id) === 2) for (let c = 0; c < 3; c++) rgb.push(parseInt(parts[id].slice(1 + 2 * c, 3 + 2 * c), 16));
  }
  const body = Uint8Array.from([n, ...bits, ...rgb]);
  let head = (cos.reroll ? REROLL : 0) | (cos.style === "shared" ? SHARED : 0);
  let tail = body;
  const packed = await through(body, new CompressionStream("deflate-raw"));
  if (packed.length < body.length) {
    head |= DEFLATED;
    tail = packed;
  }
  return TAG + b64url(Uint8Array.from([head, ...tail]));
}

const DAMAGED = "That colors string is damaged. Copy it again, all of it.";

// Typed into Import instead of a colors string: pink hair, locked.
const ONTICO = { hair: "#c84090" };
const ONTICO_LOCKS = { hair: true };

/// Replaces every color in `cos` with the ones in the colors string `text`. Returns how many parts
/// the string set that this version does not know.
export async function load(cos, text) {
  const t = text.trim().replace(/\s+/g, "");
  if (t.toLowerCase() === "ontico") {
    cos.parts = {};
    cos.locks = {};
    restore_colors({ parts: ONTICO, locks: ONTICO_LOCKS, reroll: false, style: "random" });
    return 0;
  }
  if (!t.startsWith(TAG)) throw new Error("That is not a colors string. A colors string starts with OOTRRC1-.");
  let b;
  try {
    b = unb64url(t.slice(TAG.length));
  } catch {
    throw new Error(DAMAGED);
  }
  if (!b.length) throw new Error(DAMAGED);
  const head = b[0];
  let body = b.subarray(1);
  if (head & DEFLATED) {
    try {
      body = await through(body, new DecompressionStream("deflate-raw"));
    } catch {
      throw new Error(DAMAGED);
    }
  }
  if (!body.length) throw new Error(DAMAGED);
  const n = body[0];
  const nb = Math.ceil((3 * n) / 8);
  if (body.length < 1 + nb) throw new Error(DAMAGED);
  const out = {};
  const locks = {};
  let at = 1 + nb;
  let unknown = 0;
  for (let i = 0; i < n; i++) {
    let v = 0;
    for (let bit = 0; bit < 3; bit++) if (body[1 + ((3 * i + bit) >> 3)] & (1 << ((3 * i + bit) & 7))) v |= 1 << bit;
    const k = v & 3;
    if (k === 3) throw new Error(DAMAGED);
    let pick = null;
    if (k === 1) pick = "random";
    if (k === 2) {
      if (at + 3 > body.length) throw new Error(DAMAGED);
      pick = "#" + [...body.subarray(at, at + 3)].map((x) => x.toString(16).padStart(2, "0")).join("");
      at += 3;
    }
    const id = PARTS[i];
    if (!id) {
      if (pick || v & 4) unknown++;
      continue;
    }
    if (pick) out[id] = pick;
    if (v & 4) locks[id] = true;
  }
  if (at !== body.length) throw new Error(DAMAGED);
  cos.parts = {};
  cos.locks = {};
  restore_colors({ parts: out, locks, reroll: !!(head & REROLL), style: head & SHARED ? "shared" : "random" });
  return unknown;
}

function modal(title, body, foot, focus) {
  const close = () => {
    document.removeEventListener("keydown", key, true);
    overlay.remove();
  };
  const key = (e) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      close();
    }
  };
  const overlay = h(
    "div",
    { class: "overlay", onclick: (e) => e.target === overlay && close() },
    h(
      "div",
      { class: "dialog", role: "dialog", "aria-modal": "true", "aria-label": title },
      h("header", null, h("h2", null, title)),
      h("div", { class: "body stack" }, body),
      h("footer", null, ...foot, h("button", { type: "button", class: "btn", onclick: close }, "Close")),
    ),
  );
  document.addEventListener("keydown", key, true);
  document.body.append(overlay);
  if (focus) focus.focus();
  return close;
}

/// Opens the Export dialog: the colors string of `cos`, with a Copy button.
export async function export_colors(cos) {
  const s = await encode(cos);
  const out = h("textarea", { readonly: true, rows: "3", class: "mono", "aria-label": "Colors string", spellcheck: "false" }, s);
  const said = h("div", { "aria-live": "polite" });
  const cp = h("button", { type: "button", class: "btn primary", onclick: async () => {
    await copy(s);
    fill(said, notice("ok", "Copied."));
  } }, "Copy");
  modal("Export colors", [h("p", { class: "hint" }, "Share this colors string. Anyone who imports it gets every part color, lock and re-roll choice shown here."), out, said], [cp], cp);
  out.select();
}

/// Opens the Import dialog. `loaded` runs after a string replaced the colors in `cos`.
export function import_colors(cos, loaded) {
  const imp = h("textarea", { rows: "3", class: "mono", "aria-label": "Colors string to import", placeholder: "Paste a colors string here", spellcheck: "false" });
  const said = h("div", { "aria-live": "polite" });
  let close = null;
  const take = async () => {
    const t = imp.value.trim();
    if (!t) return fill(said, notice("warn", "Paste a colors string first."));
    try {
      const unknown = await load(cos, t);
      loaded();
      close();
      if (unknown) toast(`${unknown} part${unknown === 1 ? "" : "s"} in that colors string ${unknown === 1 ? "is" : "are"} not in this version of OOTRR, so ${unknown === 1 ? "it was" : "they were"} skipped.`);
    } catch (e) {
      fill(said, notice("error", e.message));
    }
  };
  close = modal("Import colors", [h("p", { class: "hint" }, "Loading a colors string replaces every part color, lock and re-roll choice."), imp, said], [h("button", { type: "button", class: "btn primary", onclick: take }, "Load colors")], imp);
}
