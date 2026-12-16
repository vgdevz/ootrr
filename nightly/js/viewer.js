import { h, fill, notice } from "./dom.js";
import { state } from "./store.js";
import { defaults, effective, same, value_label } from "./rules.js";

const PAGE = 300;

export const COLUMNS = ["Location Type", "Location Name", "Item Type", "Item Name"];

export function has_kinds(rows) {
  return rows.length > 0 && rows.every((r) => r.length >= 4);
}

export function by_column(r) {
  return [r[2], r[0], r[3], r[1]];
}

export function aligned(rows) {
  const cells = rows.map(by_column);
  const wide = COLUMNS.map((c, i) => Math.max(c.length, ...cells.map((r) => r[i].length)));
  const line = (r) => r.map((c, i) => (i < 3 ? c.padEnd(wide[i]) : c)).join(" | ");
  return { head: line(COLUMNS), line: (r) => line(by_column(r)) };
}

const COLLATE = new Intl.Collator("en", { sensitivity: "base", numeric: true });

let sort_ids = 0;

export function sort_state() {
  sort_ids += 1;
  return { col: -1, dir: 1, id: sort_ids };
}

export function next_sort(st, col) {
  if (st.col === col) st.dir = -st.dir;
  else {
    st.col = col;
    st.dir = 1;
  }
  return st;
}

export function sort_rows(rows, col, dir) {
  if (col < 0) return rows;
  return rows
    .map((r, i) => [r, i])
    .sort((a, b) => dir * COLLATE.compare(String(a[0][col]), String(b[0][col])) || a[1] - b[1])
    .map((x) => x[0]);
}

function heading(x, i, st, again) {
  const on = st.col === i;
  const mark = on ? (st.dir > 0 ? "▲" : "▼") : "";
  const tag = `${st.id}-${i}`;
  return h(
    "th",
    { scope: "col", "aria-sort": on ? (st.dir > 0 ? "ascending" : "descending") : "none" },
    h("button", { type: "button", class: "sortb", "data-sort": tag, onclick: () => {
      next_sort(st, i);
      again();
      const b = document.querySelector(`[data-sort="${tag}"]`);
      if (b) b.focus();
    } }, x, h("span", { class: "sortm", "aria-hidden": "true" }, mark)),
  );
}

function table(head, rows, st, again) {
  const kinds = head.length === COLUMNS.length && head[0] === COLUMNS[0];
  return h(
    "div",
    { class: "table-wrap" },
    h(
      "table",
      { class: kinds ? "kinds" : null },
      kinds ? h("colgroup", null, COLUMNS.map((_, i) => h("col", { class: `c${i + 1}` }))) : null,
      h("thead", null, h("tr", null, head.map((x, i) => heading(x, i, st, again)))),
      h("tbody", null, rows.map((r) => h("tr", null, r.map((c) => h("td", null, c))))),
    ),
  );
}

function sortable(head, rows) {
  const st = sort_state();
  const box = h("div");
  function draw() {
    fill(box, table(head, sort_rows(rows, st.col, st.dir), st, draw));
  }
  draw();
  return box;
}

function placements(res) {
  const sl = res.spoiler && res.spoiler.available ? res.spoiler.locations || [] : [];
  const kinds = has_kinds(sl);
  const all = kinds ? sl : res.placements || [];
  if (all.length === 0) {
    return notice("info", res.notice || "This seed changes no items. Turn on a shuffle setting if you want items to move.");
  }
  const out = h("div");
  const info = h("p", { class: "muted small" });
  let shown = PAGE;
  let qy = "";
  const st = sort_state();
  const search = h("input", { type: "search", "aria-label": "Search placements", placeholder: "Search locations and items", oninput: () => {
    qy = search.value.trim().toLowerCase();
    shown = PAGE;
    draw();
  } });
  const more = h("button", { type: "button", class: "btn", onclick: () => {
    shown += PAGE;
    draw();
  } }, "Show more");
  function draw() {
    const hits = qy ? all.filter((r) => r.join(" ").toLowerCase().includes(qy)) : all;
    info.textContent = `${hits.length} of ${all.length} placements`;
    more.classList.toggle("hide", hits.length <= shown);
    const cols = kinds ? hits.map(by_column) : hits;
    const rows = sort_rows(cols, st.col, st.dir).slice(0, shown);
    fill(out, table(kinds ? COLUMNS : ["Location", "Item"], rows, st, draw));
  }
  draw();
  return h("div", { class: "stack" }, search, info, out, more);
}

function playthrough(res) {
  const sp = res.spoiler;
  if (!sp || !sp.available) return notice("info", (sp && sp.reason) || "The playthrough is not available for this seed file.");
  const spheres = sp.playthrough || [];
  return h(
    "div",
    { class: "stack" },
    spheres.map((s, i) => h("section", { class: "card" }, h("h3", null, `Step ${i + 1}`), has_kinds(s) ? sortable(COLUMNS, s.map(by_column)) : sortable(["Location", "Item"], s))),
  );
}

function entrances(res) {
  return sortable(["Entrance", "Leads to"], res.entrances);
}

function bosses(res) {
  return sortable(["Boss door", "Leads to"], res.bosses);
}
function grottos(res) {
  return sortable(["Grotto hole", "Leads to"], res.grottos);
}

function used(res) {
  const schema = state.schema;
  const base = effective(schema, defaults(schema));
  const now = res.settings || {};
  const rows = schema.settings.filter((s) => s.id in now && !same(now[s.id], base[s.id])).map((s) => [s.label, value_label(s, now[s.id], now)]);
  if (rows.length === 0) return h("p", { class: "muted" }, "Every setting is at its default.");
  return sortable(["Setting", "Value"], rows);
}

export function viewer(res) {
  const views = [
    ["Placements", () => placements(res)],
    ["Playthrough", () => playthrough(res)],
    ["Settings used", () => used(res)],
  ];
  if (res.bosses && res.bosses.length) views.splice(1, 0, ["Boss Doors", () => bosses(res)]);
  if (res.entrances && res.entrances.length) views.splice(1, 0, ["Entrances", () => entrances(res)]);
  if (res.grottos && res.grottos.length) views.splice(1, 0, ["Grottos", () => grottos(res)]);
  const body = h("div");
  const tabs = h("div", { class: "tabs", role: "tablist" });
  let at = 0;
  function draw() {
    fill(
      tabs,
      views.map(([name], i) =>
        h("button", { type: "button", class: "tab", role: "tab", "aria-selected": i === at ? "true" : "false", onclick: () => {
          at = i;
          draw();
        } }, name),
      ),
    );
    fill(body, views[at][1]());
  }
  draw();
  return h("div", null, tabs, body);
}
