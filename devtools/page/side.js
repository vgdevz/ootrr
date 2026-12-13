"use strict";
S.ltab = "map";
function ltabShow(name) {
  S.ltab = name === "settings" ? "settings" : "map";
  if (S.ltab === "settings" && window.DevTools) window.DevTools.switchTab("settings");
}
function ltabPick(name) {
  ltabShow(name);
  if (window.DevTools) window.DevTools.switchTab(name === "settings" ? "settings" : "map", { push: true });
  else history.replaceState(null, "", hashText());
}
function helpShow(on) {
  const h = $("help"), b = $("helpbtn");
  if (!h || !b) return;
  h.style.display = on ? "block" : "none";
  b.className = on ? "on" : "";
  if (on && $("bar")) h.style.top = ($("bar").offsetTop + $("bar").offsetHeight + 6) + "px";
}
if ($("helpbtn")) $("helpbtn").addEventListener("click", e => { e.stopPropagation(); helpShow($("help").style.display !== "block"); });
document.addEventListener("click", e => { if ($("help") && !$("help").contains(e.target)) helpShow(false); });
window.addEventListener("keydown", e => { if (e.key === "Escape") helpShow(false); });
