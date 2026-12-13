// OOTRR Test Tool: console commands for testing in the running game, run with `Longshot.exe mod eval`.
// `help()` lists them; README.md explains how to start the game with the tool and call them.
import { update, state, flags } from "longshot/game";
import player from "longshot/player";
import world from "longshot/world";
import actors from "longshot/actors";
import log from "longshot/log";
import items from "longshot/items";
import { damageTaken, remove } from "longshot/rules";

type Spot = { map: string; pos: [number, number, number]; yaw: number; exact?: boolean };

// Named places for `tp(name)`. A map name may leave out its age (_Child/_Adult): travel picks Link's.
// Add your own: stand there, call `here()`, copy its map, pos and yaw.
const SPOTS: Record<string, Spot> = {
  // Just inside each dungeon's boss door.
  deku: { map: "InsideTheDekuTree", pos: [-29.0, 53.0, 50.59], yaw: 0 },
  dodongo: { map: "DodongoCavern", pos: [14.31, 92.4, -77.93], yaw: 90 },
  jabu: { map: "InsideJabuJabuBelly", pos: [41.83, 99.56, -68.9], yaw: 159.6 },
  forest: { map: "ForestTemple", pos: [-0.04, 59.53, -44.86], yaw: 180 },
  fire: { map: "FireTemple", pos: [-43.0, 105.0, 0.0], yaw: -90 },
  water: { map: "WaterTemple", pos: [-4.5, 131.36, -75.18], yaw: 180 },
  shadow: { map: "ShadowTemple", pos: [-138.51, 42.0, 21.05], yaw: 0 },
  spirit: { map: "SpiritTemple", pos: [0.0, 135.0, -123.3], yaw: 180 },
  // Hyrule Field: the chest in the rocks east of the cow grotto hole (a child opens it once the
  // fairy note beside it was read as an adult; the note is only in the adult map).
  hfrockschest: { map: "HyruleField", pos: [-213.3, 134.5, 136.2], yaw: 0 },
};

// Just outside each dungeon's boss door, facing it.
const DOORS: Record<string, Spot> = {
  deku: { map: "InsideTheDekuTree", pos: [-29.0, 53.0, 43.6], yaw: 0 },
  dodongo: { map: "DodongoCavern", pos: [7.3, 92.4, -77.94], yaw: 90 },
  jabu: { map: "InsideJabuJabuBelly", pos: [39.39, 99.56, -62.34], yaw: 159.6 },
  forest: { map: "ForestTemple", pos: [-0.04, 59.53, -37.86], yaw: 180 },
  fire: { map: "FireTemple", pos: [-36.0, 105.0, 0.0], yaw: -90 },
  water: { map: "WaterTemple", pos: [-4.5, 131.36, -68.18], yaw: 180 },
  shadow: { map: "ShadowTemple", pos: [-138.51, 42.0, 16.05], yaw: 0 },
  spirit: { map: "SpiritTemple", pos: [0.0, 135.0, -116.3], yaw: 180 },
};

const KEYS = ["ForestTemple", "FireTemple", "WaterTemple", "ShadowTemple", "SpiritTemple"];

const HELP = [
  "tp(name)              warp to a named spot: " + Object.keys(SPOTS).join(", "),
  "door(name)            warp just outside a boss door: " + Object.keys(DOORS).join(", "),
  "warp(map, x, y, z, yaw?) warp to a map and a position (map without _Child/_Adult: Link's age)",
  "go(map)               warp to a map's first entrance",
  "pos(x, y, z, yaw?)    move Link within the current map",
  "age(child|adult, stay?) change age; stay (default true) keeps Link where he stood",
  "here()                where Link stands: map, position, facing",
  "give(item, n?)        grant an item by actor name (Item_Hookshot, Weapon_Sword_Master, ...)",
  "keys()                every temple's boss key",
  "flag(name) / setflag(name, value) / exp(name) / step(quest)   read or write game data",
  "near(r?, prefix?)     actors within r of Link",
  "god(on?)              heart protection: Link takes no damage (god(false) to stop)",
  "kill(r?)              every enemy within r takes its life in damage",
  "q(x, tag?)            writes x to the mod log, numbered and tagged (mod eval prints only null): q(flag('X'), 'X')",
];

function base(map: string): string {
  return map.replace(/_(Child|Adult)$/, "");
}

function sameMap(have: string | null | undefined, want: string): boolean {
  return !!have && (have === want || base(have) === base(want));
}

function link() {
  const p = player.state();
  if (!p || !p.position) return null;
  const near = actors.list({ near: { position: p.position, within: 0.5 }, nearest: true, limit: 4 });
  return near.find((a) => a.file === "Player" || a.type === "Player") ?? near[0] ?? null;
}

function place(s: Spot) {
  player.setPosition({ x: s.pos[0], y: s.pos[1], z: s.pos[2] });
  const me = link();
  if (me) actors.setRotation(me.actor, { yaw: s.yaw, pitch: 0, roll: 0 });
}

let pending: Spot | null = null;
let wait = 0;
let tries = 0;

function near(s: Spot): boolean {
  const q = player.state()?.position;
  return !!q && Math.hypot(q.x - s.pos[0], q.z - s.pos[2]) < 1.5;
}

// Once Link stands in the spot's map, out of the load, the spot; again every half second until he is there.
update.on(() => {
  if (!pending) return;
  const g = state();
  if (g.loading || !(pending.exact ? g.map === pending.map : sameMap(g.map, pending.map)) || !player.state()?.position) {
    wait = 0;
    return;
  }
  wait += 1;
  if (wait < 30 || wait % 30 !== 0) return;
  if (near(pending)) {
    log.info(`at ${g.map} ${JSON.stringify(pending.pos)} yaw ${pending.yaw}`);
    pending = null;
    wait = 0;
    tries = 0;
    return;
  }
  tries += 1;
  if (tries > 40) {
    log.info(`gave up on ${pending.map}`);
    pending = null;
    tries = 0;
    return;
  }
  place(pending);
});

