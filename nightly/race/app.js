// OOTRR race lobbies: host or join a lobby, ready up, start together and watch
// each other's progress. Talks to the race relay (race/relay) over a websocket.
// Nothing here needs an account: your name and a per-lobby token live in this
// browser's storage, so a reload puts you back in your place.

import { readRaceFile, seedKey } from "./racefile.js";
import { lobbyKeys, pickRelay, relayOrigin, webLink } from "./relay.js";

const CATS = [
  ["checks", "Checks"],
  ["items", "Items"],
  ["rewards", "Rewards"],
];
const CODE_ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const COUNTDOWNS = [5, 10, 15, 30, 60];

// ---- small helpers ---------------------------------------------------------

const store = {
  get(key, fallback) {
    try {
      const v = localStorage.getItem(`ootrr-race:${key}`);
      return v == null ? fallback : JSON.parse(v);
    } catch {
      return fallback;
    }
  },
  set(key, value) {
    try {
      if (value == null) localStorage.removeItem(`ootrr-race:${key}`);
      else localStorage.setItem(`ootrr-race:${key}`, JSON.stringify(value));
    } catch {}
  },
};

// A relay address saved without its scheme (ootrr-race.name.workers.dev) would be read as a
// path on this site: GitHub Pages then answers 404, or 405 to a POST.
function relayAddress(a) {
  a = a.trim().replace(/\/+$/, "");
  if (/^https?:\/\//i.test(a)) return a;
  return (/^(localhost|127\.|\[::1\])/i.test(a) ? "http://" : "https://") + a;
}
const USUAL_RELAY = relayAddress(window.OOTRR_RELAY || location.origin);
const { relay: RELAY, override: relayOverride, foreign: relayForeign } = (() => {
  const q = relayOrigin(new URLSearchParams(location.search).get("relay"));
  if (q) sessionStorage.setItem("ootrr-race-relay", q);
  return pickRelay(q || sessionStorage.getItem("ootrr-race-relay"), USUAL_RELAY, location.origin);
})();
let relayAsk = relayForeign && sessionStorage.getItem("ootrr-race-relay-ok") !== relayOverride;

const seat = {
  get(code) {
    for (const k of lobbyKeys(code, RELAY, USUAL_RELAY)) {
      const v = store.get(k, null);
      if (v) return v;
    }
    return {};
  },
  set(code, value) {
    const [k, old] = lobbyKeys(code, RELAY, USUAL_RELAY);
    store.set(k, value);
    if (old) store.set(old, null);
  },
};

async function api(path, opts = {}) {
  const r = await fetch(RELAY + path, {
    ...opts,
    headers: opts.body ? { "Content-Type": "application/json" } : undefined,
  });
  const body = r.status === 204 ? null : await r.json().catch(() => null);
  if (!r.ok) throw new Error(body?.error || `The relay answered ${r.status}.`);
  return body;
}

function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs ?? {})) {
    if (v == null || v === false) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "class") el.className = v;
    else if (k === "value") el.value = v;
    else if (k === "checked") el.checked = !!v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid == null || kid === false || kid === "") continue;
    el.append(kid instanceof Node ? kid : String(kid));
  }
  return el;
}

const $ = (sel, root = document) => root.querySelector(sel);

// Like replaceChildren, but conditional parts (false, null) are left out instead of printed.
function fill(el, ...kids) {
  el.replaceChildren(...kids.flat(Infinity).filter((k) => k != null && k !== false && k !== ""));
}

const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

