"use strict";
const UNDO = { steps: [], busy: false };
const UNDO_API = {
  placement: { list: "/api/placements", edit: "/api/placements/edit", noun: "enemy", rows: j => j.placements.map(r => [r.id, r]) },
  gate: { list: "/api/gates", edit: "/api/gates/edit", noun: "gate", rows: j => Object.entries(j.gates) },
};
const undoCopy = v => (v === null || v === undefined ? null : JSON.parse(JSON.stringify(v)));
const undoBase = n => (n || "").replace(/_(Adult|Child).*$/, "");
const undoLabel = n => (n === 1 ? "1 edit" : `${n} edits`);
const undoMapName = () => (typeof EM !== "undefined" && EM && EM.name) || (typeof S !== "undefined" && S && S.map && S.map.name) || "";
const undoOnlyGates = step => !!step && !step.batch && Array.isArray(step.recs) && step.recs.length > 0 && step.recs.every(r => r && r.kind === "gate");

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

function undoMsg(text, bad) {
  if (typeof EM !== "undefined" && EM.open) {
    if (typeof emSay === "function" && (typeof $ !== "function" || $("em-place"))) emSay(text, bad);
    else EM.said = text ? { text, bad: !!bad } : null;
    return;
  }
  if (typeof GED !== "undefined") GED.msg = text;
  if (typeof SV !== "undefined" && SV.open) {
    if (typeof svSay === "function") svSay(text, bad);
    else SV.said = text ? { text, bad: !!bad } : null;
  }
}

function undoFinish() {
  if (typeof EM !== "undefined" && EM.open) {
    if (typeof emShow === "function") emShow();
    if (typeof emInfo === "function") emInfo();
  }
  if (typeof gedRefresh === "function") gedRefresh();
  if (typeof touch === "function") touch();
}

function undoSync(r, j) {
  if (r.kind === "placement") {
    const mapName = undoMapName();
    if (typeof EM !== "undefined" && mapName && undoBase(mapName) === r.map) {
      if (r.before === null) EM.baseRows = EM.baseRows.filter(x => x.id !== r.id);
      else {
        const row = emRec(j.record), at = EM.baseRows.findIndex(x => x.id === r.id);
        if (at >= 0) { EM.baseRows[at] = { ...EM.baseRows[at], ...row }; for (const k of ["gate", "behavior", "always"]) if (!(k in row)) delete EM.baseRows[at][k]; } else EM.baseRows.push(row);
      }
      emSyncRows();
    }
    return;
  }
  if (typeof gedSync === "function") gedSync(r, j);
  if (typeof gedRefresh === "function") gedRefresh();
}

async function undoRun() {
  if (UNDO.busy) return;
  if (!UNDO.steps.length) { undoMsg("Nothing to undo."); undoFinish(); return; }
  const step = UNDO.steps[UNDO.steps.length - 1];
  const emOpen = typeof EM !== "undefined" && !!EM.open;
  if (!emOpen && !undoOnlyGates(step)) {
    undoMsg(`Not undone: "${step.label}" changes enemy placements. Open Enemies to undo it.`, true);
    undoFinish();
    return;
  }
  UNDO.busy = true;
  const todo = step.recs.slice().reverse();
  let done = 0;
  if (step.batch) {
    try {
      await undoBatchRun(step);
      UNDO.steps.pop();
      undoMsg(`Undone: ${step.label}.`);
    } catch (e) {
      undoMsg(`Not undone, nothing was changed: ${e.message}. The edit stays in the list.`, true);
    }
    UNDO.busy = false; undoFinish();
    return;
  }
  try {
    const seen = await undoRead(todo), why = undoCheck(todo, seen);
    if (why) {
      undoMsg(`Not undone, nothing was changed: ${why}. The edit stays in the list.`, true);
      UNDO.busy = false; undoFinish();
      return;
    }
    for (const r of todo) {
      const j = await post(UNDO_API[r.kind].edit, undoBody(r, seen));
      done++;
      seen[r.kind + "|" + r.map].ver = j.version;
      seen[r.kind + "|" + r.map].revs[r.id] = j.rev;
      undoSync(r, j);
    }
    UNDO.steps.pop();
    undoMsg(`Undone: ${step.label}.`);
  } catch (e) {
    if (done) {
      step.recs = todo.slice(done).reverse();
      undoMsg(`Only part of "${step.label}" was undone (${done} of ${todo.length} records): ${e.message}`, true);
    } else {
      undoMsg(`Not undone, nothing was changed: ${e.message}`, true);
    }
  }
  UNDO.busy = false; undoFinish();
}

window.addEventListener("keydown", e => {
  if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || (e.key || "").toLowerCase() !== "z") return;
  const t = e.target || {};
  if (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName || "") || t.isContentEditable) return;
  const ged = typeof GED !== "undefined" ? GED : null;
  const emOpen = typeof EM !== "undefined" && !!EM.open;
  const emBusy = typeof EM !== "undefined" && !!EM.busy;
  if (!(emOpen || (typeof gedActive === "function" && gedActive())) || UNDO.busy || emBusy || (typeof MV !== "undefined" && MV.drag) || (typeof emAim !== "undefined" && emAim) || (ged && (ged.busy || ged.drag || ged.nw))) return;
  e.preventDefault();
  if (ged && (ged.add || ged.mg) && typeof gedCancelTools === "function") gedCancelTools();
  undoRun();
});
