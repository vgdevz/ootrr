import { $, h, fill, notice, copy, debounce } from "./dom.js";
import { post } from "./api.js";
import { state, touch, on_change } from "./store.js";
import { defaults, effective, enabled, from_preset, match_preset, changed, with_value, bulk_set, clone, same, dep_text, needs_met } from "./rules.js";
import { make_row, is_wide } from "./controls.js";
import { FIELDS, field_el, gen_line, gen_missing, install_on, page_fields } from "./config.js";
import { build_index, search, grouped } from "./search.js";
import { generate, busy, on_run, render_seed, set_pages, load_seed_file } from "./run.js";
import { panel as plando_panel } from "./plando.js";
import { live, refresh_string } from "./strings.js";
import { register, set_first, on_show, go, show, current_page } from "./nav.js";
import { tip_button, wire_tip, hide as hide_tip } from "./tooltip.js";
import { draw_totals, totals_tip, with_scores } from "./scores.js";
import { ap_page } from "./ap.js";

const TRACKER = "https://br00ty.github.io/ootrr_tracker/";
const DISCORD = "https://discord.gg/jJ5V3NA2GM";
const RELEASES = "https://github.com/ootrando/ootrr/releases";
const WIDE = new Set(["seed", "archipelago"]);
const OUT = "M4.5 2H2v8h8V7.5M7 2h3v3M10 2 5.5 6.5";
const DISCORD_MARK =
  "M20.32 4.37a19.8 19.8 0 0 0-4.89-1.52.07.07 0 0 0-.08.04c-.21.38-.44.87-.61 1.25a18.3 18.3 0 0 0-5.49 0 12.6 12.6 0 0 0-.62-1.25.08.08 0 0 0-.08-.04 19.7 19.7 0 0 0-4.88 1.52.07.07 0 0 0-.03.03C.53 9.05-.32 13.58.1 18.06a.08.08 0 0 0 .03.05 19.9 19.9 0 0 0 5.99 3.03.08.08 0 0 0 .08-.03c.46-.63.87-1.3 1.23-1.99a.08.08 0 0 0-.04-.11 13.1 13.1 0 0 1-1.87-.89.08.08 0 0 1 0-.13l.37-.29a.07.07 0 0 1 .08-.01c3.93 1.79 8.18 1.79 12.06 0a.07.07 0 0 1 .08.01l.37.29a.08.08 0 0 1 0 .13c-.6.35-1.22.65-1.87.89a.08.08 0 0 0-.04.11c.36.7.77 1.36 1.22 1.99a.08.08 0 0 0 .08.03 19.8 19.8 0 0 0 6-3.03.08.08 0 0 0 .03-.06c.5-5.18-.84-9.67-3.55-13.66a.06.06 0 0 0-.03-.03ZM8.02 15.33c-1.18 0-2.16-1.09-2.16-2.42s.96-2.42 2.16-2.42c1.21 0 2.18 1.1 2.16 2.42 0 1.33-.96 2.42-2.16 2.42Zm7.97 0c-1.18 0-2.15-1.09-2.15-2.42s.95-2.42 2.15-2.42c1.21 0 2.18 1.1 2.16 2.42 0 1.33-.95 2.42-2.16 2.42Z";

function tracker_link() {
  const v = (state.info && state.info.version) || "";
  return v.includes("nightly") ? `${TRACKER}nightly/` : TRACKER;
}

function version_text(v) {
  const m = /^(\d+\.\d+\.\d+)-nightly\.\d+(?:\.(\d+))?(\.g[0-9a-f]+)?$/.exec(v);
  if (!m) return `v${v}`;
  if (!m[2]) return `v${m[1]} \u00b7 nightly`;
  return `v${m[1]} \u00b7 nightly ${m[2]}${m[3] ? "+" : ""}`;
}

function version_link(v) {
  return /^\d+\.\d+\.\d+$/.test(v) ? `${RELEASES}/tag/v${v}` : RELEASES;
}

function icon(box, d, filled) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  const look = filled ? { fill: "currentColor" } : { fill: "none", stroke: "currentColor", "stroke-width": "1.6" };
  for (const [k, v] of Object.entries({ viewBox: box, "aria-hidden": "true", ...look })) svg.setAttribute(k, v);
  const p = document.createElementNS(ns, "path");
  p.setAttribute("d", d);
  svg.append(p);
  return svg;
}

