import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { Host } from "../host.js";
import { DirHandle } from "./nodefs.mjs";

const args = process.argv.slice(2);
const flag = (k, d) => {
  const i = args.indexOf(k);
  return i >= 0 ? args[i + 1] : d;
};
const exe = flag("--exe"), wasm = flag("--wasm"), game = flag("--game"), port = flag("--port", "47995");
const only = flag("--only", "").split(",").filter(Boolean);
if (!exe || !wasm || !game) {
  console.error("usage: node --experimental-wasm-jspi site/test/devtools_parity.mjs --exe <ootrr-devtools> --wasm <ootrr-devtools.wasm> --game <romfs> [--only <map,map>]");
  process.exit(2);
}

const local = spawn(exe, [game, "--port", port, "--no-browser", "--no-live"], { stdio: ["ignore", "pipe", "inherit"] });
const url = await new Promise((ok, bad) => {
  local.stdout.once("data", (d) => ok(String(d).trim().replace(/\/$/, "")));
  local.once("exit", (c) => bad(new Error(`the local program ended with ${c}`)));
});

const host = new Host(await WebAssembly.compile(readFileSync(wasm)), { async: true, args: ["ootrr-devtools", "--stdio", "/game/romfs"], log: (t) => console.warn(t) });
await host.mount_handle("/game/romfs", new DirHandle(game));

const sum = (b) => createHash("sha256").update(b).digest("hex");
const from_local = async (p) => {
  const r = await fetch(url + p);
  return [r.status, new Uint8Array(await r.arrayBuffer())];
};
const from_web = async (p) => {
  const r = await host.request("GET", p, null);
  return [r.status, r.body];
};
const spent = { local: 0, web: 0 };
let same = 0;
const bad = [];
async function both(p) {
  const t0 = performance.now();
  const [ls, lb] = await from_local(p);
  const t1 = performance.now();
  const [ws, wb] = await from_web(p);
  spent.local += t1 - t0;
  spent.web += performance.now() - t1;
  if (ls === ws && sum(lb) === sum(wb)) same += 1;
  else bad.push(`${p.slice(0, 100)}: local ${ls} ${lb.length} bytes, web ${ws} ${wb.length} bytes`);
  return [ls, lb];
}

try {
  const [, list] = await both("/api/maps");
  for (const p of ["/api/boxes", "/api/search", "/api/mismatch", "/api/versions", "/api/check?name=Song%20from%20Ocarina%20of%20Time"]) await both(p);
  const maps = JSON.parse(Buffer.from(list).toString()).maps.map((m) => m.name).filter((n) => !only.length || only.includes(n));
  for (const [k, n] of maps.entries()) {
    const [s, b] = await both(`/api/map?name=${encodeURIComponent(n)}`);
    if (s !== 200) continue;
    const ids = (JSON.parse(Buffer.from(b).toString()).tiles || []).map((t) => (typeof t === "string" ? t : t.id));
    for (let i = 0; i < ids.length; i += 8) await both(`/api/tiles?map=${encodeURIComponent(n)}&ids=${encodeURIComponent(ids.slice(i, i + 8).join(","))}`);
    console.log(`[${k + 1}/${maps.length}] ${n}: ${ids.length} tiles, ${same} same, ${bad.length} differ, local ${(spent.local / 1000).toFixed(1)} s, web ${(spent.web / 1000).toFixed(1)} s`);
  }
} finally {
  local.kill();
}
for (const b of bad.slice(0, 20)) console.log(b);
console.log(`${same} answers the same, ${bad.length} different`);
process.exit(bad.length ? 1 : 0);
