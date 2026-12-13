"use strict";
const D = { on: false, root: "", want: null, key: "", cache: new Map() };

function depKey() { return JSON.stringify(P.body); }
function depGet(ref) {
  const k = depKey();
  if (k !== D.key) { D.key = k; D.cache.clear(); }
  if (!D.cache.has(ref)) {
    const p = post("/api/deps", { ...P.body, ref });
    D.cache.set(ref, p);
    p.catch(() => { if (D.cache.get(ref) === p) D.cache.delete(ref); });
  }
  return D.cache.get(ref);
}

function depHash() {
  if (window.DevTools) {
    if (window.DevTools.currentTab() === "logic") window.DevTools.syncHash(false);
    return;
  }
  if (S.map || D.on) history.replaceState(null, "", hashText());
}
function depTab(on) {
  D.on = on;
  if (window.DevTools) {
    if (on) window.DevTools.openLogic({ sub: "deps" });
    else window.DevTools.switchTab("map");
  }
  if (!on) touch();
  depHash();
}
function depShow(ref) {
  depTab(true);
  depRoot(ref);
}

function depName(l) {
  return l.also ? [l.also, " ", el("span", { className: "soft", textContent: `(${l.label})` })] : [l.label];
}
function depLabel(l) {
  return el("summary", {}, el("span", { className: "dk", textContent: l.kind }), " ", ...depName(l));
}
const depClass = title => /^Needs (one|\d+) of/.test(title) ? "one" : "all";
function depKids(title, items) {
  if (items.length === 1) return depNeed(items[0]);
  return el("div", { className: "dgroup " + depClass(title) }, el("div", { className: "dhead", textContent: title }), el("div", { className: "dkids" }, ...items.map(depNeed)));
}
const depTag = n => n.t === "said" && /^(as (child|adult)|at (daytime|Dampe's time of night|some time of day))$/.test(n.text);
function depAll(items) {
  const tags = items.filter(depTag).map(n => n.text.replace(/^(as|at) /, "") + " only"), rest = items.filter(n => !depTag(n));
  if (!tags.length) return depKids("Needs all of", items);
  const head = tags.join(", ") + ":";
  if (!rest.length) return para(head.slice(0, -1), "soft");
  const inner = rest.length === 1 ? [depNeed(rest[0])] : [el("div", { className: "dgroup all" }, el("div", { className: "dhead", textContent: "Needs all of" }), el("div", { className: "dkids" }, ...rest.map(depNeed)))];
  return el("div", { className: "dgroup all" }, el("div", { className: "dhead", textContent: head }), el("div", { className: "dkids" }, ...inner));
}
function depNeed(n) {
  switch (n.t) {
    case "all": return depAll(n.items);
    case "one": return depKids("Needs one of", n.items);
    case "of": return depKids(`Needs ${n.k} of these (any holder)`, n.items);
    case "via": return el("div", { className: "dgroup" }, el("div", { className: "dhead", textContent: n.label }), el("div", { className: "dkids" }, depNeed(n.need)));
    case "said": return para(n.text, "soft");
    default: return depNode(n);
  }
}
function depNode(l, open) {
  if (l.above) return el("div", { className: "dnode" }, el("span", { className: "dk", textContent: l.kind }), " ", ...depName(l), el("span", { className: "soft", textContent: " (already above)" }));
  const d = el("details", { className: "dnode" }, depLabel(l));
  let state = 0;
  const fill = async () => {
    if (state) return;
    state = 1;
    const body = el("div", { className: "dbody", textContent: "loading..." });
    d.append(body);
    try {
      const n = await depGet(l.r);
      const out = [];
      if (n.note) out.push(para(n.note, "soft"));
      if (n.kind === "check") {
        const c = P.byName.get(n.label), open = button("Open on the map", () => { depTab(false); openCheck(n.label); });
        if (!c || !c.maps.length) { open.disabled = true; open.title = "This check has no actor on any map"; out.push(el("div", { className: "row" }, open, el("span", { className: "soft", textContent: "This check has no actor on any map" }))); }
        else out.push(el("div", { className: "row" }, open));
      }
      out.push(depNeed(n.need));
      body.replaceChildren(...out);
      state = 2;
    } catch (e) { body.replaceChildren(para(e.message, "warn")); state = 0; }
  };
  d.addEventListener("toggle", () => { if (d.open) fill(); });
  if (open) d.open = true;
  return d;
}

function depRoot(ref, changed) {
  D.root = ref;
  depHash();
  const tree = $("deptree");
  if (P.seed && P.seed.race) {
    depGet(ref).then(() => {}, e => tree.replaceChildren(para(e.message, "warn")));
    return;
  }
  const name = ref.startsWith("check:") ? ref.slice(6) : ref;
  const top = [];
  if (changed) {
    const line = para("Settings changed: the tree was rebuilt", "soft");
    tree.addEventListener("click", () => line.remove(), { once: true });
    top.push(line);
  }
  if (ref.startsWith("check:") && P.seed && !P.seedChecks.has(name)) top.push(...notShuffled("soft"));
  tree.replaceChildren(...top, depNode({ r: ref, kind: "check", label: name, also: "", above: false }, true));
}
function depSeed() { if (D.on && D.root) depRoot(D.root, true); }

function depFound() {
  const words = $("depq").value.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) { $("depfound").replaceChildren(); return; }
  const hit = P.checks.filter(c => words.every(w => (c.n + " " + c.area + " " + c.more.join(" ")).toLowerCase().includes(w)));
  $("depfound").replaceChildren(...hit.slice(0, 40).map(c => {
    const d = el("div", {}, el("span", { textContent: c.n }), " ", el("span", { className: "soft", textContent: c.area }));
    d.addEventListener("click", () => { $("depfound").replaceChildren(); depRoot("check:" + c.n); });
    return d;
  }), para(hit.length > 40 ? `and ${hit.length - 40} more` : hit.length ? "" : "no check has that name", "soft"));
}

$("depq").addEventListener("input", depFound);
$("deps").addEventListener("keydown", e => e.stopPropagation());
