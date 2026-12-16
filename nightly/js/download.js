import { h } from "./dom.js";
import { get_blob, last_zip } from "./api.js";


const NAME_RE = /[^A-Za-z0-9 _\-!.]/g;

export function mod_name(name, seed) {
  const s = String(seed || "seed").replace(NAME_RE, "-") || "seed";
  let out = String(name || "OOTRR-<seed>").replaceAll("<seed>", s);
  while (out.includes("..")) out = out.replaceAll("..", ".");
  return out.slice(0, 64).trim();
}

async function zip_blob() {
  return last_zip() || (await get_blob("/api/build/zip"));
}

export async function save_zip(name) {
  const z = await zip_blob();
  const u = URL.createObjectURL(z);
  const a = h("a", { href: u, download: `${name}.zip` });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(u), 60000);
}

export function zip_button(name, on_error) {
  return h("button", { type: "button", class: "btn primary", onclick: () => save_zip(name).catch((e) => on_error && on_error(e)) }, "Download the mod (.zip)");
}