function track_section() {
  return section("Tracker", [
    h("p", { class: "msub" }, "Follow this seed in the tracker while you play."),
    h("div", { class: "row" }, h("a", { class: "btn primary", href: tracker_link(), target: "_blank", rel: "noopener" }, "Open the tracker")),
  ]);
}

let pages = [];
let index = [];
let rows = [];
let query = "";
let gen_draw = () => {};

const ctx = {
  set(id, v) {
    state.vals = with_value(state.schema, state.vals, id, v);
    touch();
    sync_rows();
  },
  preview(id, v) {
    draw_totals(top.totals, with_value(state.schema, state.vals, id, v));
  },
  spot,
  goto(id) {
    const to = spot(id);
    if (!to) return;
    hide_tip();
    if (!query.trim() && current_page() === to.page) focus_row(reveal(id));
    else jump(to.page, id, focus_row);
  },
};

const USABLE = "select:not(:disabled), input:not(:disabled), textarea:not(:disabled)";

function spot(id) {
  const p = pages.find((x) => x.sections.some((sec) => sec.ids.includes(id)));
  const s = state.schema.settings.find((x) => x.id === id);
  if (!p || !s) return null;
  const it = p.sections.flatMap((sec) => sec.items || []).find((x) => x.id === id && x.view);
  return { id, page: p.id, name: it ? it.view.label : s.label };
}

function reveal(id) {
  const all = [...document.querySelectorAll(`#main [data-id="${CSS.escape(id)}"]`)];
  const el = all.find((x) => x.querySelector(USABLE)) || all[0];
  if (!el) return null;
  el.scrollIntoView({ block: "center" });
  el.classList.add("flash");
  setTimeout(() => el.classList.remove("flash"), 900);
  return el;
}

function focus_row(el) {
  if (!el) return;
  let f = el.querySelector(USABLE);
  if (!f) {
    el.tabIndex = -1;
    f = el;
  }
  f.focus({ preventScroll: true });
}

function sync_rows() {
  const eff = effective(state.schema, state.vals);
  for (const r of rows) r.sync(eff, enabled(r.s, eff));
}

export function head(title, sub) {
  return h("div", { class: "mhead" }, h("h3", null, title), sub ? h("span", null, sub) : null);
}

export function section(label, kids, full, sub) {
  return h("div", { class: `msec${full ? " full" : ""}` }, h("h4", null, label), sub ? h("p", { class: "msub" }, sub) : null, kids);
}

function settings_secs(p) {
  const by_id = new Map(state.schema.settings.map((s) => [s.id, s]));
  let stubs = 0;
  const secs = p.sections.map((sec) => {
    const items = sec.items || sec.ids.map((id) => ({ id }));
    if (!items.length) return null;
    const ss = sec.ids.map((id) => by_id.get(id)).filter((s) => s && !items.some((it) => it.each && it.id === s.id));
    const kids = items.flatMap((it) => {
      if (it.stub) {
        stubs++;
        return stub_row(it);
      }
      const s = by_id.get(it.id);
      if (!s) return null;
      if (it.each) {
        const rs = s.choices.map((c) => each_row(s, c));
        rows.push(...rs);
        return rs.map((r) => r.el);
      }
      if (it.view) {
        const r = view_row(s, it.view);
        rows.push(r);
        return r.el;
      }
      const r = make_row(state.schema, s, ctx);
      if (it.only) for (const o of r.el.querySelectorAll("select option")) o.disabled = !it.only.includes(o.value);
      rows.push(r);
      return r.el;
    });
    return section(sec.label, kids, ss.some(is_wide), sec.sub);
  });
  return { secs, stubs };
}

function settings_page(p) {
  const { secs, stubs } = settings_secs(p);
  const n = p.sections.reduce((a, s) => a + s.ids.length, 0);
  const sub = `${p.heading} · ${n} setting${n === 1 ? "" : "s"}${stubs ? ` · ${stubs} not supported yet` : ""}`;
  const warn = p.warning ? h("p", { class: "notice warn mwarn" }, p.warning) : null;
  if (!secs.length) return [head(p.label), warn, h("p", { class: "mempty" }, "Nothing here yet.")];
  const bar = p.id === "hints" ? bulk_bar(p) : null;
  return [head(p.label), warn, bar, h("div", { class: "mgrid" }, secs)];
}