const g = globalThis as Record<string, unknown>;

// A map name as world.travel takes it: one given without its age becomes the first destination of that
// place (travel then uses the one for Link's age).
function mapName(map: string): string {
  for (const d of world.destinations()) {
    for (const m of [d.child, d.adult]) {
      if (m && (m === map || base(m) === map)) return m;
    }
  }
  return map;
}

async function go(s: Spot) {
  pending = s;
  wait = 0;
  tries = 0;
  if (player.state() && sameMap(state().map, s.map)) return `moving within ${state().map}`;
  const r = await world.travel(mapName(s.map));
  return JSON.stringify(r);
}

function facing(): number {
  const me = link();
  return (me ? actors.info(me.actor)?.rotation?.yaw : null) ?? 0;
}

g.help = () => {
  log.info("commands:\n" + HELP.join("\n"));
  return HELP.join("\n");
};

g.tp = async (name: string) => {
  const s = SPOTS[name];
  if (!s) return `unknown: ${name} (one of ${Object.keys(SPOTS).join(", ")})`;
  return go(s);
};

g.door = async (name: string) => {
  const s = DOORS[name];
  if (!s) return `unknown: ${name} (one of ${Object.keys(DOORS).join(", ")})`;
  return go(s);
};

g.warp = async (map: string, x: number, y: number, z: number, yaw = 0) => go({ map, pos: [x, y, z], yaw });

// The age changes through the game's own map change, which lands Link at the map's first entrance; with
// stay, he is put back where he stood in the other age's map (the two maps differ: he can land in a wall).
g.age = async (a: "child" | "adult", stay = true) => {
  const p = player.state()?.position;
  const yaw = facing();
  const r = await player.setAge(a);
  if (stay && p && r.done && r.map) {
    // exact: the other age's map, not the one he is leaving (same place, other suffix).
    pending = { map: r.map, pos: [p.x, p.y, p.z], yaw, exact: true };
    wait = 0;
    tries = 0;
  }
  log.info(`age ${a} ${JSON.stringify(r)}`);
  return JSON.stringify(r);
};

g.keys = async () => {
  const out: string[] = [];
  for (const k of KEYS) out.push(`${k}: ${await items.grant(`Item_Dungeon_BossKey_${k}`)}`);
  log.info(`keys ${out.join(", ")}`);
  return out.join(", ");
};

g.here = () => {
  const p = player.state();
  const me = link();
  const info = me ? actors.info(me.actor) : null;
  const out = {
    map: state().map,
    pos: p?.position ?? null,
    yaw: info?.rotation?.yaw ?? null,
    actor: me ? `${me.file}/${me.type}` : null,
  };
  log.info(`here ${JSON.stringify(out)}`);
  return JSON.stringify(out);
};

g.go = async (map: string) => JSON.stringify(await world.travel(mapName(map)));

g.pos = (x: number, y: number, z: number, yaw = 0) => {
  place({ map: state().map ?? "", pos: [x, y, z], yaw });
  return "placed";
};

// Every enemy within r of Link takes damage equal to its life.
g.kill = (r = 30) => {
  const p = player.state()?.position;
  const me = link();
  if (!p || !me) return "no Link";
  const out: string[] = [];
  for (const a of actors.list({ near: { position: p, within: r }, limit: 200 })) {
    if (!a.file.startsWith("Enemy_") || !a.life || a.life <= 0) continue;
    out.push(`${a.file}:${actors.damage(a.actor, a.life, me.actor)}`);
  }
  log.info(`kill ${out.join(", ")}`);
  return out.join(", ") || "none";
};

g.near = (r = 15, prefix = "") => {
  const p = player.state()?.position;
  if (!p) return "no Link";
  return actors
    .list({ near: { position: p, within: r }, limit: 200 })
    .filter((a) => a.file.startsWith(prefix))
    .map((a) => `${a.file} ${a.position ? [a.position.x, a.position.y, a.position.z].map((v) => v.toFixed(1)).join(",") : "?"} life ${a.life}`)
    .join(" | ");
};

g.flag = (n: string) => (flags.has(n) ? flags.get(n) : `unknown ${n}`);
g.setflag = (n: string, v: number) => flags.set(n, v);
g.exp = (n: string) => flags.evaluate(n);
g.step = (q: string) => flags.enumValue(`Step_${q}`);
// Heart protection: a rule that holds every hit Link takes to 0.
let shield: ReturnType<typeof damageTaken.add> | null = null;
g.god = (on = true) => {
  if (on && !shield) shield = damageTaken.add({ max: 0, last: true });
  if (!on && shield) {
    remove(shield);
    shield = null;
  }
  return shield ? "heart protection on" : "heart protection off";
};
g.give = async (item: string, n = 1) => JSON.stringify(await items.grant(item, { count: n }));

// q(x, tag?): logs x (mod eval prints only null), so a caller reads answers from the mod log. Each answer
// is numbered (and tagged when given): the log can lag a line behind, so match the number or tag, never just
// take the last line.
let asked = 0;
g.q = async (x: unknown, tag = "") => {
  const v = await x;
  asked += 1;
  log.info(`Q#${asked}${tag ? ` ${tag}` : ""} ${JSON.stringify(v)}`);
  return v;
};

log.info("ootrr test tool ready: help() lists the commands");
