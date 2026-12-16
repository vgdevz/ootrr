import assert from "node:assert/strict";
import { SCORES, most_added, tier, totals } from "../../web/assets/js/scores.js";

const schema = {
  settings: [
    { id: "pots", kind: "choice", default: "off", deps: [], scores: { some: { randomness: 4 }, all: { randomness: 9, difficulty: 1 } } },
    { id: "open", kind: "toggle", default: false, deps: [], scores: { true: { randomness: -2 } } },
    { id: "drops", kind: "toggle", default: true, deps: [], scores: { false: { difficulty: 3 } } },
    { id: "health", kind: "number", default: 100, min: 25, max: 500, deps: [], scores: [{ at: 25, difficulty: -10 }, { at: 100 }, { at: 500, difficulty: 9 }] },
    { id: "items", kind: "list", default: [], deps: [], scores: { each: { randomness: -1 } } },
    { id: "extra", kind: "toggle", default: false, deps: [{ on: "open", is: true }], scores: { true: { difficulty: 50 } } },
    { id: "plain", kind: "toggle", default: false, deps: [] },
  ],
};
const sum = (vals) => {
  const t = totals(schema, vals);
  return [t.randomness, t.difficulty];
};
const most = (id) => most_added(schema.settings.find((s) => s.id === id)).map((x) => [x.kind.id, x.n]);

assert.deepEqual(sum({}), [0, 0]);
assert.deepEqual(sum({ pots: "all" }), [9, 1]);
assert.deepEqual(sum({ pots: "all", open: true, items: ["a", "b"] }), [5, 1]);
assert.deepEqual(sum({ open: true }), [0, 0]);
assert.deepEqual(sum({ drops: false, health: 500 }), [0, 12]);
assert.deepEqual(sum({ drops: false, health: 300 }), [0, 8]);
assert.deepEqual(sum({ drops: false, health: 85 }), [0, 1]);
assert.deepEqual(sum({ extra: true }), [0, 0]);
assert.deepEqual(sum({ extra: true, open: true }), [0, 50]);
assert.deepEqual(sum({ plain: true }), [0, 0]);

assert.deepEqual(most("pots"), [["randomness", 9], ["difficulty", 1]]);
assert.deepEqual(most("open"), []);
assert.deepEqual(most("drops"), [["difficulty", 3]]);
assert.deepEqual(most("health"), [["difficulty", 9]]);
assert.deepEqual(most("items"), []);
assert.deepEqual(most("plain"), []);

assert.deepEqual([0, 1, 15, 16, 79, 80, 100].map((n) => tier(SCORES[1], n)), ["Vanilla", "Mild", "Mild", "Spicy", "Nightmare", "Inferno", "Inferno"]);
console.log("scores ok");