function bulk_bar(p) {
  const ids = p.sections.flatMap((s) => s.ids);
  const msg = h("span", { class: "hint" });
  const run = (on) => {
    const r = bulk_set(state.schema, state.vals, ids, on);
    state.vals = r.vals;
    touch();
    sync_rows();
    const by_id = new Map(state.schema.settings.map((s) => [s.id, s]));
    msg.textContent = r.skipped.length ? `Not changed, because another setting blocks it: ${r.skipped.map((id) => by_id.get(id).label).join(", ")}.` : "";
  };
  return h(
    "div",
    { class: "cbar" },
    h("span", null, h("button", { type: "button", class: "btn small", onclick: () => run(true) }, "Select all"), h("button", { type: "button", class: "btn small", onclick: () => run(false) }, "Clear"), msg),
  );
}

function view_row(s, v) {
  const val = (x) => (s.kind === "toggle" ? x === "true" : x);
  if (v.kind === "check") return check_row(s, v, val);
  if (v.kind === "steps") return steps_row(s, v, val);
  if (v.kind === "number") return number_row(s, v);
  if (v.opts.some((o) => o.also)) return also_row(s, v, val);
  const shown = { ...s, label: v.label, tip: v.tip, kind: "choice", choices: v.opts.map((o, i) => ({ id: o.ours || `soh_${i}`, label: o.label })) };
  const vctx = { set: (id, x) => ctx.set(id, typeof x === "string" ? val(x) : x) };
  const r = make_row(state.schema, shown, vctx);
  const opts = r.el.querySelectorAll("select option");
  opts.forEach((o, i) => (o.disabled = !v.opts[i].live));
  if (!v.opts.some((o) => o.needs)) return r;
  const sync = r.sync;
  const why = r.el.querySelector(".why");
  r.sync = (eff, ok) => {
    sync(eff, ok);
    opts.forEach((o, i) => {
      const n = v.opts[i].needs;
      o.disabled = !v.opts[i].live || (n !== "" && !needs_met(n, eff));
    });
    const locked = v.opts.some((o) => o.needs !== "" && !needs_met(o.needs, eff));
    if (v.note && locked && why && why.textContent === "") why.textContent = v.note;
  };
  return r;
}

function also_row(s, v, val) {
  const by_id = (k) => state.schema.settings.find((x) => x.id === k);
  const raw = (k, x) => (by_id(k).kind === "toggle" ? x === "true" : x);
  const pairs = (o) => (o.also ? o.also.split(",").map((p) => p.split("=")) : []);
  const ids = [...new Set(v.opts.flatMap((o) => pairs(o).map(([k]) => k)))];
  const shown = { ...s, label: v.label, tip: v.tip, kind: "choice", choices: v.opts.map((o, i) => ({ id: `pick_${i}`, label: o.label })) };
  const vctx = {
    set: (id, x) => {
      const o = id === s.id && typeof x === "string" && x.startsWith("pick_") ? v.opts[Number(x.slice(5))] : null;
      if (!o) {
        ctx.set(id, x);
        for (const k of ids) ctx.set(k, clone(by_id(k).default));
        return;
      }
      ctx.set(s.id, val(o.ours));
      for (const [k, y] of pairs(o)) ctx.set(k, raw(k, y));
    },
  };
  const r = make_row(state.schema, shown, vctx);
  const opts = r.el.querySelectorAll("select option");
  const dot = r.el.querySelector("button.dot");
  const fits = (o, eff) => same(eff[s.id], val(o.ours)) && pairs(o).every(([k, y]) => same(eff[k], raw(k, y)));
  const sync = r.sync;
  r.sync = (eff, ok) => {
    let i = v.opts.findIndex((o) => o.live && fits(o, eff));
    if (i < 0) i = Math.max(0, v.opts.findIndex((o) => same(eff[s.id], val(o.ours))));
    sync({ ...eff, [s.id]: `pick_${i}` }, ok);
    opts.forEach((o, j) => {
      const n = v.opts[j].needs;
      o.disabled = !v.opts[j].live || (n !== "" && !needs_met(n, eff));
    });
    dot.hidden = !ok || [s.id, ...ids].every((k) => same(eff[k], by_id(k).default));
  };
  return r;
}

