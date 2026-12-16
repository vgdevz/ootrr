import test from "node:test";
import assert from "node:assert/strict";
import { lobbyKeys, pickRelay, relayOrigin, webLink } from "../relay.js";

const USUAL = "https://relay.example";
const SITE = "https://site.example";

test("a relay address is cut down to an http or https origin", () => {
  assert.equal(relayOrigin("https://evil.example/a/b?c=d#e"), "https://evil.example");
  assert.equal(relayOrigin("  http://localhost:8787/  "), "http://localhost:8787");
  assert.equal(relayOrigin("HTTPS://Relay.Example:443/"), "https://relay.example");
});

test("hostile or broken relay addresses are ignored", () => {
  for (const v of [
    null,
    undefined,
    "",
    "garbage",
    "evil.example",
    "localhost:8787",
    "//evil.example",
    "javascript:alert(1)",
    "data:text/html,<script>alert(1)</script>",
    "file:///etc/passwd",
    "ws://evil.example",
    "wss://evil.example",
    "blob:https://evil.example/1",
    "https://",
    "https://relay.example@evil.example",
    "https://user:pass@evil.example",
  ]) {
    assert.equal(relayOrigin(v), "", String(v));
  }
});

test("no override or the usual relay named again means the usual relay", () => {
  assert.deepEqual(pickRelay("", USUAL, SITE), { relay: USUAL, override: "", foreign: false });
  assert.deepEqual(pickRelay(null, `${USUAL}/base`, SITE), { relay: `${USUAL}/base`, override: "", foreign: false });
  assert.deepEqual(pickRelay(`${USUAL}/x`, USUAL, SITE), { relay: USUAL, override: "", foreign: false });
  assert.deepEqual(pickRelay("javascript:alert(1)", USUAL, SITE), { relay: USUAL, override: "", foreign: false });
});

test("another relay is foreign unless it is the site itself", () => {
  assert.deepEqual(pickRelay("https://evil.example/x", USUAL, SITE), { relay: "https://evil.example", override: "https://evil.example", foreign: true });
  assert.deepEqual(pickRelay(SITE, USUAL, SITE), { relay: SITE, override: SITE, foreign: false });
  assert.equal(pickRelay("http://localhost:8787", "http://localhost:8787", "http://localhost:8787").foreign, false);
  assert.equal(pickRelay("http://localhost:9999", "http://localhost:8787", "http://localhost:8787").foreign, true);
});

test("saved lobby keys differ for each relay", () => {
  const usual = lobbyKeys("ABCDE", USUAL, USUAL);
  const evil = lobbyKeys("ABCDE", "https://evil.example", USUAL);
  const own = lobbyKeys("ABCDE", SITE, USUAL);
  assert.equal(usual[0], "lobby:ABCDE@https://relay.example");
  assert.equal(evil[0], "lobby:ABCDE@https://evil.example");
  assert.notEqual(usual[0], evil[0]);
  assert.notEqual(usual[0], own[0]);
  assert.notEqual(lobbyKeys("ABCDE", "http://relay.example", USUAL)[0], usual[0]);
  assert.notEqual(lobbyKeys("ABCDE", "https://relay.example:8443", USUAL)[0], usual[0]);
  assert.notEqual(lobbyKeys("FGHJK", USUAL, USUAL)[0], usual[0]);
});

test("keys saved before relays were recorded belong to the usual relay only", () => {
  assert.deepEqual(lobbyKeys("ABCDE", USUAL, USUAL), ["lobby:ABCDE@https://relay.example", "lobby:ABCDE"]);
  assert.deepEqual(lobbyKeys("ABCDE", `${USUAL}/base`, USUAL), ["lobby:ABCDE@https://relay.example", "lobby:ABCDE"]);
  assert.deepEqual(lobbyKeys("ABCDE", "https://evil.example", USUAL), ["lobby:ABCDE@https://evil.example"]);
  assert.deepEqual(lobbyKeys("ABCDE", SITE, USUAL), ["lobby:ABCDE@https://site.example"]);
  assert.equal(lobbyKeys("ABCDE", "garbage", "garbage").includes("lobby:ABCDE"), false);
});

test("a link from the relay is used only when it is http or https", () => {
  assert.equal(webLink("https://racetime.gg/ootrr/some-room"), "https://racetime.gg/ootrr/some-room");
  assert.equal(webLink("http://example.com"), "http://example.com/");
  for (const v of [null, undefined, "", 7, {}, "racetime.gg/ootrr/x", "javascript:alert(1)", "JaVaScRiPt:alert(1)", " javascript:alert(1)", "data:text/html,x", "vbscript:x", "file:///x"]) {
    assert.equal(webLink(v), "", String(v));
  }
});
