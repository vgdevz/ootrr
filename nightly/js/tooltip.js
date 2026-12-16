import { $, h, fill } from "./dom.js";

let owner = null;
let make = null;
let held = false;

function box() {
  return $("#tip");
}

function place(btn) {
  const t = box();
  t.style.left = "0px";
  const r = btn.getBoundingClientRect();
  const x = Math.min(Math.max(8, r.left - 12), window.innerWidth - t.offsetWidth - 8);
  let y = r.bottom + 8;
  if (y + t.offsetHeight > window.innerHeight - 8) y = Math.max(8, r.top - t.offsetHeight - 8);
  t.style.left = `${x}px`;
  t.style.top = `${y}px`;
}

function undescribe() {
  for (const el of document.querySelectorAll('[aria-describedby="tip"]')) el.removeAttribute("aria-describedby");
}

export function hide() {
  const t = box();
  if (t) t.hidden = true;
  undescribe();
  owner = null;
  make = null;
  held = false;
}

export function show(btn, content, hold) {
  const t = box();
  if (!t) return;
  undescribe();
  fill(t, content());
  t.classList.toggle("held", Boolean(hold));
  t.hidden = false;
  owner = btn;
  make = content;
  held = Boolean(hold);
  const control = btn.querySelector("input");
  if (control) control.setAttribute("aria-describedby", "tip");
  place(btn);
}

export function leave(btn) {
  if (owner === btn && !held) hide();
}

export function redraw(btn) {
  if (owner !== btn) return;
  fill(box(), make());
  place(btn);
}

export function wire_tip(b, content) {
  b.addEventListener("mouseenter", () => {
    if (!held) show(b, content);
  });
  b.addEventListener("mouseleave", () => leave(b));
  b.addEventListener("focus", () => {
    if (!held || owner !== b) show(b, content);
  });
  b.addEventListener("blur", () => leave(b));
  b.addEventListener("click", () => (held && owner === b ? hide() : show(b, content, true)));
  return b;
}

export function tip_button(label, content) {
  const b = h("button", { type: "button", class: "qb", "aria-label": `About ${label}` }, "?");
  return wire_tip(b, content);
}

function scrolled() {
  const a = document.activeElement;
  if (owner && !held && owner.contains(a) && a.matches("input:focus-visible")) place(owner);
  else hide();
}

export function start() {
  window.addEventListener("scroll", scrolled, { passive: true, capture: true });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") hide();
  });
  document.addEventListener("pointerdown", (e) => {
    const own = owner && owner.matches("button") && owner.contains(e.target);
    if (held && !own && !box().contains(e.target)) hide();
  }, true);
}