function check_row(s, v, val) {
  const [off, on] = [v.opts[0], v.opts[1]];
  const box = h("input", { type: "checkbox", id: `c_${s.id}` });
  box.onchange = () => ctx.set(s.id, val(box.checked ? on.ours : off.ours));
  const why = h("div", { class: "why" });
  const el = h("div", { class: "w", "data-id": s.id }, h("div", { class: "wl" }, h("label", { class: "chk", for: `c_${s.id}` }, box, h("span", null, v.label)), tip_of(v.label, v.tip, s)), why);
  return {
    s,
    el,
    sync(eff, ok) {
      box.checked = same(eff[s.id], val(on.ours));
      const can = ok && (box.checked ? off.live : on.live);
      box.disabled = !can;
      el.classList.toggle("off", !can);
      why.textContent = ok ? "" : `Needs ${dep_text(state.schema, s)}`;
    },
  };
}

function each_row(s, c) {
  const key = `c_${s.id}_${c.id}`;
  const box = h("input", { type: "checkbox", id: key });
  box.onchange = () => {
    const now = effective(state.schema, state.vals)[s.id] || [];
    const want = new Set(box.checked ? [...now, c.id] : now.filter((x) => x !== c.id));
    ctx.set(s.id, s.choices.map((x) => x.id).filter((x) => want.has(x)));
  };
  const why = h("div", { class: "why" });
  const el = h("div", { class: "w", "data-id": s.id }, h("div", { class: "wl" }, h("label", { class: "chk", for: key }, box, h("span", null, c.label)), tip_of(c.label, c.tip)), why);
  return {
    s,
    el,
    sync(eff, ok) {
      box.checked = (eff[s.id] || []).includes(c.id);
      box.disabled = !ok;
      el.classList.toggle("off", !ok);
      why.textContent = ok ? "" : `Needs ${dep_text(state.schema, s)}`;
    },
  };
}

function steps_row(s, v, val) {
  const pts = v.opts.map((o) => ({ n: Number(o.label), v: val(o.ours), live: o.live }));
  const shown = h("span", { class: "val" });
  const range = h("input", { type: "range", id: `c_${s.id}`, min: v.min, max: v.max, step: "1" });
  const nearest = (n) => pts.filter((p) => p.live).reduce((a, p) => (Math.abs(p.n - n) < Math.abs(a.n - n) ? p : a));
  range.addEventListener("input", () => {
    const p = nearest(Number(range.value));
    shown.textContent = String(p.n);
    ctx.preview(s.id, p.v);
  });
  range.addEventListener("change", () => ctx.set(s.id, nearest(Number(range.value)).v));
  let now = pts[0];
  const live = pts.filter((p) => p.live).sort((a, b) => a.n - b.n);
  const less = h("button", { type: "button", class: "btn", "aria-label": `Less ${v.label}` }, "\u2212");
  const more = h("button", { type: "button", class: "btn", "aria-label": `More ${v.label}` }, "+");
  less.onclick = () => {
    const p = [...live].reverse().find((x) => x.n < now.n);
    if (p) ctx.set(s.id, p.v);
  };
  more.onclick = () => {
    const p = live.find((x) => x.n > now.n);
    if (p) ctx.set(s.id, p.v);
  };
  const why = h("div", { class: "why" });
  const el = h("div", { class: "w", "data-id": s.id }, h("div", { class: "wl" }, h("label", { for: `c_${s.id}` }, v.label, ": ", shown), tip_of(v.label, v.tip, s)), h("div", { class: "sl" }, less, range, more), why);
  return {
    s,
    el,
    sync(eff, ok) {
      const p = pts.find((x) => same(x.v, eff[s.id])) || pts[0];
      now = p;
      range.value = String(p.n);
      shown.textContent = String(p.n);
      range.disabled = !ok;
      less.disabled = !ok || !live.some((x) => x.n < p.n);
      more.disabled = !ok || !live.some((x) => x.n > p.n);
      el.classList.toggle("off", !ok);
      why.textContent = ok ? "" : `Needs ${dep_text(state.schema, s)}`;
    },
  };
}

