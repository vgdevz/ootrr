import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const modPath = path.resolve(here, "..", "live.js");

function makeNode(tag, props = {}, ...kids) {
  const handlers = {};
  const node = {
    tag,
    parentNode: null,
    children: [],
    dataset: {},
    style: {},
    value: "",
    textContent: "",
    className: "",
    id: "",
    title: "",
    ...props,
    addEventListener(ev, fn) {
      (handlers[ev] = handlers[ev] || []).push(fn);
    },
    replaceChildren(...next) {
      for (const old of node.children) {
        if (old && old.parentNode === node) old.parentNode = null;
      }
      node.children = next.slice();
      for (const c of node.children) {
        if (c) c.parentNode = node;
      }
    },
  };
  if (kids.length) node.replaceChildren(...kids);
  return node;
}

function loadLive() {
  const code = fs.readFileSync(modPath, "utf8");
  const liveBox = makeNode("div", { id: "live" });
  const teleportBtn = makeNode("button", { id: "teleport" });
  const els = new Map([["live", liveBox], ["teleport", teleportBtn]]);
  const win = { LONGSHOT_MOD: true };
  const sandbox = {
    console,
    Math,
    Number,
    String,
    Array,
    Object,
    Set,
    Map,
    JSON,
    Error,
    Promise,
    TypeError,
    HOSTED: false,
    LIVE_BASE: "",
    S: { map: null, maps: [], foundChecks: null, t: [0, 0, 0], cutOn: false, cut: 0, wait: "" },
    P: { seed: false },
    window: win,
    document: {
      body: { dataset: { tab: "settings" } },
      querySelectorAll: () => [],
    },
    $: id => els.get(id) || null,
    el: makeNode,
    para: (text, cls = "") => makeNode("p", { textContent: text, className: cls }),
    button: (text, fn) => {
      const b = makeNode("button", { textContent: text });
      if (fn) b.addEventListener("click", fn);
      return b;
    },
    check: (_id, label) => makeNode("label", { textContent: label }),
    two: pos => (pos ? pos.join(",") : ""),
    touch: () => {},
    rebuild: () => {},
    cutShow: () => {},
    toast: () => {},
    post: async () => ({ ok: true }),
    get: async () => ({ ok: true, games: [] }),
    setInterval: () => 1,
    setTimeout,
    queueMicrotask,
  };
  sandbox.window = win;
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "live.js" });
  return { ctx: sandbox, liveBox, L: vm.runInContext("L", sandbox) };
}

test("showLive preserves #live-pid-select DOM node and options across polls while Link moves", () => {
  const { ctx, liveBox, L } = loadLive();
  L.games = [{ pid: 101, user: "a" }, { pid: 202, user: "b" }];
  L.now = { map: "KokiriForest_Child", child: true, moving: true, pos: [1, 2, 3], yaw: 90, pid: 101 };
  ctx.showLive();

  const firstRow = L.pidRow;
  const firstSel = L.pidSel;
  const firstOpt = firstSel.children[1];
  assert.ok(firstRow && firstSel);
  assert.equal(firstRow.parentNode, liveBox);
  assert.equal(firstSel.children.length, 3);
  assert.equal(firstOpt.textContent, "PID 101 (a) *");

  L.now = { map: "KokiriForest_Child", child: true, moving: true, pos: [4, 5, 6], yaw: 180, pid: 101 };
  ctx.showLive();

  assert.equal(L.pidRow, firstRow);
  assert.equal(L.pidSel, firstSel);
  assert.equal(firstRow.parentNode, liveBox);
  assert.equal(L.pidSel.children[1], firstOpt);

  L.games = [{ pid: 101, user: "a" }, { pid: 202, user: "b" }, { pid: 303, user: "c" }];
  ctx.showLive();

  assert.equal(L.pidRow, firstRow);
  assert.equal(L.pidSel, firstSel);
  assert.equal(L.pidSel.children.length, 4);
  assert.equal(L.pidSel.children[3].textContent, "PID 303 (c)");
});
