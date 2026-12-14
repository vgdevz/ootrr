"use strict";
const UNDO = { steps: [], busy: false };
const UNDO_API = {
  placement: { list: "/api/placements", edit: "/api/placements/edit", noun: "enemy", rows: j => j.placements.map(r => [r.id, r]) },
  gate: { list: "/api/gates", edit: "/api/gates/edit", noun: "gate", rows: j => Object.entries(j.gates) },
};
const undoCopy = v => (v === null || v === undefined ? null : JSON.parse(JSON.stringify(v)));
const undoBase = n => n.replace(/_(Adult|Child).*$/, "");
const undoLabel = n => (n === 1 ? "1 edit" : `${n} edits`);

function undoPush(label, recs) {
  if (!recs.length) return;
  UNDO.steps.push({ label, recs: recs.map(r => ({ kind: r.kind, map: r.map, id: r.id, before: undoCopy(r.before), after: undoCopy(r.after), rev: r.rev === undefined ? null : r.rev, at: r.at === undefined ? null : r.at, raw: r.raw === undefined ? null : r.raw })) });
}

function undoBatch(label, map, done) {
  UNDO.steps.push({ label, recs: [], batch: { map, deleted: done.deleted.map(g => ({ id: g.id, index: g.index, text: g.text })), added: done.added.map(a => ({ id: a.id, rev: a.rev })) } });
}

async function undoBatchRun(step) {
  const b = step.batch, cur = await get("/api/placements?map=" + encodeURIComponent(b.map)), ids = new Set(cur.placements.map(r => r.id));
  let why = "";
  for (const a of b.added) {
    if (!ids.has(a.id)) why = why || `enemy ${a.id} was deleted since then`;
    else if (cur.revs[a.id] !== a.rev) why = why || `enemy ${a.id} was changed since then`;
  }
  const again = new Set(b.added.map(a => a.id));
  for (const g of b.deleted) if (ids.has(g.id) && !again.has(g.id)) why = why || `enemy ${g.id} was added again since then`;
  if (why) throw new Error(why);
  const ops = b.added.map(a => ({ op: "delete", id: a.id, rev: a.rev })).concat(b.deleted.slice().reverse().map(g => ({ op: "add", index: g.index, raw: g.text })));
  await post("/api/placements/edit", { op: "batch", version: cur.version, ops });
  try { await mvReload(); } catch (e) { EM.baseRows = []; emSyncRows(); }
}

async function undoRead(recs) {
  const seen = {};
  for (const r of recs) {
    const key = r.kind + "|" + r.map;
    if (seen[key]) continue;
    const api = UNDO_API[r.kind], j = await get(api.list + "?map=" + encodeURIComponent(r.map));
    seen[key] = { ver: j.version, revs: j.revs || {}, ids: new Set(api.rows(j).map(x => x[0])) };
  }
  return seen;
}

function undoCheck(recs, seen) {
  const done = new Set();
  for (const r of recs) {
    const k = r.kind + "|" + r.map + "|" + r.id;
    if (done.has(k)) continue;
    done.add(k);
    const s = seen[r.kind + "|" + r.map], noun = UNDO_API[r.kind].noun;
    if (r.after === null) {
      if (s.ids.has(r.id)) return `${noun} ${r.id} was added again since you deleted it`;
    } else if (!s.ids.has(r.id)) {
      return `${noun} ${r.id} was deleted since you edited it`;
    } else if (s.revs[r.id] !== r.rev) {
      return `${noun} ${r.id} was changed since you edited it`;
    }
  }
  return "";
}

function undoBody(r, seen) {
  const s = seen[r.kind + "|" + r.map], version = s.ver;
  if (r.before === null) return { op: "delete", id: r.id, version, rev: s.revs[r.id] };
  if (r.after === null) {
    const b = { op: "add", version, record: undoCopy(r.before) };
    if (r.kind === "gate") b.id = r.id;
    if (r.at !== null) b.index = r.at;
    if (r.raw !== null) b.raw = r.raw;
    return b;
  }
  const unset = Object.keys(r.after).filter(k => !(k in r.before) && k !== "id");
  return { op: "update", id: r.id, version, rev: s.revs[r.id], record: undoCopy(r.before), unset };
}

function undoSync(r, j) {
  if (r.kind === "placement") {
    if (EM.name && undoBase(EM.name) === r.map) {
      if (r.before === null) EM.baseRows = EM.baseRows.filter(x => x.id !== r.id);
      else {
        const row = emRec(j.record), at = EM.baseRows.findIndex(x => x.id === r.id);
        if (at >= 0) { EM.baseRows[at] = { ...EM.baseRows[at], ...row }; for (const k of ["gate", "behavior"]) if (!(k in row)) delete EM.baseRows[at][k]; } else EM.baseRows.push(row);
      }
      emSyncRows();
    }
    return;
  }
  gedSync(r, j);
}

async function undoRun() {
  if (UNDO.busy) return;
  if (!UNDO.steps.length) { emSay("Nothing to undo."); return; }
  UNDO.busy = true;
  const step = UNDO.steps[UNDO.steps.length - 1], todo = step.recs.slice().reverse();
  let done = 0;
  if (step.batch) {
    try {
      await undoBatchRun(step);
      UNDO.steps.pop();
      emSay(`Undone: ${step.label}.`);
    } catch (e) {
      emSay(`Not undone, nothing was changed: ${e.message}. The edit stays in the list.`, true);
    }
    UNDO.busy = false; emShow(); emInfo(); touch();
    return;
  }
  try {
    const seen = await undoRead(todo), why = undoCheck(todo, seen);
    if (why) { emSay(`Not undone, nothing was changed: ${why}. The edit stays in the list.`, true); UNDO.busy = false; return; }
    for (const r of todo) {
      const j = await post(UNDO_API[r.kind].edit, undoBody(r, seen));
      done++;
      seen[r.kind + "|" + r.map].ver = j.version;
      seen[r.kind + "|" + r.map].revs[r.id] = j.rev;
      undoSync(r, j);
    }
    UNDO.steps.pop();
    emSay(`Undone: ${step.label}.`);
  } catch (e) {
    if (done) {
      step.recs = todo.slice(done).reverse();
      emSay(`Only part of "${step.label}" was undone (${done} of ${todo.length} records): ${e.message}`, true);
    } else {
      emSay(`Not undone, nothing was changed: ${e.message}`, true);
    }
  }
  UNDO.busy = false; emShow(); emInfo(); touch();
}

window.addEventListener("keydown", e => {
  if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || (e.key || "").toLowerCase() !== "z") return;
  const t = e.target || {};
  if (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName || "") || t.isContentEditable) return;
  if (!EM.open || GED.busy || GED.drag || EM.busy) return;
  e.preventDefault();
  undoRun();
});