function number_row(s, v) {
  const r = make_row(state.schema, { ...s, label: v.label, tip: v.tip, min: v.min, max: v.max }, ctx, { keep: true });
  if (v.live && !v.needs) return r;
  const sync = r.sync;
  r.sync = (eff, ok) => {
    const met = !v.needs || needs_met(v.needs, eff);
    sync(eff, ok && met);
    if (ok && !met) r.el.querySelector(".why").textContent = "";
    if (v.live) return;
    r.el.querySelectorAll("input, button").forEach((x) => (x.disabled = true));
    r.el.classList.add("off");
  };
  return r;
}

function tip_of(label, tip, s) {
  const content = () => [h("div", { class: "tiptext" }, tip)];
  return tip ? tip_button(label, s ? with_scores(s, content) : content) : null;
}

function stub_row(it) {
  const label = it.stub;
  const tip = tip_of(label, it.tip);
  if (it.kind === "choice") {
    const sel = h("select", { disabled: true, "aria-label": label }, it.choices.map((c, i) => h("option", { value: String(i) }, c)));
    sel.value = String(it.value);
    return h("div", { class: "w off stub" }, h("div", { class: "wl" }, h("label", null, label), tip), sel);
  }
  if (it.kind === "number") {
    const range = h("input", { type: "range", min: it.min, max: it.max, value: it.value, disabled: true, "aria-label": label });
    const sl = h("div", { class: "sl" }, h("button", { type: "button", class: "btn", disabled: true }, "−"), range, h("button", { type: "button", class: "btn", disabled: true }, "+"));
    return h("div", { class: "w off stub" }, h("div", { class: "wl" }, h("label", null, label, ": ", h("span", { class: "val" }, String(it.value))), tip), sl);
  }
  return h("div", { class: "w off stub" }, h("div", { class: "wl" }, h("label", { class: "chk" }, h("input", { type: "checkbox", disabled: true }), h("span", null, label)), tip));
}

function config_page(id, title, sub) {
  const secs = [];
  for (const [label, fs] of page_fields(id)) {
    const kids = fs.map((f) => field_el(f));
    if (label === "Seed") {
      const g = gen_line();
      gen_draw = g.draw;
      kids.push(g.el);
    }
    secs.push(section(label, kids, (id === "cosmetics" && label === "Colors") || (id === "music" && label === "Music by place") || label === "Folders" || label === "Mods"));
  }
  const own = id === "cosmetics" ? pages.find((p) => p.id === "cosmetics") : null;
  if (own) secs.push(...settings_secs(own).secs.filter(Boolean));
  return [head(title), h("div", { class: "mgrid" }, secs)];
}

function plando_page() {
  const p = plando_panel();
  p.open = true;
  return [head("Plandomizer"), p];
}

function results() {
  const hits = search(index, query);
  if (!hits.length) return [head("No results"), h("p", { class: "mempty" }, `Nothing matches “${query}”. Try fewer words, or a setting's name.`)];
  const groups = grouped(hits);
  const secs = groups.map((xs) => {
    const p = xs[0].page;
    const crumb = h("button", { type: "button", class: "crumb", onclick: () => jump(p.id, xs[0].id) }, p.label);
    const kids = xs.map((x) => {
      const note = [x.section, x.note].filter(Boolean).join(" · ");
      if (x.kind === "field") {
        const el = field_el(x.f, x.terms);
        el.append(h("div", { class: "hitnote" }, note));
        return el;
      }
      if (x.kind === "stub") {
        const el = stub_row(x.it);
        el.append(h("div", { class: "hitnote" }, note));
        return el;
      }
      if (x.view) {
        const r = view_row(x.s, x.view);
        r.el.append(h("div", { class: "hitnote" }, note));
        rows.push(r);
        return r.el;
      }
      const r = make_row(state.schema, x.s, ctx, { keep: true, terms: x.terms, note });
      rows.push(r);
      return r.el;
    });
    return h("div", { class: `msec${xs.some((x) => x.s && is_wide(x.s)) ? " full" : ""}` }, h("h4", null, `${p.heading} › `, crumb), kids);
  });
  return [head(`${hits.length} result${hits.length === 1 ? "" : "s"}`, `for “${query}” across ${groups.length} page${groups.length === 1 ? "" : "s"}`), h("div", { class: "mgrid" }, secs)];
}

