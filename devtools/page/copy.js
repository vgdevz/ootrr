"use strict";
const CP = { sending: false };
const CP_SWAP = { Child: "Adult", Adult: "Child" };


function cpTarget() {
  const rows = mvRows(), me = S.map ? S.maps.find(m => m.name === S.map.name) : null;
  if (!rows.length || rows.some(mvReadOnly) || !me || (me.age !== "child" && me.age !== "adult")) return null;
  const to = me.name.replace(/_(Child|Adult)/, (_, a) => "_" + CP_SWAP[a]);
  if (to === me.name || !S.maps.some(m => m.name === to)) return null;
  if (rows.some(r => r.age !== me.age)) return null;
  return { to, age: me.age === "child" ? "adult" : "child" };
}

function cpButtons(box) {
  const t = cpTarget(); if (!t) return;
  const b = el("button", { id: "cp-copy", textContent: `Copy to ${t.age}`, title: `Put a separate copy of the selected enemies on ${t.to} at the same spot, held the way its kind is: on the ground, 3 units above it for fliers, 1 for water kinds, or on the same wall or ceiling.` });
  b.addEventListener("click", cpRun);
  box.append(el("div", {}, b));
}

async function cpRun() {
  const t = cpTarget();
  if (!t || EM.busy || UNDO.busy || MV.drag || CP.sending) return;
  const rows = mvRows();
  if (!rows.length || rows.some(mvReadOnly)) return;
  const name = S.map.name, base = undoBase(name);
  const label = rows.length === 1 ? `copied ${rows[0].kind} to ${t.age}` : `copied ${rows.length} enemies to ${t.age}`;
  CP.sending = true; EM.busy = true; emSay(`Copying to ${t.age}...`);
  const entries = [];
  let bad = "";
  try {
    const made = [];
    for (const r of rows) {
      try { made.push((await post("/api/enemies/copy-age", { map: name, id: r.id })).record); }
      catch (e) { throw new Error(`${r.kind} at ${r.pos.map(v => v.toFixed(1)).join(", ")} was not copied: ${e.message}`); }
    }
    let ver = (await get("/api/placements?map=" + encodeURIComponent(base))).version;
    for (const rec of made) {
      const j = await post("/api/placements/edit", { op: "add", version: ver, record: rec });
      ver = j.version;
      entries.push({ kind: "placement", map: base, id: j.record.id, before: null, after: j.record, rev: j.rev });
    }
  } catch (e) { bad = e.message; }
  if (entries.length) undoPush(label, entries);
  CP.sending = false; EM.busy = false;
  if (bad) emSay(entries.length ? `Only ${entries.length} of ${rows.length} were copied (Ctrl+Z removes them): ${bad}` : `Nothing was copied: ${bad}`, true);
  else emSay(`Copied ${entries.length} to ${t.to}. Open it to see ${entries.length === 1 ? "it" : "them"}; Ctrl+Z removes ${entries.length === 1 ? "it" : "them"}.`);
  emShow(); mvRefresh();
}
