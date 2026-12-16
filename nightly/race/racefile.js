// Race files (Seed.ootrr from a race seed), read the way the app reads them
// (randomizer/core/src/race.rs): only what the seed is made from, the seed's
// hash and a checksum over both. A race file shows no items, which is why a
// lobby may hand it out. An ordinary seed file lists every item, so it is refused.
//
// Used by the page (checking a file before it is uploaded) and by the relay
// (checking it again before handing it to everyone).

export const FORMAT = "ootrr-race";
export const MAX_BYTES = 16384;

// The title-screen hash icons, in the app's order (randomizer/cosmetics/src/hash_art.rs).
export const ICONS = [
  "Deku Stick", "Magic Bean", "Bomb", "Slingshot", "Boomerang", "Bombchu", "Bow", "Goron's Bracelet",
  "Small Key", "Megaton Hammer", "Hookshot", "Deku Nut", "Din's Fire", "Farore's Wind", "Nayru's Love", "Fairy Ocarina",
  "Bottle", "Kokiri Sword", "Master Sword", "Giant's Wallet", "Lens of Truth", "Golden Scale", "Deku Shield", "Hylian Shield",
  "Mirror Shield", "Iron Boots", "Hover Boots", "Goron Tunic", "Zora Tunic", "Gold Skulltula Token", "Boss Key", "Gerudo Card",
];

function murmur3(bytes, seed) {
  const mix = (k) => Math.imul(((k = Math.imul(k, 0xcc9e2d51)) << 15) | (k >>> 17), 0x1b873593);
  let h = seed >>> 0;
  const n = bytes.length & ~3;
  for (let i = 0; i < n; i += 4) {
    h ^= mix(bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16) | (bytes[i + 3] << 24));
    h = (Math.imul((h << 13) | (h >>> 19), 5) + 0xe6546b64) | 0;
  }
  let k = 0;
  const t = bytes.length & 3;
  if (t >= 3) k ^= bytes[n + 2] << 16;
  if (t >= 2) k ^= bytes[n + 1] << 8;
  if (t >= 1) {
    k ^= bytes[n];
    h ^= mix(k);
  }
  h ^= bytes.length;
  h ^= h >>> 16;
  h = Math.imul(h, 0x85ebca6b);
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
}

/** The five icons a seed hash shows on the title screen, in order. */
export function icons(hash) {
  const bytes = new TextEncoder().encode(hash);
  let v = (BigInt(murmur3(bytes, 0x49434f4e)) << 32n) | BigInt(murmur3(bytes, 0x48415348));
  const left = ICONS.map((_, i) => i);
  const out = [];
  for (let s = 0; s < 5; s++) {
    const n = BigInt(left.length);
    out.push(ICONS[left.splice(Number(v % n), 1)[0]]);
    v /= n;
  }
  return out;
}

const iconKey = (name) => name.toLowerCase().replace(/[^a-z0-9]+/g, "");

/**
 * What a seed hash a tracker reports is compared by. Trackers may send the 64-character hash or
 * the five title-screen icon names ("Deku Nut, Bow, Bottle, Fairy Ocarina, Boss Key"); both turn
 * into the icons, spelled loosely, so either matches a lobby's race file and each other.
 */
export function seedKey(reported) {
  const text = Array.isArray(reported) ? reported.join(",") : String(reported ?? "").trim();
  if (/^[0-9a-f]{64}$/i.test(text)) return icons(text.toLowerCase()).map(iconKey).join("|");
  const parts = text.split(/[,;|\n]+/).map(iconKey).filter(Boolean);
  return parts.join("|");
}

async function sha256(text) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

const str = (j, k) => (typeof j[k] === "string" ? j[k] : null);

/**
 * Checks a race file's text. Returns {file} with what the lobby shows, or {error}.
 * file: {text, seed, settings, game, generator, hash, icons}
 */
export async function readRaceFile(text) {
  if (typeof text !== "string" || !text.trim()) return { error: "The file is empty." };
  if (new TextEncoder().encode(text).length > MAX_BYTES) return { error: "That file is too big to be a race file." };
  let j;
  try {
    j = JSON.parse(text);
  } catch {
    return { error: "That is not a seed file." };
  }
  if (!j || typeof j !== "object") return { error: "That is not a seed file." };
  if (j.format !== FORMAT)
    return {
      error:
        "That is an ordinary seed file, which lists where every item is. Generate the seed with \"Generate a race seed\" ticked and upload its Seed.ootrr.",
    };
  if (j.version !== 1) return { error: typeof j.version === "number" && j.version > 1 ? "This race file is newer than the lobby understands." : "The race file's version is not valid." };
  const f = { seed: str(j, "seed"), settings: str(j, "settings"), game: str(j, "game"), generator: str(j, "generator"), hash: str(j, "hash") };
  if (Object.values(f).some((v) => v == null) || str(j, "checksum") == null) return { error: "The race file is missing a field." };
  if (!/^[0-9a-f]{64}$/i.test(f.hash) || f.generator.length > 64 || f.game.length > 128 || !f.seed || !f.settings.startsWith("OOTRR"))
    return { error: "The race file has a malformed field." };
  const sum = await sha256(`${FORMAT}\nversion\t1\nseed\t${f.seed}\nsettings\t${f.settings}\ngame\t${f.game}\ngenerator\t${f.generator}\nhash\t${f.hash}\n`);
  if (sum !== j.checksum) return { error: "The race file's checksum does not match: it was edited or damaged." };
  return { file: { text, ...f, hash: f.hash.toLowerCase(), icons: icons(f.hash) } };
}