function jump(page, id, then) {
  const land = () => {
    const el = reveal(id);
    if (then) then(el);
  };
  const same_page = current_page() === page;
  set_query("");
  if (!same_page) window.addEventListener("hashchange", land, { once: true });
  go(page);
  if (same_page) land();
}

function screen(fn) {
  return () => {
    rows = [];
    gen_draw = () => {};
    const kids = query.trim() ? results() : fn();
    sync_rows();
    return kids;
  };
}

function set_query(v) {
  query = v;
  const f = $("#find");
  if (f && f.value !== v) f.value = v;
}

function nav_items() {
  const out = [{ heading: "Configuration", id: "config", label: "Configuration" }];
  for (const p of pages) {
    if (p.id === "cosmetics") continue;
    out.push({ heading: p.heading, id: p.id, label: p.label });
    if (p.id === "excluded") out.push({ heading: p.heading, id: "plando", label: "Plandomizer" });
    if (p.id === "hints") out.push({ heading: p.heading, id: "cosmetics", label: "Cosmetics" }, { heading: p.heading, id: "music", label: "Music" });
  }
  if (!out.some((x) => x.id === "cosmetics")) out.push({ heading: "Gameplay", id: "cosmetics", label: "Cosmetics" }, { heading: "Gameplay", id: "music", label: "Music" });
  if (!out.some((x) => x.id === "plando")) out.push({ heading: "Randomizer", id: "plando", label: "Plandomizer" });
  out.push({ heading: "Mods", id: "mods", label: "Mods" });
  return out;
}

function draw_nav() {
  const box = $("#side .mnav");
  const counts = query.trim() ? search(index, query).reduce((m, x) => m.set(x.page.id, (m.get(x.page.id) || 0) + 1), new Map()) : null;
  const now = current_page();
  const kids = [];
  let last = "";
  for (const it of nav_items()) {
    if (it.heading !== last) {
      kids.push(h("div", { class: "mcat" }, it.heading));
      last = it.heading;
    }
    const n = counts ? counts.get(it.id) || 0 : null;
    kids.push(
      h(
        "button",
        { type: "button", class: `mpage${counts && !n ? " dim" : ""}`, "aria-current": !counts && it.id === now ? "page" : null, onclick: () => {
          set_query("");
          go(it.id);
        } },
        it.label,
        counts ? h("span", { class: `n${n ? " hit" : ""}` }, String(n)) : null,
      ),
    );
  }
  fill(box, kids);
}

function search_icon() {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [k, v] of Object.entries({ viewBox: "0 0 14 14", fill: "none", stroke: "currentColor", "stroke-width": "2", "aria-hidden": "true" })) svg.setAttribute(k, v);
  const c = document.createElementNS(ns, "circle");
  c.setAttribute("cx", "6");
  c.setAttribute("cy", "6");
  c.setAttribute("r", "4.5");
  const p = document.createElementNS(ns, "path");
  p.setAttribute("d", "M9.5 9.5 13 13");
  svg.append(c, p);
  return svg;
}

function sidebar() {
  const find = h("input", { type: "search", id: "find", placeholder: "Search settings   /", "aria-label": "Search settings", autocomplete: "off", spellcheck: "false" });
  const later = debounce(() => show(), 120);
  find.addEventListener("input", () => {
    query = find.value;
    later();
  });
  find.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && find.value) {
      set_query("");
      show();
    }
  });
  const reset = h("button", { type: "button", class: "btn small", id: "reset-all", title: "Put every randomizer setting back to its default" }, "Reset all");
  reset.onclick = () => {
    state.vals = clone(defaults(state.schema));
    touch();
    show();
  };
  fill(
    $("#side"),
    h("div", { class: "msearch" }, h("div", { class: "mfind" }, search_icon(), find)),
    h("nav", { class: "mnav", "aria-label": "Settings pages" }),
    h("div", { class: "mfoot" }, reset),
  );
  document.addEventListener("keydown", (e) => {
    const t = document.activeElement && document.activeElement.tagName;
    if (e.key === "/" && !/^(INPUT|TEXTAREA|SELECT)$/.test(t)) {
      e.preventDefault();
      find.focus();
    }
  });
}