function normalizeCode(text) {
  const c = String(text ?? "").trim().toUpperCase().replace(/^#/, "");
  return c.length === 5 && [...c].every((ch) => CODE_ALPHABET.includes(ch)) ? c : null;
}

function clock(ms, tenths = false) {
  ms = Math.max(0, ms);
  const s = Math.floor(ms / 1000);
  const hh = Math.floor(s / 3600);
  const mm = String(Math.floor((s % 3600) / 60)).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return `${hh}:${mm}:${ss}${tenths ? `.${Math.floor((ms % 1000) / 100)}` : ""}`;
}

function inviteLink(code) {
  const u = new URL(location.href);
  u.hash = code;
  u.search = relayOverride ? `?relay=${encodeURIComponent(relayOverride)}` : "";
  return u.href;
}

async function copy(text, button) {
  try {
    await navigator.clipboard.writeText(text);
    if (button) {
      const old = button.textContent;
      button.textContent = "Copied";
      setTimeout(() => (button.textContent = old), 1200);
    }
  } catch {
    prompt("Copy this:", text);
  }
}

function toast(text, kind = "err") {
  const box = $("#toasts") ?? document.body.appendChild(h("div", { id: "toasts", role: "status", "aria-live": "polite" }));
  const t = h("div", { class: `toast ${kind}` }, text);
  box.append(t);
  setTimeout(() => t.remove(), 5000);
}

// A button that asks for a second click before doing something hard to undo.
// The armed state is kept by key, so it survives the re-renders that state updates cause.
const armed = { key: null, until: 0, timer: null };
function twoStep(key, label, confirmLabel, action, cls = "btn") {
  const isArmed = armed.key === key && Date.now() < armed.until;
  return h(
    "button",
    {
      type: "button",
      class: `${cls}${isArmed ? " armed" : ""}`,
      onclick: (e) => {
        const btn = e.currentTarget;
        if (armed.key === key && Date.now() < armed.until) {
          armed.key = null;
          clearTimeout(armed.timer);
          action();
          return;
        }
        armed.key = key;
        armed.until = Date.now() + 3000;
        btn.textContent = confirmLabel;
        btn.classList.add("armed");
        clearTimeout(armed.timer);
        armed.timer = setTimeout(() => {
          if (armed.key === key) armed.key = null;
          if (btn.isConnected) {
            btn.textContent = label;
            btn.classList.remove("armed");
          }
        }, 3000);
      },
    },
    isArmed ? confirmLabel : label,
  );
}

// ---- the race seed ---------------------------------------------------------

/** The seed's five title-screen icons and the app version that made it. */
function seedSummary(race) {
  return h(
    "div",
    { class: "seed-sum" },
    h("div", { class: "icons", title: "The icons on the title screen once the seed is built" }, race.icons.map((n) => h("span", null, n))),
    h("div", { class: "hint" }, `Made with ${race.generator.replace(/^ootrr-core /, "OOTRR ")}. Build it with the same version.`),
  );
}

/**
 * A field to pick a race Seed.ootrr (button or drop). The file is checked here, like the relay
 * checks it, so a wrong file is explained before anything is sent. onFile(file|null).
 */
function seedPicker(onFile, { label = "Seed (optional)", current = null } = {}) {
  const input = h("input", { type: "file", accept: ".ootrr,application/json", hidden: true });
  const body = h("div", { class: "seed-pick" });
  const show = (file, error) =>
    fill(
      body,
      file
        ? [seedSummary(file), h("div", { class: "row" }, h("button", { type: "button", class: "btn sm", onclick: () => input.click() }, "Replace"), h("button", { type: "button", class: "btn sm quiet", onclick: () => (onFile(null), show(null)) }, "Remove"))]
        : [
            h("button", { type: "button", class: "btn", onclick: () => input.click() }, "Choose Seed.ootrr…"),
            error ? h("p", { class: "hint err-text" }, error) : h("p", { class: "hint" }, "A race seed's Seed.ootrr (Generate a race seed ticked). It holds no item locations, so everyone in the lobby can download it."),
          ],
    );
  const take = async (f) => {
    if (!f) return;
    const r = await readRaceFile(await f.text());
    if (r.error) return show(null, r.error);
    onFile(r.file);
    show(r.file);
  };
  input.addEventListener("change", () => take(input.files[0]).finally(() => (input.value = "")));
  show(current);
  return h(
    "div",
    {
      class: "field",
      ondragover: (e) => (e.preventDefault(), e.currentTarget.classList.add("drop")),
      ondragleave: (e) => e.currentTarget.classList.remove("drop"),
      ondrop: (e) => {
        e.preventDefault();
        e.currentTarget.classList.remove("drop");
        take(e.dataTransfer.files[0]);
      },
    },
    h("span", null, label),
    input,
    body,
  );
}

function downloadSeed() {
  if (!S.raceFile) return toast("The seed file hasn't arrived yet.");
  const url = URL.createObjectURL(new Blob([S.raceFile], { type: "application/json" }));
  const a = h("a", { href: url, download: `Seed-${S.code}.ootrr` });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// ---- theme (shared with the generator page) -------------------------------

function setupTheme() {
  const pick = $("#theme");
  if (!pick) return;
  pick.value = document.documentElement.dataset.theme || "slate";
  pick.addEventListener("change", () => {
    document.documentElement.dataset.theme = pick.value;
    try {
      localStorage.setItem("ootrr.theme", pick.value);
    } catch {}
  });
}

// ---- state -------------------------------------------------------------

const S = {
  name: store.get("name", ""),
  view: { checks: true, items: true, rewards: true, others: true, ...store.get("view", {}) },
  code: null,
  lobby: null,
  you: null,
  ws: null,
  offset: 0, // relay clock minus ours
  joined: false,
  retry: 0,
  retryTimer: null,
  homeTimer: null,
  manage: null, // the racer whose host actions are open
  raceFile: null, // the lobby's race file text, sent on joining and when the host changes it
  started: false, // whether the countdown has run out, to re-render the race bar once when it does
};

const now = () => Date.now() + S.offset;
const me = () => S.lobby?.players.find((p) => p.pid === S.you?.pid);
const app = () => $("#app");

function phaseOf(state, startAt, t = Date.now()) {
  if (state === "open") return "gathering";
  if (state === "running") return startAt && t < startAt ? "countdown" : "racing";
  return "finished";
}

const PHASE_TEXT = { gathering: "Gathering", countdown: "Starting", racing: "Racing", finished: "Finished" };
const PHASE_CLASS = { gathering: "idle", countdown: "warn", racing: "run", finished: "ok" };

// ---- home --------------------------------------------------------------

function nameInput(id = "name") {
  return h("input", {
    id,
    maxlength: 24,
    value: S.name,
    placeholder: "What other racers see",
    autocomplete: "nickname",
    oninput: (e) => {
      S.name = e.target.value.trim();
      store.set("name", S.name);
    },
  });
}

function needName(id = "name") {
  if (S.name) return false;
  toast("Pick a name first.");
  $(`#${id}`)?.focus();
  return true;
}

function seg(name, options, checked) {
  return h(
    "div",
    { class: "seg", role: "radiogroup" },
    options.map(([value, label, disabled]) =>
      h("label", null, h("input", { type: "radio", name, value, checked: value === checked, disabled }), h("span", null, label)),
    ),
  );
}

function renderHome() {
  clearInterval(S.homeTimer);
  document.title = "Race lobbies · OOTRR";

  const list = h("div", { class: "table-wrap" }, h("p", { class: "empty" }, "Looking for lobbies…"));
  const refresh = async () => {
    try {
      const { lobbies } = await api("/api/lobbies");
      fill(
        list,
        h(
          "table",
          { class: "lobbies" },
          h("thead", null, h("tr", null, h("th", null, "Lobby"), h("th", null, "Status"), h("th", { class: "r" }, "Racers"), h("th", null, "Code"), h("th"))),
          h(
            "tbody",
            null,
            lobbies.length
              ? lobbies.map((l) => {
                  const phase = phaseOf(l.state, l.startAt);
                  return h(
                    "tr",
                    null,
                    h("td", null, l.name),
                    h("td", null, h("span", { class: `st ${PHASE_CLASS[phase]}` }, PHASE_TEXT[phase])),
                    h("td", { class: "r num" }, l.racers),
                    h("td", { class: "code" }, l.code),
                    h("td", { class: "r" }, h("a", { class: `btn sm${phase === "gathering" ? " primary" : ""}`, href: `#${l.code}` }, phase === "gathering" ? "Join" : "Watch")),
                  );
                })
              : h("tr", null, h("td", { colspan: 5, class: "empty" }, "No public lobbies right now. Lobbies that are code-only or have a password don't show here.")),
          ),
        ),
      );
    } catch (err) {
      fill(list, h("p", { class: "notice" }, `Can't reach the race relay at ${RELAY}. ${err.message}`));
    }
  };
  refresh();
  S.homeTimer = setInterval(refresh, 15000);

  const pw = h("input", { type: "password", name: "password", maxlength: 64, placeholder: "Password", hidden: true, autocomplete: "new-password" });
  let raceFile = null; // the checked race file, if one was picked
  const seedField = seedPicker((file) => (raceFile = file));
  const hostForm = h(
    "form",
    {
      class: "sec",
      onchange: (e) => {
        if (e.target.name === "visibility") {
          pw.hidden = e.target.value !== "private";
          if (!pw.hidden) pw.focus();
        }
      },
      onsubmit: async (e) => {
        e.preventDefault();
        if (needName()) return;
        const f = e.target;
        const vis = f.visibility.value;
        if (vis === "private" && !f.password.value) return toast("A private lobby needs a password.");
        const button = f.querySelector("button[type=submit]");
        button.disabled = true;
        try {
          const r = await api("/api/lobbies", {
            method: "POST",
            body: JSON.stringify({
              name: f.lobbyname.value.trim() || `${S.name}'s race`,
              public: vis === "public",
              password: vis === "private" ? f.password.value : "",
              share: Object.fromEntries(CATS.map(([k]) => [k, f[`share-${k}`].checked])),
              countdown: Number(f.countdown.value),
              racetime: f.racetime.value,
              raceFile: raceFile?.text ?? null,
            }),
          });
          seat.set(r.code, { hostKey: r.hostKey, password: vis === "private" ? f.password.value : "" });
          location.hash = r.code;
        } catch (err) {
          toast(err.message);
          button.disabled = false;
        }
      },
    },
    h("h2", null, "Host a lobby"),
    h("label", { class: "field" }, h("span", null, "Lobby name"), h("input", { name: "lobbyname", maxlength: 40, placeholder: "Sunday race" })),
    seedField,
    h("div", { class: "field" }, h("span", null, "Who can find it"), seg("visibility", [["public", "Public"], ["unlisted", "Code only"], ["private", "Password"]], "public"), pw),
    h(
      "div",
      { class: "field" },
      h("span", null, "Racers see each other's"),
      h("div", { class: "row" }, CATS.map(([k, label]) => h("label", { class: "check" }, h("input", { type: "checkbox", name: `share-${k}`, checked: true }), label))),
      h("p", { class: "hint" }, "Anything you leave out is never sent to anyone. Finish times always show."),
    ),
    h("label", { class: "field" }, h("span", null, "Countdown"), h("select", { name: "countdown" }, COUNTDOWNS.map((s) => h("option", { value: s, selected: s === 10 }, `${s} seconds`)))),
    h("label", { class: "field" }, h("span", null, "racetime.gg room (optional)"), h("input", { name: "racetime", type: "url", placeholder: "https://racetime.gg/ootrr/…" })),
    h("button", { type: "submit", class: "btn primary block" }, "Host lobby"),
  );

  const joinForm = h(
    "form",
    {
      class: "sec",
      onsubmit: (e) => {
        e.preventDefault();
        const code = normalizeCode(e.target.code.value);
        if (!code) return toast("A lobby code is 5 letters and numbers.");
        location.hash = code;
      },
    },
    h("h2", null, "Join with a code"),
    h(
      "div",
      { class: "inline" },
      h("input", {
        name: "code",
        class: "mono",
        maxlength: 5,
        placeholder: "ABCDE",
        autocomplete: "off",
        spellcheck: "false",
        "aria-label": "Lobby code",
        style: "letter-spacing:0.2em;text-transform:uppercase",
        oninput: (e) => (e.target.value = e.target.value.toUpperCase()),
      }),
      h("button", { type: "submit", class: "btn" }, "Join"),
    ),
  );

  fill(
    app(),
    h(
      "div",
      { class: "split" },
      h(
        "div",
        null,
        h(
          "div",
          { class: "intro" },
          h("h1", null, "Race lobbies"),
          h("p", { class: "muted" }, "Ready up, start on one countdown and follow everyone's progress live. Timing and results stay on racetime.gg."),
        ),
        h("section", { class: "sec" }, h("h2", null, "Public lobbies"), list),
      ),
      h(
        "aside",
        null,
        h("section", { class: "sec" }, h("h2", null, "You"), h("label", { class: "field" }, h("span", null, "Name"), nameInput())),
        joinForm,
        hostForm,
      ),
    ),
  );
}

// ---- joining a lobby -----------------------------------------------------

async function enterLobby(code) {
  clearInterval(S.homeTimer);
  disconnect();
  S.code = code;
  S.lobby = null;
  S.you = null;
  S.joined = false;
  document.title = `${code} · Race lobbies · OOTRR`;
  const saved = seat.get(code);
  if (saved.token || (saved.hostKey && S.name)) {
    fill(app(), h("p", { class: "muted" }, `Joining ${code}…`));
    return connect({ role: "racer" });
  }
  let info;
  try {
    info = await api(`/api/lobbies/${code}`);
  } catch (err) {
    fill(app(), h("div", { class: "narrow" }, h("p", { class: "notice" }, err.message), h("a", { class: "btn", href: "#" }, "Back to lobbies")));
    return;
  }
  if (S.code !== code) return;
  renderJoin(info);
}

function renderJoin(info, error) {
  const late = info.state !== "open";
  const phase = phaseOf(info.state);
  fill(
    app(),
    h(
      "form",
      {
        class: "narrow",
        onsubmit: (e) => {
          e.preventDefault();
          if (needName("join-name")) return;
          const password = info.password ? e.target.password.value : "";
          const prev = seat.get(info.code);
          seat.set(info.code, { ...prev, password });
          connect({ role: e.target.role.value, password, info });
        },
      },
      h(
        "div",
        null,
        h("h1", null, info.name),
        h(
          "p",
          { class: "muted", style: "margin-top:6px" },
          h("span", { class: "mono" }, info.code),
          " · ",
          plural(info.racers, "racer"),
          " · ",
          PHASE_TEXT[phase],
          info.password ? " · password" : "",
        ),
      ),
      error && h("p", { class: "notice" }, error),
      h("label", { class: "field" }, h("span", null, "Your name"), nameInput("join-name")),
      info.password && h("label", { class: "field" }, h("span", null, "Password"), h("input", { type: "password", name: "password", maxlength: 64, autocomplete: "off" })),
      h(
        "div",
        { class: "field" },
        h("span", null, "Join as"),
        seg("role", [["racer", "Racer", late], ["spectator", "Spectator"]], late ? "spectator" : "racer"),
        late && h("p", { class: "hint" }, "The race has started, so you can watch."),
      ),
      h("div", { class: "row" }, h("button", { type: "submit", class: "btn primary" }, "Join lobby"), h("a", { class: "btn quiet", href: "#" }, "Back")),
    ),
  );
  $("#join-name")?.focus();
}

function connect(opts = {}) {
  const code = S.code;
  const ws = new WebSocket(`${RELAY.replace(/^http/, "ws")}/api/lobbies/${code}/ws`);
  S.ws = ws;
  let ping = null;
  ws.onopen = () => {
    const saved = seat.get(code);
    ws.send(
      JSON.stringify({
        type: "join",
        name: S.name,
        token: saved.token,
        hostKey: saved.hostKey,
        password: opts.password ?? saved.password ?? "",
        role: opts.role ?? "racer",
      }),
    );
    // A bare "ping" is answered by Cloudflare without waking the lobby.
    ping = setInterval(() => ws.readyState === 1 && ws.send("ping"), 30000);
  };
  ws.onmessage = (e) => {
    if (e.data === "pong") return;
    let msg;
    try {
      msg = JSON.parse(e.data);
    } catch {
      return;
    }
    if (S.ws !== ws) return;
    if (msg.lobby?.now) S.offset = msg.lobby.now - Date.now();
    switch (msg.type) {
      case "welcome": {
        S.you = msg.you;
        S.joined = true;
        S.retry = 0;
        const prev = seat.get(code);
        seat.set(code, { ...prev, token: msg.you.token });
        S.lobby = msg.lobby;
        S.raceFile = msg.raceFile ?? null;
        renderLobby(true);
        break;
      }
      case "state":
        S.lobby = msg.lobby;
        renderLobby(false);
        break;
      case "seed":
        // The host changed the seed. The state update after it re-renders the lobby.
        S.raceFile = msg.raceFile ?? null;
        break;
      case "error":
        if (!S.joined) {
          S.ws = null;
          ws.close();
          if (msg.code === "join" || msg.code === "bad") seat.set(code, null);
          if (opts.info) renderJoin(opts.info, msg.message);
          else {
            // A saved place that no longer works (removed, renamed elsewhere): start over.
            seat.set(code, { hostKey: seat.get(code).hostKey });
            api(`/api/lobbies/${code}`).then((info) => S.code === code && renderJoin(info, msg.message), (err) => toast(err.message));
          }
        } else toast(msg.message);
        break;
      case "kicked":
        seat.set(code, null);
        toast("The host removed you from the lobby.");
        leaveTo("");
        break;
      case "left":
        seat.set(code, null);
        leaveTo("");
        break;
    }
  };
  ws.onclose = () => {
    clearInterval(ping);
    if (S.ws !== ws) return;
    S.ws = null;
    if (!S.joined) {
      fill(app(), h("div", { class: "narrow" }, h("p", { class: "notice" }, `Couldn't connect to lobby ${code}.`), h("a", { class: "btn", href: "#" }, "Back to lobbies")));
      return;
    }
    const conn = $("#conn");
    if (conn) fill(conn, h("span", { class: "st warn" }, "Reconnecting"));
    const wait = [500, 1000, 2000, 5000, 10000][Math.min(S.retry++, 4)];
    S.retryTimer = setTimeout(() => S.code === code && connect(), wait);
  };
}

function disconnect() {
  clearTimeout(S.retryTimer);
  const ws = S.ws;
  S.ws = null;
  if (ws) ws.close();
}

function leaveTo(hash) {
  disconnect();
  S.code = null;
  if (location.hash.slice(1) === hash) route();
  else location.hash = hash;
}

function send(msg) {
  if (S.ws?.readyState === 1) S.ws.send(JSON.stringify(msg));
  else toast("Not connected right now.");
}

// ---- the lobby ------------------------------------------------------------

function renderLobby(fresh) {
  const L = S.lobby;
  if (!L || !me()) return;
  if (fresh || !$("#lobby")) {
    fill(
      app(),
      h(
        "div",
        { id: "lobby" },
        h("header", { class: "lobby-head", id: "head" }),
        h("section", { class: "seed-row", id: "seedrow", "aria-label": "Seed" }),
        h(
          "section",
          { class: "bar", "aria-label": "Race" },
          h("div", { id: "clock", class: "clock" }),
          h("div", { class: "phase" }, h("b", { id: "phase" }), h("span", { id: "phase-sub" })),
          h("div", { class: "acts", id: "acts" }),
        ),
        h(
          "div",
          { class: "split" },
          h("section", { class: "sec", id: "standings" }),
          h("aside", { id: "rail" }, h("section", { class: "sec", id: "you" }), h("section", { class: "sec", id: "host" }), h("section", { class: "sec", id: "mine" }), h("section", { class: "sec", id: "view" })),
        ),
      ),
    );
  }
  S.started = L.state === "running" && now() >= L.startAt;
  renderHead();
  renderSeed();
  renderActs();
  renderStandings();
  renderYou();
  renderHost();
  renderMine();
  renderView();
  tick();
}

function renderHead() {
  const L = S.lobby;
  const link = inviteLink(L.code);
  const racers = L.players.filter((p) => p.role === "racer" && !p.left).length;
  const watching = L.players.filter((p) => p.role === "spectator").length;
  fill(
    $("#head"),
    h(
      "div",
      null,
      h("h1", null, L.name),
      h(
        "div",
        { class: "meta" },
        h("span", { id: "conn" }, h("span", { class: "st ok" }, "Connected")),
        h("span", null, L.password ? "Password" : L.public ? "Public" : "Code only"),
        h("span", null, plural(racers, "racer"), watching ? `, ${watching} watching` : ""),
        webLink(L.settings.racetime) && h("a", { href: webLink(L.settings.racetime), target: "_blank", rel: "noopener" }, "racetime.gg room ↗"),
      ),
    ),
    h(
      "div",
      { class: "codeblock" },
      h("span", { class: "label" }, "Code"),
      h("span", { class: "code" }, L.code),
      h("button", { type: "button", class: "btn", onclick: (e) => copy(link, e.currentTarget) }, "Copy invite link"),
    ),
  );
}

// The lobby's seed: its title-screen icons (so racers can check their build), the app version
// that made it, and the file itself.
function renderSeed() {
  const race = S.lobby.settings.race;
  const box = $("#seedrow");
  box.hidden = !race;
  if (!race) return fill(box);
  fill(
    box,
    h("span", { class: "label" }, "Seed"),
    h("div", { class: "icons", title: "The icons on the title screen once the seed is built" }, race.icons.map((n) => h("span", null, n))),
    h("span", { class: "hint" }, race.generator.replace(/^ootrr-core /, "OOTRR ")),
    h("button", { type: "button", class: "btn sm", onclick: downloadSeed, disabled: !S.raceFile }, "Download Seed.ootrr"),
  );
}

function tick() {
  const L = S.lobby;
  const c = $("#clock");
  if (!L || !c) return;
  const t = now();
  const phase = phaseOf(L.state, L.startAt, t);
  const racers = L.players.filter((p) => p.role === "racer" && !p.left);
  const done = racers.filter((p) => p.finishedAt != null).length;
  let text, cls, sub;
  if (phase === "gathering") {
    const ready = racers.filter((p) => p.ready).length;
    [text, cls] = ["0:00:00", "idle"];
    sub = racers.length ? `${ready} of ${plural(racers.length, "racer")} ready` : "Waiting for racers";
  } else if (phase === "countdown") {
    [text, cls, sub] = [String(Math.ceil((L.startAt - t) / 1000)), "countdown", "Get ready"];
  } else if (phase === "racing") {
    [text, cls, sub] = [clock(t - L.startAt), "", `${done} of ${racers.length} finished`];
  } else {
    [text, cls, sub] = [L.endedAt && L.startAt ? clock(L.endedAt - L.startAt) : "–", "done", `${done} of ${racers.length} finished`];
  }
  c.textContent = text;
  c.className = `clock ${cls}`;
  $("#phase").textContent = PHASE_TEXT[phase];
  $("#phase-sub").textContent = sub;
  // The countdown ran out: Done and Forfeit become available, and racers are racing.
  if (phase === "racing" && !S.started) {
    S.started = true;
    renderActs();
    renderStandings();
  }
}
setInterval(tick, 100);

// The main buttons, next to the clock.
function renderActs() {
  const L = S.lobby;
  const m = me();
  const phase = phaseOf(L.state, L.startAt, now());
  const racer = m.role === "racer";
  const out = m.finishedAt != null || m.forfeit;
  const acts = [];

  if (racer) {
    if (phase === "gathering")
      acts.push(h("button", { type: "button", class: `btn lg${m.ready ? "" : " primary"}`, onclick: () => send({ type: "ready", ready: !m.ready }) }, m.ready ? "Not ready" : "Ready"));
    else if ((phase === "countdown" || phase === "racing") && !out) {
      const go = phase === "racing";
      acts.push(
        go ? twoStep("forfeit", "Forfeit", "Click again to forfeit", () => send({ type: "forfeit" }), "btn danger") : h("button", { type: "button", class: "btn danger", disabled: true }, "Forfeit"),
        go ? twoStep("done", "Done", "Click again to finish", () => send({ type: "done" }), "btn primary lg") : h("button", { type: "button", class: "btn primary lg", disabled: true }, "Done"),
      );
    } else if (out) {
      acts.push(
        h("span", { class: m.forfeit ? "st err" : "st ok" }, m.forfeit ? "You forfeited" : ["You finished in ", h("span", { class: "time" }, clock(m.finishedAt, true))]),
        h("button", { type: "button", class: "btn quiet", onclick: () => send({ type: "undo" }) }, "Undo"),
      );
    }
  }
  if (m.host && phase === "gathering") {
    const racers = L.players.filter((p) => p.role === "racer" && !p.left);
    const ready = racers.filter((p) => p.ready).length;
    const all = racers.length > 0 && ready === racers.length;
    acts.push(
      !racers.length
        ? h("button", { type: "button", class: "btn lg", disabled: true }, "Start race")
        : all
          ? h("button", { type: "button", class: "btn primary lg", onclick: () => send({ type: "start" }) }, "Start race")
          : twoStep("start", `Start race (${ready}/${racers.length} ready)`, "Not everyone is ready. Start?", () => send({ type: "start" }), "btn lg"),
    );
  }
  fill($("#acts"), acts);
}

function visibleCats() {
  const share = S.lobby.settings.share;
  return CATS.filter(([k]) => share[k] && S.view[k]);
}

function progressCell(p) {
  if (!p) return h("td", { class: "prog faint" }, "–");
  const pct = p.total ? Math.round((100 * p.done) / p.total) : null;
  return h(
    "td",
    { class: "prog" },
    h("b", null, p.done),
    p.total ? h("span", { class: "of" }, ` / ${p.total}`) : null,
    pct != null && h("span", { class: "track" }, h("i", { style: `width:${pct}%` })),
  );
}

function standingsOrder(a, b, showOthers) {
  const rank = (p) => (p.left ? 4 : p.finishedAt != null ? 0 : p.forfeit ? 3 : 1);
  const ra = rank(a);
  const rb = rank(b);
  if (ra !== rb) return ra - rb;
  if (ra === 0) return a.finishedAt - b.finishedAt;
  if (showOthers) {
    for (const [k] of visibleCats()) {
      const d = (b.progress[k]?.done ?? 0) - (a.progress[k]?.done ?? 0);
      if (d) return d;
    }
  }
  return a.name.localeCompare(b.name);
}

function statusOf(p, phase) {
  if (phase === "gathering") return p.ready ? h("span", { class: "st ok" }, "Ready") : h("span", { class: "st idle" }, "Not ready");
  if (p.left) return h("span", { class: "st idle" }, "Left");
  if (p.finishedAt != null) return h("span", { class: "time" }, clock(p.finishedAt, true));
  if (p.forfeit) return h("span", { class: "st err" }, "Forfeit");
  if (phase === "finished") return h("span", { class: "st idle" }, "Did not finish");
  if (phase === "countdown") return h("span", { class: "st warn" }, "On the line");
  return h("span", { class: "st run" }, "Racing");
}

function renderStandings() {
  const L = S.lobby;
  const m = me();
  const phase = phaseOf(L.state, L.startAt, now());
  const cats = visibleCats();
  const showOthers = S.view.others;
  const racers = L.players.filter((p) => p.role === "racer").sort((a, b) => standingsOrder(a, b, showOthers));
  const watchers = L.players.filter((p) => p.role === "spectator");

  // Everyone should be on the same seed: point out a tracker's seed hash that differs from the
  // lobby's seed, or from most racers' when the lobby has no seed file.
  // A tracker may report the 64-character hash or the icon names (seedKey reads both).
  const counts = new Map();
  for (const p of racers) if (p.progress.hash) counts.set(seedKey(p.progress.hash), (counts.get(seedKey(p.progress.hash)) ?? 0) + 1);
  const common = L.settings.race ? seedKey(L.settings.race.icons) : [...counts].sort((a, b) => b[1] - a[1])[0]?.[0];

  let place = 0;
  const width = 3 + cats.length + (m.host ? 1 : 0);
  const rows = racers.flatMap((p) => {
    const self = p.pid === m.pid;
    const show = self || showOthers;
    const placed = p.finishedAt != null ? ++place : null;
    const managing = m.host && !self && S.manage === p.pid;
    const row = h(
      "tr",
      { class: [self && "self", placed && placed <= 3 && "podium", (p.left || p.forfeit) && "gone"].filter(Boolean).join(" ") },
      h("td", { class: "place" }, placed ?? ""),
      h(
        "td",
        null,
        h(
          "span",
          { class: "racer" },
          h("span", { class: `presence${p.online ? "" : " off"}`, title: p.online ? "Connected" : "Not connected" }),
          p.name,
          self && h("small", null, "you"),
          p.host && h("small", null, "host"),
          p.tracker && h("small", { title: "Progress comes from a tracker" }, "tracker"),
          p.progress.hash && common && seedKey(p.progress.hash) !== common && h("small", { class: "err", title: `Their tracker reports seed hash ${p.progress.hash}` }, "different seed"),
        ),
      ),
      h("td", null, statusOf(p, phase)),
      cats.map(([k]) => (show ? progressCell(p.progress[k]) : h("td", { class: "hidden-cell" }, "hidden"))),
      m.host &&
        h(
          "td",
          { class: "row-acts" },
          !self &&
            h(
              "button",
              {
                type: "button",
                class: `btn sm quiet${managing ? " open" : ""}`,
                "aria-label": `Manage ${p.name}`,
                "aria-expanded": managing ? "true" : "false",
                title: `Manage ${p.name}`,
                onclick: () => {
                  S.manage = managing ? null : p.pid;
                  renderStandings();
                },
              },
              "⋯",
            ),
        ),
    );
    if (!managing) return [row];
    // The host's actions for one racer, on a row of their own so the table never widens.
    const manage = h(
      "tr",
      { class: "manage" },
      h(
        "td",
        { colspan: width },
        h(
          "div",
          { class: "row" },
          h("span", { class: "muted" }, p.name),
          twoStep(`promote:${p.pid}`, "Make host", `Make ${p.name} host?`, () => send({ type: "promote", pid: p.pid }), "btn sm"),
          twoStep(`kick:${p.pid}`, "Remove from lobby", `Remove ${p.name}?`, () => send({ type: "kick", pid: p.pid }), "btn sm danger"),
          h("button", { type: "button", class: "btn sm quiet", onclick: () => ((S.manage = null), renderStandings()) }, "Close"),
        ),
      ),
    );
    return [row, manage];
  });

  fill(
    $("#standings"),
    h("h2", null, "Standings"),
    h(
      "div",
      { class: "table-wrap" },
      h(
        "table",
        { class: "standings" },
        h("thead", null, h("tr", null, h("th"), h("th", null, "Racer"), h("th", null, "Status"), cats.map(([, label]) => h("th", null, label)), m.host && h("th"))),
        h("tbody", null, rows.length ? rows : h("tr", null, h("td", { colspan: width, class: "empty" }, "No racers yet. Share the code or the invite link."))),
      ),
    ),
    watchers.length > 0 &&
      h(
        "p",
        { class: "watchers" },
        "Watching: ",
        watchers.map((p, i) => [
          i ? ", " : "",
          p.name,
          p.host ? " (host)" : "",
          m.host && p.pid !== m.pid ? [" ", twoStep(`kick:${p.pid}`, "Remove", "Confirm", () => send({ type: "kick", pid: p.pid }), "btn sm quiet")] : "",
        ]),
      ),
  );
}

function renderYou() {
  const L = S.lobby;
  const m = me();
  const racer = m.role === "racer";
  fill(
    $("#you"),
    h("h2", null, "You"),
    h("p", null, h("b", null, m.name), h("span", { class: "muted" }, ` · ${racer ? "racer" : "spectator"}${m.host ? " · host" : ""}`)),
    h(
      "div",
      { class: "row" },
      L.state === "open" &&
        h("button", { type: "button", class: "btn sm", onclick: () => send({ type: "role", role: racer ? "spectator" : "racer" }) }, racer ? "Watch instead" : "Race instead"),
      twoStep("leave", "Leave lobby", "Click again to leave", () => send({ type: "leave" }), "btn sm quiet"),
    ),
  );
}

// Your own progress: counters by hand, or a tracker link to paste into a tracker.
let manualTimer = null;
function renderMine() {
  const box = $("#mine");
  const m = me();
  if (m.role !== "racer") {
    box.hidden = true;
    fill(box);
    return;
  }
  box.hidden = false;
  if (!$("#counters", box)) {
    // The report address with the key after "#": a tracker posts to the address and
    // sends the key as a bearer token, so it works with any relay, self-hosted ones too.
    const link = `${RELAY}/api/lobbies/${S.code}/progress#${S.you.feedKey}`;
    fill(
      box,
      h("h2", null, "Your progress"),
      h("p", { id: "tracker-state" }),
      h(
        "div",
        { id: "counters", class: "counters" },
        CATS.map(([k, label]) => [
          h("span", { class: "lab" }, label),
          h("button", { type: "button", class: "btn sm", "aria-label": `One less ${label.toLowerCase()}`, onclick: () => bump(k, -1) }, "−"),
          h("input", { type: "number", min: 0, max: 9999, "data-cat": k, "data-part": "done", "aria-label": `${label} done`, oninput: manualChanged }),
          h("button", { type: "button", class: "btn sm", "aria-label": `One more ${label.toLowerCase()}`, onclick: () => bump(k, 1) }, "+"),
          h("span", { class: "of" }, "of"),
          h("input", { type: "number", min: 0, max: 9999, "data-cat": k, "data-part": "total", placeholder: "–", "aria-label": `${label} total`, oninput: manualChanged }),
        ]),
      ),
      h(
        "details",
        { class: "more" },
        h("summary", null, "Report from a tracker"),
        h("p", { class: "hint" }, "Paste this link into a tracker that supports race lobbies and it fills in your progress. Anyone with the link can report as you, so keep it off stream."),
        h(
          "div",
          { class: "inline" },
          h("code", { class: "key blurred", title: "Click to show", onclick: (e) => e.currentTarget.classList.toggle("blurred") }, link),
          h("button", { type: "button", class: "btn sm", onclick: (e) => copy(link, e.currentTarget) }, "Copy"),
        ),
      ),
    );
  }
  fill(
    $("#tracker-state", box),
    m.tracker
      ? h("span", { class: "st ok" }, "A tracker is reporting")
      : h("span", { class: "hint" }, S.lobby.state === "open" ? "Count by hand or use a tracker. The numbers matter once the race starts." : "Count by hand, or use a tracker."),
  );
  for (const input of box.querySelectorAll("#counters input")) {
    const p = m.progress[input.dataset.cat];
    const v = input.dataset.part === "done" ? p?.done ?? 0 : p?.total ?? "";
    if (document.activeElement !== input && !manualTimer) input.value = v;
  }
}

function bump(k, d) {
  const input = $(`#counters input[data-cat=${k}][data-part=done]`);
  input.value = Math.max(0, (Number(input.value) || 0) + d);
  manualChanged();
}

function manualChanged() {
  clearTimeout(manualTimer);
  manualTimer = setTimeout(() => {
    manualTimer = null;
    const progress = {};
    for (const [k] of CATS) {
      const done = Number($(`#counters input[data-cat=${k}][data-part=done]`).value) || 0;
      const total = Number($(`#counters input[data-cat=${k}][data-part=total]`).value) || 0;
      progress[k] = total ? { done, total } : { done };
    }
    send({ type: "progress", progress });
  }, 350);
}

function renderView() {
  const share = S.lobby.settings.share;
  const shared = CATS.filter(([k]) => share[k]);
  const set = (k, v) => {
    S.view[k] = v;
    store.set("view", S.view);
    renderStandings();
    renderView();
  };
  fill(
    $("#view"),
    h("h2", null, "On my screen"),
    shared.length
      ? [
          h("label", { class: "check" }, h("input", { type: "checkbox", checked: S.view.others, onchange: (e) => set("others", e.target.checked) }), "Show other racers' progress"),
          h(
            "div",
            { class: "row", style: "padding-left:23px" },
            shared.map(([k, label]) => h("label", { class: "check" }, h("input", { type: "checkbox", checked: S.view[k], disabled: !S.view.others, onchange: (e) => set(k, e.target.checked) }), label)),
          ),
          h("p", { class: "hint" }, "Only changes what you see. Finish times always show."),
        ]
      : h("p", { class: "hint" }, "The host shares finish times only."),
  );
}

// The host's settings form is built once, so typing in it is not undone by updates.
let hostDirty = false;
function renderHost() {
  const box = $("#host");
  const L = S.lobby;
  const m = me();
  if (!m.host) {
    box.hidden = true;
    fill(box);
    hostDirty = false;
    return;
  }
  box.hidden = false;
  if (!$("#host-form", box)) {
    const pw = h("input", { type: "password", name: "password", maxlength: 64, placeholder: "New password (blank keeps it)", autocomplete: "new-password" });
    const form = h(
      "form",
      {
        id: "host-form",
        class: "sec",
        style: "gap:12px",
        oninput: () => (hostDirty = true),
        onchange: (e) => {
          hostDirty = true;
          if (e.target.name === "visibility") pw.hidden = e.target.value !== "private";
        },
        onsubmit: (e) => {
          e.preventDefault();
          const f = e.target;
          const settings = {
            name: f.lobbyname.value,
            share: Object.fromEntries(CATS.map(([k]) => [k, f[`share-${k}`].checked])),
            countdown: Number(f.countdown.value),
            racetime: f.racetime.value,
          };
          const vis = f.visibility.value;
          if (vis === "public") Object.assign(settings, { password: "", public: true });
          else if (vis === "unlisted") Object.assign(settings, { password: "", public: false });
          else if (f.password.value) settings.password = f.password.value;
          else if (!S.lobby.password) return toast("A private lobby needs a password.");
          send({ type: "settings", settings });
          hostDirty = false;
          f.password.value = "";
          toast("Settings saved.", "ok");
        },
      },
      h("label", { class: "field" }, h("span", null, "Lobby name"), h("input", { name: "lobbyname", maxlength: 40 })),
      h("div", { class: "field" }, h("span", null, "Who can find it"), seg("visibility", [["public", "Public"], ["unlisted", "Code only"], ["private", "Password"]], "public"), pw),
      h("div", { class: "field" }, h("span", null, "Racers see each other's"), h("div", { class: "row" }, CATS.map(([k, label]) => h("label", { class: "check" }, h("input", { type: "checkbox", name: `share-${k}` }), label)))),
      h("label", { class: "field" }, h("span", null, "Countdown"), h("select", { name: "countdown" }, COUNTDOWNS.map((s) => h("option", { value: s }, `${s} seconds`)))),
      h("label", { class: "field" }, h("span", null, "racetime.gg room"), h("input", { name: "racetime", type: "url", placeholder: "https://racetime.gg/ootrr/…" })),
      h("div", { class: "row" }, h("button", { type: "submit", class: "btn" }, "Save settings")),
    );
    fill(box, h("h2", null, "Host"), h("div", { id: "host-acts", class: "row" }), h("div", { id: "host-seed" }), h("details", { class: "more" }, h("summary", null, "Lobby settings"), form));
  }

  const acts = [];
  if (L.state === "running") acts.push(twoStep("end", "End race", "Click again to end", () => send({ type: "end" }), "btn sm"));
  if (L.state !== "open") acts.push(twoStep("reset", "New race", "Clears results. Sure?", () => send({ type: "reset" }), "btn sm"));
  fill($("#host-acts", box), acts.length ? acts : h("p", { class: "hint" }, "Start the race from the bar above once everyone is ready."));

  // The seed can be set or changed while gathering. Rebuilt only when it changes, so a pick in
  // progress is not interrupted by the lobby's other updates.
  const seedBox = $("#host-seed", box);
  const seedKey = `${L.state === "open"}|${L.settings.race?.hash ?? ""}`;
  if (seedBox.dataset.key !== seedKey) {
    seedBox.dataset.key = seedKey;
    fill(
      seedBox,
      L.state === "open" &&
        seedPicker((file) => send({ type: "settings", settings: { raceFile: file?.text ?? null } }), {
          label: L.settings.race ? "Seed" : "Seed: none yet",
          current: L.settings.race,
        }),
    );
  }

  if (!hostDirty) {
    const f = $("#host-form", box);
    const vis = L.password ? "private" : L.public ? "public" : "unlisted";
    f.lobbyname.value = L.name;
    f.querySelector(`input[name=visibility][value=${vis}]`).checked = true;
    f.password.hidden = vis !== "private";
    for (const [k] of CATS) f[`share-${k}`].checked = !!L.settings.share[k];
    f.countdown.value = String(L.settings.countdown);
    f.racetime.value = L.settings.racetime;
  }
}

// ---- routing -------------------------------------------------------------

function renderRelayAsk() {
  clearInterval(S.homeTimer);
  document.title = "Race lobbies · OOTRR";
  fill(
    app(),
    h(
      "div",
      { class: "narrow" },
      h("h1", null, "A different relay"),
      h("p", { class: "notice warn" }, "This link uses the race relay at ", h("b", { class: "mono" }, new URL(RELAY).host), " and not the usual one."),
      h("p", { class: "muted" }, "Your name and anything you type in a lobby there go to that relay. Continue only if you trust whoever runs it."),
      h(
        "div",
        { class: "row" },
        h(
          "button",
          {
            type: "button",
            class: "btn",
            onclick: () => {
              sessionStorage.setItem("ootrr-race-relay-ok", relayOverride);
              relayAsk = false;
              route();
            },
          },
          "Use this relay",
        ),
        h(
          "button",
          {
            type: "button",
            class: "btn quiet",
            onclick: () => {
              sessionStorage.removeItem("ootrr-race-relay");
              sessionStorage.removeItem("ootrr-race-relay-ok");
              location.replace(location.pathname);
            },
          },
          "Use the usual relay",
        ),
      ),
    ),
  );
}

function route() {
  if (relayAsk) return renderRelayAsk();
  const code = normalizeCode(location.hash.slice(1));
  if (code) {
    if (code !== S.code || !S.ws) enterLobby(code);
  } else {
    disconnect();
    S.code = null;
    S.lobby = null;
    renderHome();
  }
}

setupTheme();
window.addEventListener("hashchange", route);
route();
