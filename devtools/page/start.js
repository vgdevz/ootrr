"use strict";
function applyLongshotGate(on) {
  window.LONGSHOT_MOD = !!on;
  for (const id of ["em-btn", "gs-btn", "sv-btn"]) {
    const node = $(id);
    if (node) node.style.display = window.LONGSHOT_MOD ? "" : "none";
  }
  if (window.EditorModes && typeof window.EditorModes.refresh === "function") {
    window.EditorModes.refresh();
  }
  for (const studio of [window.RecolorStudio, window.ScaleStudio]) {
    if (studio && typeof studio.gateChanged === "function") studio.gateChanged();
  }
}
async function begin() {
  const info = await get("/api/info");
  applyLongshotGate(info.longshot_mod);
  showGame(info);
  if (!HOSTED) { L.on = info.live; L.off = !info.live; }
  showLive();
  teleportShow();
  if (!info.open) { if (!new URLSearchParams(location.hash.slice(1)).has("ltab")) ltabShow("settings"); for (const k of ["maps", "dfilters", "mods"]) $(k).textContent = "no game is open"; $("source").textContent = `OOTRR ${info.commit || "(commit not known)"}`; status(); return; }
  if (!await loadMaps()) return;
  const j = await get("/api/search");
  P.checks = j.checks; P.byName = new Map(j.checks.map(c => [c.n, c]));
  await useSeed(P.body);
  const h = readHash(), name = S.check;
  if (h.map) await openMap(h.map, h.view);
  if (name) { S.check = name; await openCheck(name); }
  if (D.want !== null) { depTab(true); if (D.want) depRoot(D.want); D.want = null; }
}
(async () => {
  readHash(); showFilters(); modeShow(); requestAnimationFrame(loop);
  try { await begin(); } catch (e) { fail(e.message); }
})();