let top = {};
let last_settings = "config";

function to_tab(id) {
  set_query("");
  go(id);
}

function tabs() {
  const tab = (id, label) => h("button", { type: "button", class: "mtab", "data-tab": id, onclick: () => to_tab(id === "settings" ? last_settings : id) }, label);
  const dot = h("span", { class: "mdot", hidden: true, title: "A seed is ready" });
  const seed = tab("seed", "Seed");
  seed.append(dot);
  const nav = h(
    "nav",
    { class: "mtabs", "aria-label": "Sections" },
    tab("settings", "Settings"),
    seed,
    tab("archipelago", "Archipelago"),
    h("a", { class: "mtab", href: tracker_link(), target: "_blank", rel: "noopener" }, "Tracker", icon("0 0 12 12", OUT, false)),
    h("a", { class: "mtab", href: "https://github.com/ootrando/ootrr", target: "_blank", rel: "noopener" }, "Source", icon("0 0 12 12", OUT, false)),
  );
  return { nav, dot };
}

function draw_tabs() {
  const id = current_page();
  if (!WIDE.has(id)) last_settings = id;
  const on = WIDE.has(id) ? id : "settings";
  for (const b of document.querySelectorAll(".mtab[data-tab]")) b.setAttribute("aria-current", b.dataset.tab === on ? "page" : "false");
  top.dot.hidden = !state.result || busy();
  const app = $(".app");
  if (app) app.classList.toggle("wide", WIDE.has(id));
}

function topbar() {
  const schema = state.schema;
  const preset = h("select", { id: "m_preset" });
  preset.addEventListener("change", () => {
    const p = schema.presets.find((x) => x.id === preset.value);
    if (!p) return;
    state.vals = from_preset(schema, p);
    touch();
    show();
  });
  const changed_n = h("span", { class: "mchanged" });
  const totals = wire_tip(h("button", { type: "button", class: "scores mscores", hidden: true }), totals_tip);
  const str = h("input", { type: "text", id: "m_string", readonly: true, "aria-label": "Settings string", spellcheck: "false" });
  const copy_btn = h("button", { type: "button", class: "btn", onclick: () => live.text && copy(live.text) }, "Copy");
  const imp_btn = h("button", { type: "button", class: "btn", "aria-expanded": "false" }, "Import");
  const gen = h("button", { type: "button", class: "btn primary", id: "m_generate" }, "Generate");
  gen.onclick = () => {
    to_tab("seed");
    generate();
  };

  const ta = h("textarea", { rows: "2", placeholder: "Paste a settings string here", "aria-label": "Settings string to import", spellcheck: "false" });
  const imp_out = h("div", { "aria-live": "polite" });
  const load = h("button", { type: "button", class: "btn primary" }, "Load settings");
  // A seed file (.ootrr) opens on the Seed page, where it can be built again.
  const seed_pick = h("input", { type: "file", accept: ".ootrr,.json,application/json", class: "hide" });
  const seed_btn = h("button", { type: "button", class: "btn", onclick: () => seed_pick.click() }, "Open a seed file");
  seed_pick.onchange = async () => {
    const f = seed_pick.files && seed_pick.files[0];
    seed_pick.value = "";
    if (!f) return;
    const err = await load_seed_file(f);
    if (err) return fill(imp_out, notice("error", err));
    fill(imp_out);
    toggle_import(false);
    go("seed");
    show();
  };
  const bar = h("div", { class: "importbar", hidden: true }, ta, h("div", { class: "row" }, load, seed_btn, seed_pick, h("button", { type: "button", class: "btn", onclick: () => toggle_import(false) }, "Close")), imp_out);
  function toggle_import(open) {
    bar.hidden = !open;
    imp_btn.setAttribute("aria-expanded", String(open));
    if (open) ta.focus();
  }
  imp_btn.onclick = () => toggle_import(bar.hidden);
  load.onclick = async () => {
    const t = ta.value.trim();
    if (!t) return fill(imp_out, notice("warn", "Paste a settings string first."));
    try {
      const r = await post("/api/settings/decode", { settings_string: t });
      state.vals = r.settings;
      touch();
      ta.value = "";
      fill(imp_out, notice("ok", "Settings loaded."), r.warnings.length ? notice("warn", r.warnings.join(" ")) : null);
      show();
    } catch (e) {
      fill(imp_out, notice("error", e.message));
    }
  };

  const v = (state.info && state.info.version) || "";
  const ver = v ? h("a", { class: "mver", href: version_link(v), target: "_blank", rel: "noopener", title: `OOTRR ${v}. Open the release notes.` }, version_text(v)) : null;
  const t = tabs();
  const discord = h("a", { class: "btn", href: DISCORD, target: "_blank", rel: "noopener", title: "Talk, report bugs and share seeds", "aria-label": "Join the Discord" }, icon("0 0 24 24", DISCORD_MARK, true), h("span", null, "Join the Discord"));
  const box = $("#topbar");
  $(".mbrand", box).after(...[ver].filter(Boolean));
  box.append(t.nav, h("span", { class: "msp" }), h("div", { class: "mact" }, discord, gen));
  const tools = h(
    "div",
    { class: "mtools" },
    h("label", { class: "mfield", for: "m_preset" }, "Preset", preset),
    h("span", { id: "theme-slot" }),
    changed_n,
    totals,
    h("div", { class: "mstring" }, str, copy_btn, imp_btn),
  );
  box.after(tools);
  tools.after(bar);
  top = { preset, changed_n, totals, str, copy_btn, gen, dot: t.dot };
}

