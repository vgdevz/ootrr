import { h, fill } from "./dom.js";
import { effective, holds } from "./rules.js";
import { post } from "./api.js";
import { state } from "./store.js";
import { show as show_tip, leave as leave_tip, redraw as redraw_tip } from "./tooltip.js";

export function choice_open(c, vals) {
  return !c.needs || c.needs.some((alt) => alt.every((d) => holds(d, vals)));
}

export function count_text(counts) {
  const n = Array.isArray(counts) ? counts : [];
  if (n.length === 0) return "";
  if (n.length === 1) return ` (${n[0]})`;
  if (n.length === 2) return ` (${n[0]} or ${n[1]})`;
  return ` (${n.slice(0, -1).join(", ")}, or ${n[n.length - 1]})`;
}

export const PLACES = "progression_places";
let reply = null;
let asked = "";
let turn = 0;
let timer = 0;
let painter = null;

function ask_places(open) {
  const body = { settings: effective(state.schema, state.vals), plando: state.plando };
  const key = JSON.stringify(body);
  if (key === asked) return;
  asked = key;
  const mine = ++turn;
  clearTimeout(timer);
  if (reply && reply.key === key) return;
  timer = setTimeout(async () => {
    if (!painter.el.isConnected) {
      asked = "";
      return;
    }
    try {
      const r = await post("/api/settings/places", body);
      if (mine !== turn) return;
      reply = { key, open, boxes: new Map(r.boxes.map((x) => [x.id, x])), warning: r.warning };
      painter.paint();
    } catch {
      if (mine !== turn) return;
      asked = "";
      reply = null;
      painter.paint();
    }
  }, 250);
}

export function places(s, ctx) {
  const seats = [];
  const warn = h("span", { class: "pwarn", "aria-live": "polite" });
  let open = new Set();
  const view = (c) => {
    const shut = !open.has(c.id);
    const got = reply && reply.open.has(c.id) !== shut ? reply.boxes.get(c.id) : null;
    const to = shut && got && got.goto ? ctx.spot(got.goto) : null;
    return { shut, got, to, text: (got && got.tip) || (shut && c.why) || c.tip || "" };
  };
  const content = (c, tap, was) => () => {
    const x = was || view(c);
    return [
      h("div", { class: "tiptext paras" }, x.text.split(/\n{2,}/).map((p) => h("p", null, p))),
      tap && x.to ? h("button", { type: "button", class: "btn small", onclick: () => ctx.goto(x.to.id) }, `Go to ${x.to.name}`) : null,
    ];
  };
  const wire = (c, el, b, text) => {
    const num = h("span", { class: "num" });
    let via = "";
    text.append(num);
    el.addEventListener("pointerenter", (e) => {
      if (e.pointerType !== "touch") show_tip(el, content(c));
    });
    el.addEventListener("pointerleave", () => leave_tip(el));
    b.addEventListener("focus", () => {
      if (b.matches(":focus-visible")) show_tip(el, content(c));
    });
    b.addEventListener("blur", () => leave_tip(el));
    el.addEventListener("pointerdown", (e) => (via = e.pointerType));
    el.addEventListener("click", (e) => {
      const kind = e.pointerType || via;
      via = "";
      if (b.disabled) return;
      const touch = kind === "touch" || (e.detail > 0 && kind !== "mouse" && matchMedia("(hover: none)").matches);
      const x = view(c);
      if (!x.shut) {
        if (touch && /\n{2,}/.test(x.text)) show_tip(el, content(c, false, x), true);
        return;
      }
      e.preventDefault();
      if (touch) show_tip(el, content(c, true), true);
      else if (x.to) ctx.goto(x.to.id);
      else show_tip(el, content(c));
    });
    b.addEventListener("keydown", (e) => {
      via = "";
      if (e.key !== "Enter" || !view(c).shut) return;
      e.preventDefault();
      b.click();
    });
    seats.push({ c, el, b, num });
  };
  const grid = (items) => {
    const groups = new Map();
    s.choices.forEach((c, i) => {
      if (!groups.has(c.group)) groups.set(c.group, []);
      groups.get(c.group).push(items[i]);
    });
    return h(
      "div",
      { class: "cgrid places" },
      [...groups].map(([name, kids], i) => h(
        "div",
        { class: "cgroup", role: "group", "aria-labelledby": `cg_${i}` },
        h("div", { class: "cghead", id: `cg_${i}` }, name),
        h("div", { class: "cgboxes" }, kids),
      )),
    );
  };
  const paint = () => {
    for (const { c, el, b, num } of seats) {
      const x = view(c);
      num.textContent = !x.got ? "" : x.shut ? count_text(x.got.counts) : x.got.count !== null ? ` (${x.got.count})` : "";
      el.classList.toggle("goto", Boolean(x.to));
      if (x.shut) b.setAttribute("aria-disabled", "true");
      else b.removeAttribute("aria-disabled");
      redraw_tip(el);
    }
    const text = reply ? reply.warning : "";
    if (warn.dataset.text !== text) {
      warn.dataset.text = text;
      fill(warn, text ? h("span", { class: "pw" }, h("span", { class: "pwi", role: "img", "aria-label": "Warning" }, "⚠"), h("span", null, text)) : null);
    }
  };
  return {
    warn,
    wire,
    grid,
    sync(now) {
      open = now;
      painter = { el: warn, paint };
      paint();
      ask_places(now);
    },
  };
}
