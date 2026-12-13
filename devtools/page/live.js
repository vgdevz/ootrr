"use strict";
const LOCAL = "http://127.0.0.1:47822";
const L = { on: false, off: false, drawn: "", follow: (() => { try { return localStorage.getItem("follow") === "1"; } catch { return false; } })(), now: null, why: "", seed: null, save: null, map: "", refused: false, seedWhy: "", busy: false, cut: null, games: [], targetPid: null, gamesLoaded: false, pidRow: null, pidSel: null, pidKey: "", liveTop: null, liveRest: null };
const FLOOR = 4;
const heading = n => ((n.yaw % 360) + 360) % 360;

async function liveGet(path) {
  const r = await fetch(LIVE_BASE + path, HOSTED ? { targetAddressSpace: "loopback" } : {});
  if (!r.ok) throw await said(r);
  return r.json();
}
const liveKey = () => JSON.stringify([L.on, L.off, L.refused, L.now, L.why, L.seedWhy, L.save, L.targetPid, L.games, S.foundChecks ? S.foundChecks.size : -1]);
async function refreshGames() {
  if (HOSTED || L.off) return;
  try {
    const j = await get("/api/live/games");
    L.games = Array.isArray(j.games) ? j.games : [];
    if ("target_pid" in j) L.targetPid = j.target_pid;
    L.gamesLoaded = true;
    if (liveKey() !== L.drawn) showLive();
  } catch {
  }
}
function livePidRow() {
  const byPid = new Map();
  for (const g of L.games) {
    if (g && g.pid) byPid.set(g.pid, g);
  }
  if (L.now && L.now.pid && !byPid.has(L.now.pid)) byPid.set(L.now.pid, { pid: L.now.pid, user: "", takeover: false, pipe: "" });
  if (L.targetPid && !byPid.has(L.targetPid)) byPid.set(L.targetPid, { pid: L.targetPid, user: "", takeover: false, pipe: "" });
  const items = [["", "Auto"]];
  const pids = Array.from(byPid.keys()).sort((a, b) => a - b);
  for (const pid of pids) {
    const g = byPid.get(pid);
    const tag = g.user ? ` (${g.user})` : g.takeover ? " (takeover)" : g.pipe ? " (pipe)" : "";
    const cur = L.now && L.now.pid === pid ? " *" : "";
    items.push([String(pid), `PID ${pid}${tag}${cur}`]);
  }
  if (!L.pidRow) {
    const sel = el("select", { id: "live-pid-select", title: "Choose which running Longshot process to attach to" });
    sel.addEventListener("change", async () => {
      const pid = sel.value ? Number(sel.value) : null;
      try {
        const res = await post("/api/live/select", { pid });
        L.targetPid = res.target_pid ?? null;
        await poll(true);
      } catch (e) {
        L.why = e.message || String(e);
        showLive();
      }
    });
    L.pidSel = sel;
    L.pidKey = "";
    L.pidRow = el("div", { className: "row" }, el("span", { className: "soft", textContent: "Game PID:" }), sel, button("Refresh", () => refreshGames()));
  }
  const wantVal = L.targetPid ? String(L.targetPid) : "";
  const optsKey = JSON.stringify(items);
  if (optsKey !== L.pidKey) {
    L.pidSel.replaceChildren(...items.map(([value, textContent]) => el("option", { value, textContent })));
    L.pidKey = optsKey;
    L.pidSel.value = wantVal;
  } else if (L.pidSel.value !== wantVal) {
    L.pidSel.value = wantVal;
  }
  return L.pidRow;
}
function showLive() {
  L.drawn = liveKey();
  const liveBox = $("live");
  const out = [];
  if (HOSTED && !L.on) {
    out.push(para("Start ootrr-devtools on this computer, then press Connect. The browser may ask for permission.", "soft"), el("div", { className: "row" }, button("Connect", () => { L.on = true; L.refused = false; poll(true); })));
    if (L.refused) out.push(para("The browser didn't let this page reach the program, or it isn't running. Its own page needs no permission:", "warn"), el("a", { href: LOCAL + "/", target: "_blank", rel: "noopener", textContent: LOCAL }));
    liveBox.replaceChildren(...out);
  } else if (L.off) {
    out.push(para("This program was started with --no-live, so it doesn't look for a running game.", "soft"));
    liveBox.replaceChildren(...out);
  } else {
    const statusEl = para(L.now ? `${L.now.map}${L.now.child === null ? "" : L.now.child ? ", child" : ", adult"}${L.now.moving ? " at " + two(L.now.pos) : ""}` : L.why || "looking for the game...", L.now ? "" : "soft");
    if (L.now && L.now.warp && L.now.warp.ok === false && L.now.pid && !HOSTED) {
      out.push(para(L.now.warp.why || "this game cannot be controlled automatically", "warn"));
      out.push(el("div", { className: "row" }, button(`Control pid ${L.now.pid}`, async () => {
        try {
          await post("/api/live/control", { pid: L.now.pid });
          await poll(true);
        } catch (e) {
          L.why = e.message || String(e);
          showLive();
        }
      })));
    }
    out.push(check("follow", "Follow Link", L.follow, v => { L.follow = v; L.map = ""; try { localStorage.setItem("follow", v ? "1" : "0"); } catch {} }));
    if (L.now && L.now.moving && L.now.yaw !== null) out.push(para(`Facing ${Math.round(heading(L.now)) % 360} degrees (0 is +z, 90 is +x)`, "soft"));
    if (L.now && !L.now.moving) out.push(para("Link's position hasn't been seen to move on this map, so it may be old. Until it does, he isn't marked and the height isn't cut at his floor.", "warn"));
    if (S.foundChecks) out.push(para(`${S.foundChecks.size} checks collected`, "soft"));
    if (L.save) out.push(para(`Save ${L.save.slot}`, "soft"));
    if (L.seedWhy) out.push(para(L.seedWhy, "soft"));
    if (!HOSTED) {
      const pidRow = livePidRow();
      if (!L.liveTop) L.liveTop = el("div");
      if (!L.liveRest) L.liveRest = el("div");
      L.liveTop.replaceChildren(statusEl);
      L.liveRest.replaceChildren(...out);
      if (pidRow.parentNode !== liveBox) {
        liveBox.replaceChildren(L.liveTop, pidRow, L.liveRest);
      }
      return;
    }
    liveBox.replaceChildren(statusEl, ...out);
  }
}
async function newSeed(sig) {
  L.seed = sig;
  if (!sig) { L.seedWhy = ""; return; }
  const j = await liveGet("/api/live/seed");
  if (j.settings_string) await useSeed({ settings_string: j.settings_string, seed: j.seed || "", items: j.items || {}, race: !!j.race });
  L.seedWhy = j.why || (j.race ? "A race seed: its items aren't shown" : "");
}
async function newSave(sig) {
  L.save = sig ? await liveGet("/api/live/save") : null;
  L.saveSig = sig;
}
function follow() {
  const n = L.now;
  if (!L.follow) { L.cut = null; return; }
  if (!n || !n.moving || !S.map || S.map.name !== n.map) {
    if (L.cut !== null && S.cutOn && S.cut === L.cut) { S.cutOn = false; cutShow(); rebuild(); }
    L.cut = null;
  }
  if (!n) return;
  if (n.map !== L.map) {
    L.map = n.map;
    if (S.maps.some(m => m.name === n.map) && !(S.map && S.map.name === n.map) && S.wait !== n.map) openMap(n.map).then(follow);
  }
  if (!S.map || S.map.name !== n.map || !n.moving) return;
  if (S.t.some((x, i) => x !== n.pos[i])) { S.t = n.pos.slice(); touch(); }
  L.cut = n.pos[1] + FLOOR;
  if (!S.cutOn || S.cut !== L.cut) { S.cutOn = true; S.cut = L.cut; cutShow(); rebuild(); }
}
async function poll(first = false) {
  if (!L.on || L.busy) return;
  L.busy = true;
  try {
    const wantProbe = window.LONGSHOT_MOD && !HOSTED && ((typeof document !== "undefined" && document.body && document.body.dataset && document.body.dataset.tab === "settings") || (S.map && L.now) || ($("warpbox") && $("card").style.display !== "none"));
    const j = await liveGet(wantProbe ? "/api/live?probe=1" : "/api/live");
    L.now = j.live ? j : null; L.why = j.why || "";
    if ("target_pid" in j) L.targetPid = j.target_pid;
    if (!HOSTED && !L.off && (first || (!L.gamesLoaded && typeof document !== "undefined" && document.body && document.body.dataset && document.body.dataset.tab === "settings"))) {
      refreshGames();
    }
    if (j.live) {
      const before = S.foundChecks ? S.foundChecks.size : -1;
      if (j.found) S.foundChecks = new Set(j.found);
      if (j.seed !== L.seed) await newSeed(j.seed);
      if (j.save !== L.saveSig) await newSave(j.save);
      if (S.foundChecks && S.foundChecks.size !== before) { rebuild(); if (P.seed) showSeed(); }
    }
    follow();
  } catch (e) {
    L.now = null; L.why = e.message;
    follow();
    if (HOSTED && (first || e instanceof TypeError)) { L.on = false; L.refused = true; }
  } finally { L.busy = false; }
  if (liveKey() !== L.drawn) { showLive(); touch(); }
  warpShow();
}
function drawLink(F) {
  const n = L.now;
  if (!n || !n.moving || !S.map || n.map !== S.map.name) return;
  const p = project(F, n.pos), k = devicePixelRatio;
  if (!p) return;
  l2.strokeStyle = l2.fillStyle = "#39ff88"; l2.lineWidth = 2 * k;
  l2.beginPath(); l2.arc(p[0], p[1], 7 * k, 0, 7); l2.fill();
  if (n.yaw !== null) {
    const a = heading(n) * Math.PI / 180, q = project(F, [n.pos[0] + Math.sin(a) * 2, n.pos[1], n.pos[2] + Math.cos(a) * 2]);
    const d = q ? Math.hypot(q[0] - p[0], q[1] - p[1]) : 0;
    if (d > 1) { l2.beginPath(); l2.moveTo(p[0], p[1]); l2.lineTo(p[0] + (q[0] - p[0]) / d * 22 * k, p[1] + (q[1] - p[1]) / d * 22 * k); l2.stroke(); }
  }
  l2.font = `${13 * k}px system-ui, sans-serif`; l2.fillText("Link", p[0] + 10 * k, p[1] - 8 * k);
}
const W = { running: false, text: "", drawn: "" };
const family = n => (n || "").replace(/_(Child|Adult)$/, "");
function warpWhy() {
  const n = L.now;
  if (HOSTED) return "warping works from the program's own page, not the hosted one";
  if (L.off) return "this program was started with --no-live, so it doesn't look for a running game";
  if (!n) return "no running game is connected";
  if (!n.warp) return "checking whether this game can be warped...";
  if (W.running) return "a warp is running";
  if (!n.warp.ok) return n.warp.why;
  if (!S.map || family(S.map.name) !== family(n.map)) return `the game is in ${n.map}, and this is ${S.map ? S.map.name : "no map"}: a warp works only inside the game's own map`;
  return "";
}
function teleportWhy() {
  const n = L.now;
  if (HOSTED) return "teleporting works from the program's own page, not the hosted one";
  if (L.off) return "this program was started with --no-live, so it doesn't look for a running game";
  if (!S.map) return "no map is open";
  if (!n) return "no running game is connected";
  if (!n.warp) return "checking whether this game can be teleported...";
  if (W.running) return "a warp or teleport is running";
  if (!n.warp.ok) return n.warp.why;
  return "";
}
function teleportShow() {
  const show = !HOSTED && !!window.LONGSHOT_MOD;
  const why = teleportWhy();
  for (const b of document.querySelectorAll(".teleportbtn")) {
    b.disabled = !!why;
    b.title = why || "Sends the running game to the start of this map, with no position";
    b.style.display = show ? "" : "none";
  }
}
function warpShow() {
  teleportShow();
  const box = $("warpbox");
  if (!box) return;
  const why = warpWhy(), key = why + "|" + W.text;
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  const [row, reason, result] = box.children;
  const b = row.children[0];
  b.disabled = !!why; b.title = why;
  reason.textContent = why; result.textContent = W.text;
}
function teleportButton() {
  const t = el("button", { textContent: "Teleport to map", className: "teleportbtn" });
  t.addEventListener("click", teleportAsk);
  return t;
}
function warpBox(pos, kind) {
  const b = el("button", { textContent: "Warp here", className: "warpbtn", title: "Warps at once; the height is taken from the floor under the point" });
  b.addEventListener("click", () => warpAsk(pos));
  const kids = [b, teleportButton()];
  if (kind && String(kind).startsWith("Enemy_")) {
    const sb = el("button", { textContent: "Spawn in game", className: "dt-linkbtn", title: "Spawns " + kind + " at this spot in the running game" });
    sb.addEventListener("click", () => spawnAsk(kind, pos));
    kids.push(sb);
  }
  const box = el("div", { id: "warpbox" }, el("div", { className: "row" }, ...kids), el("div", { className: "soft" }), el("div", { className: "soft" }));
  queueMicrotask(warpShow);
  return box;
}
async function spawnAsk(kind, pos) {
  if (teleportWhy()) { toast(teleportWhy()); return; }
  W.running = true; W.text = "Spawning " + kind + "..."; warpShow();
  try {
    const body = pos ? { kind, pos: [pos[0], pos[1], pos[2]] } : { kind };
    const j = await post("/api/game/spawn", body);
    W.text = "Spawn started (" + kind + "). Waiting for the game..."; warpShow();
    await warpWatch(j.id);
  } catch (e) { W.text = "Not spawned: " + e.message; }
  W.running = false; warpShow(); toast(W.text);
}
window.spawnInGame = spawnAsk;
async function teleportAsk() {
  if (teleportWhy()) return;
  const map = S.map.name;
  W.running = true; W.text = "Asking the program..."; warpShow();
  try {
    const j = await post("/api/teleport", { map });
    W.text = "Teleport started. Waiting for the game...";
    warpShow();
    await warpWatch(j.id);
  } catch (e) { W.text = "Not teleported: " + e.message; }
  W.running = false; warpShow(); toast(W.text);
}
async function warpAsk(pos) {
  if (warpWhy()) return;
  const map = S.map.name;
  W.running = true; W.text = "Asking the program..."; warpShow();
  try {
    const j = await post("/api/warp", { map, x: pos[0], y: pos[1], z: pos[2] });
    W.text = `Warp started to ${two(j.at)}. Waiting for the game...`; warpShow();
    await warpWatch(j.id);
  } catch (e) { W.text = "Not warped: " + e.message; }
  W.running = false; warpShow();
}
async function warpWatch(id) {
  for (let i = 0; i < 200; i++) {
    await new Promise(r => setTimeout(r, 1500));
    const j = await get("/api/warp?id=" + id);
    if (j.state === "running") { W.text = j.line ? `Working: ${j.line}` : "Working..."; warpShow(); continue; }
    const label = j.spawn ? (j.ok ? "Spawned" : "Not spawned") : j.teleport ? (j.ok ? "Teleport" : "Not teleported") : (j.ok ? "Arrived" : "Not arrived");
    W.text = `${label}: ${j.meaning}${j.line ? ` (${j.line})` : ""}`;
    return;
  }
  W.text = "The game action is still running after 5 minutes; the program stopped waiting for it.";
}
$("teleport").addEventListener("click", teleportAsk);
setInterval(poll, 1000);