const refresh_str = debounce(async () => {
  await refresh_string();
  top.str.value = live.text || live.error;
  top.copy_btn.disabled = !live.text;
}, 200);

function draw_top() {
  const schema = state.schema;
  const now = match_preset(schema, state.vals);
  fill(
    top.preset,
    h("option", { value: "" }, "Custom"),
    schema.presets.map((p) => {
      const ok = p.supported !== false;
      return h("option", { value: p.id, disabled: !ok, title: ok ? p.tip : `Not available yet in this build: ${(p.unsupported || []).join(", ")}` }, p.name);
    }),
  );
  top.preset.value = now || "";
  const n = changed(schema, state.vals).length;
  top.changed_n.textContent = n ? `${n} changed` : "All defaults";
  draw_totals(top.totals);
  const reset = $("#reset-all");
  if (reset) reset.disabled = n === 0;
  const miss = gen_missing();
  top.gen.disabled = Boolean(miss) || busy();
  top.gen.title = miss ? `Fill in ${miss} on the Configuration page first.` : busy() ? "Generating" : install_on() ? "Generate a seed and build it into the install folder" : "Generate a seed and download the mod as a zip";
  refresh_str();
  gen_draw();
}

export function start_menu() {
  pages = state.schema.menu || [];
  index = build_index(state.schema, pages, FIELDS);
  set_pages(pages);
  topbar();
  sidebar();
  register("config", screen(() => config_page("config", "Configuration", "Where you play, the game, and the seed")));
  register("cosmetics", screen(() => config_page("cosmetics", "Cosmetics", "Changes the mod you build, never the seed")));
  register("music", screen(() => config_page("music", "Music", "Music and sound of the mod you build, never the seed")));
  register("mods", screen(() => {
    const [top, grid] = config_page("mods", "Mods", "Merge the seed with the other mods you play with");
    return [top, h("p", { class: "notice warn mwarn" }, "Experimental. Merging the seed with other mods is new and only partly tested in the game. If a merged seed misbehaves, build it again with no mods folder and report it on the Discord."), grid];
  }));
  register("seed", screen(() => [head("Seed", state.result ? `Seed ${state.result.seed}` : ""), ...render_seed(show, state.result ? track_section() : null)]));
  register("plando", screen(plando_page));
  register("archipelago", screen(() => [head("Archipelago", "Play your seed in a multiworld with other games"), ...ap_page()]));
  for (const p of pages) if (p.id !== "cosmetics") register(p.id, screen(() => settings_page(p)));
  set_first("config");
  on_show(() => {
    draw_nav();
    draw_top();
    draw_tabs();
  });
  on_change(() => draw_top());
  on_run(() => {
    draw_top();
    draw_nav();
    draw_tabs();
    if (current_page() === "seed" && !query.trim()) show();
  });
}
