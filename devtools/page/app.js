"use strict";
const $ = id => document.getElementById(id);
const el = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props || {}); e.append(...kids); return e; };
const TAGS = {
  base: ["The game's own actors", "#8d99a8"],
  ootrr: ["Everything OOTRR adds or changes", "#ffffff"],
  enemy: ["Custom placed enemies", "#ff4d4d"],
  vanilla: ["Vanilla enemies", "#ff9db0"],
  gate: ["Gates", "#ff9f1a"],
  gold: ["Gold Skulltulas", "#ffd800"],
  skull: ["Other Skulltulas", "#d17bff"],
  other: ["OOTRR, other", "#3fd0ff"],
};
const FIXED = new Set(["enemy", "vanilla"]);
const COLOUR_ORDER = ["gate", "enemy", "gold", "skull", "other", "ootrr", "vanilla", "base"];
const LOOK = {
  xray: ["Actors through walls", true],
  labels: ["Names near the camera", true], boxes: ["Boxes round enemies", false], areas: ["Area trigger boxes", true], water: ["Water surfaces", false], mesh: ["Collision", true],
};
const NAMED_COLOUR = "#3cff9a";
const WALLS = {
  floor: ["Floor", "#7fa36b", true], steep: ["Steep slope", "#b08d57", true], wall: ["Wall", "#7086a8", true], ceiling: ["Ceiling", "#8c5a8a", false],
  moves: ["Moves or switches", "#d8b030", true], climb: ["Climbing surface", "#4fb3a5", true], hidden: ["Invisible wall", "#c77dd8", false],
  unknown: ["Not known to stop Link", "#c46a3a", true], soft: ["Doesn't stop Link", "#e673b8", false],
};
const WALL_BIT = Object.fromEntries(Object.keys(WALLS).map((k, i) => [k, 1 << i]));

const LABELS = { ootrr: "OOTRR name", game: "Game's name", item: "Vanilla item", placed: "Placed item", hash: "Hash", none: "None" };
const dataRows = r => (r.dn || []).map(d => S.map.named.src[d]);
const logicFirst = rows => [...rows.filter(s => s.lk), ...rows.filter(s => !s.lk)];
const distinct = list => [...new Set(list.filter(Boolean))];
const ootrrNames = r => distinct(logicFirst(dataRows(r)).map(s => s.lab));
function labelOf(r, kind = S.label) {
  if (kind === "none") return ["", false];
  if (kind === "game") return [r.n, false];
  if (kind === "hash") return r.h ? [r.h, false] : [r.n, true];
  if (kind === "placed") { const i = distinct(ootrrNames(r).map(placedItem)); return i.length ? [i.join(", "), false] : [r.n, true]; }
  const names = kind === "item" ? distinct(logicFirst(dataRows(r)).map(s => s.u ? "" : s.v)) : ootrrNames(r);
  if (!names.length) return [r.n, true];
  return [names[0] + (names.length > 1 ? ` (+${names.length - 1} more)` : ""), false];
}

const S = { label: "ootrr", maps: [], map: null, rows: [], shown: [], tiles: [], mods: [], on: {}, modon: [], look: {}, q: "", cutOn: false, cut: 0, flOn: false, fl: 0, lo: 0, hi: 1, sel: -1, hover: -1, mode: "orbit",
  t: [0, 0, 0], d: 80, yaw: 0.6, pitch: -0.6, seq: 0, failed: [], empty: 0, loaded: 0, ms: 0, start: null,
  data: [], unmappable: [], dataOn: null, boxes: null, boxesWhy: "", boxesBusy: false, water: null, waterMap: "", waterBusy: false, gameSeq: 0, multi: new Set() };
for (const k in TAGS) S.on[k] = true;
for (const k of KINDS) S.on[kindTag(k.id)] = k.group === "Interesting";
const allKeys = () => [...Object.keys(TAGS), ...KINDS.map(k => kindTag(k.id)), ...S.data.map(d => d.id)];
const tagLabel = t => t in TAGS ? TAGS[t][0] : KIND_BY_TAG[t] ? KIND_BY_TAG[t].label : dataLabel(t);
const dataLabel = id => { const d = S.data.find(x => x.id === id); return d ? d.label : id; };
for (const k in LOOK) S.look[k] = LOOK[k][1];
S.walls = Object.fromEntries(Object.keys(WALLS).map(k => [k, WALLS[k][2]]));
const wallMask = () => Object.keys(WALLS).reduce((m, k) => m | (S.walls[k] ? WALL_BIT[k] : 0), 0);

const cos = Math.cos, sin = Math.sin;
const fwd = () => [-sin(S.yaw) * cos(S.pitch), sin(S.pitch), -cos(S.yaw) * cos(S.pitch)];
const rightv = () => [cos(S.yaw), 0, -sin(S.yaw)];
function upv() { const f = fwd(), r = rightv(); return [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]]; }
const add = (a, b, k) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const eye = () => S.mode === "fly" ? S.t : add(S.t, fwd(), -S.d);
const FOV = 60 * Math.PI / 180;
function frame() {
  const e = eye(), f = fwd(), r = rightv(), u = upv(), w = gl.canvas.width, h = gl.canvas.height;
  const k = 1 / Math.tan(FOV / 2), near = S.mode === "fly" ? 0.1 : Math.max(0.1, S.d * 0.01), far = 12000;
  return { e, f, r, u, w, h, k, ax: k * h / w, near, far,
    m: new Float32Array([r[0] * k * h / w, u[0] * k, f[0] * (far + near) / (far - near), f[0], r[1] * k * h / w, u[1] * k, f[1] * (far + near) / (far - near), f[1],
      r[2] * k * h / w, u[2] * k, f[2] * (far + near) / (far - near), f[2], 0, 0, -2 * far * near / (far - near), 0]) };
}
function project(F, p) {
  const v = sub(p, F.e), z = dot(v, F.f);
  if (z < F.near) return null;
  return [(dot(v, F.r) * F.ax / z * 0.5 + 0.5) * F.w, (0.5 - dot(v, F.u) * F.k / z * 0.5) * F.h, z];
}

const gl = $("gl").getContext("webgl2", { antialias: true, preserveDrawingBuffer: false, powerPreference: "high-performance" });
function fail(text) { $("none").textContent = text; $("none").style.display = "block"; }
$("none").onclick = () => { $("none").style.display = "none"; };
if (!gl) { fail("This browser has no WebGL2, so the map can't be drawn."); throw new Error("no WebGL2"); }
function program(vs, fs) {
  const p = gl.createProgram();
  for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
    const s = gl.createShader(type); gl.shaderSource(s, "#version 300 es\nprecision highp float;\n" + src); gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    gl.attachShader(p, s);
  }
  gl.bindAttribLocation(p, 0, "a"); gl.bindAttribLocation(p, 1, "c"); gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  return new Proxy({ p }, { get: (o, n) => n === "p" ? o.p : (n in o ? o[n] : (o[n] = gl.getUniformLocation(p, n))) });
}
const hex = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255);
const vec = c => `vec3(${hex(c).map(v => v.toFixed(3)).join(",")})`;
const PM = program(`in vec4 a; uniform mat4 m; uniform vec3 lo, step_, e; out vec3 v; out float y; flat out int fl;
void main() { vec3 w = lo + a.xyz * step_; v = w - e; y = w.y; fl = int(a.w + 0.5); gl_Position = m * vec4(v, 1.0); }`,
`in vec3 v; in float y; flat in int fl; uniform float cut, flo; uniform int walls; out vec4 o;
void main() {
  if (y > cut || y < flo) discard;
  int s = fl & 3;
  vec3 n = normalize(cross(dFdx(v), dFdy(v))); if (dot(n, v) > 0.0) n = -n;
  float lit = 0.45 + 0.55 * abs(dot(n, normalize(vec3(0.35, 0.8, 0.5))));
  float up = gl_FrontFacing ? n.y : -n.y;
  int kind = s == 0 ? ${WALL_BIT.soft} : (fl & 32) != 0 ? ${WALL_BIT.hidden} : (fl & 16) != 0 ? ${WALL_BIT.climb} : s == 2 ? ${WALL_BIT.unknown} : (fl & 4) != 0 ? ${WALL_BIT.moves}
    : up > 0.766 ? ${WALL_BIT.floor} : up > 0.3 ? ${WALL_BIT.steep} : up < -0.3 ? ${WALL_BIT.ceiling} : ${WALL_BIT.wall};
  if ((walls & kind) == 0 || (up < -0.3 && (walls & ${WALL_BIT.ceiling}) == 0)) discard;
  vec3 c = up > 0.766 ? ${vec(WALLS.floor[1])} : up > 0.3 ? ${vec(WALLS.steep[1])} : up < -0.3 ? ${vec(WALLS.ceiling[1])} : ${vec(WALLS.wall[1])};
  if (kind == ${WALL_BIT.unknown}) c = mix(c, ${vec(WALLS.unknown[1])}, 0.7);
  else if (kind == ${WALL_BIT.moves}) c = mix(c, ${vec(WALLS.moves[1])}, 0.55);
  else if (kind == ${WALL_BIT.climb}) c = mix(c, ${vec(WALLS.climb[1])}, 0.7);
  else if (kind == ${WALL_BIT.hidden}) c = mix(c, ${vec(WALLS.hidden[1])}, 0.7);
  else if (kind == ${WALL_BIT.soft}) c = mix(c, ${vec(WALLS.soft[1])}, 0.5);
  float fog = clamp(length(v) / 3500.0, 0.0, 0.6);
  o = vec4(mix(c * lit, vec3(0.12, 0.14, 0.17), fog), 1.0);
}`);
const PP = program(`in vec3 a; in vec4 c; uniform mat4 m; uniform vec3 e; uniform float px; out vec3 col;
void main() { gl_Position = m * vec4(a - e, 1.0); gl_PointSize = px * (c.a > 0.75 ? 1.0 : c.a > 0.25 ? 0.6 : 1.7); col = c.rgb; }`,
`in vec3 col; uniform float alpha; out vec4 o; void main() { float d = length(gl_PointCoord - 0.5); if (d > 0.5) discard; o = vec4(d > 0.36 ? col * 0.2 : col, alpha); }`);
const PL = program(`in vec3 a; uniform mat4 m; uniform vec3 e; void main() { gl_Position = m * vec4(a - e, 1.0); }`, `out vec4 o; void main() { o = vec4(1.0, 1.0, 0.3, 1.0); }`);
const PB = program(`in vec3 a; in vec4 c; uniform mat4 m; uniform vec3 e; out vec3 col; void main() { gl_Position = m * vec4(a - e, 1.0); col = c.rgb; }`,
`in vec3 col; uniform float alpha; out vec4 o; void main() { o = vec4(col, alpha); }`);
const pointSet = () => {
  const p = { vao: gl.createVertexArray(), pos: gl.createBuffer(), col: gl.createBuffer(), n: 0 };
  gl.bindVertexArray(p.vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, p.pos); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, p.col); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.UNSIGNED_BYTE, true, 0, 0);
  return p;
};
const pts = pointSet(), ring = pointSet(), wire = pointSet();
const line = { vao: gl.createVertexArray(), buf: gl.createBuffer() };
gl.bindVertexArray(line.vao); gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
gl.bindVertexArray(null);

function boxSeen(F, c) {
  let l = 0, r = 0, t = 0, b = 0, n = 0;
  for (let i = 0; i < 8; i++) {
    const v = [c[i & 1 ? 5 : 2] - F.e[0], c[i & 2 ? 6 : 3] - F.e[1], c[i & 4 ? 7 : 4] - F.e[2]];
    const z = dot(v, F.f), x = dot(v, F.r) * F.ax, y = dot(v, F.u) * F.k;
    if (x < -z) l++; if (x > z) r++; if (y > z) t++; if (y < -z) b++; if (z < F.near) n++;
  }
  return l < 8 && r < 8 && t < 8 && b < 8 && n < 8;
}
function draw() {
  const F = frame();
  gl.viewport(0, 0, F.w, F.h); gl.clearColor(0.12, 0.14, 0.17, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.depthMask(true); gl.disable(gl.BLEND);
  let drawn = 0;
  if (S.look.mesh) {
    gl.useProgram(PM.p); gl.uniformMatrix4fv(PM.m, false, F.m); gl.uniform3fv(PM.e, F.e);
    gl.uniform1f(PM.cut, S.cutOn ? S.cut : 1e9); gl.uniform1f(PM.flo, S.cutOn && S.flOn ? S.fl : -1e9);gl.uniform1i(PM.walls, wallMask());
    for (const t of S.tiles) {
      const c = t.chunks.filter(k => boxSeen(F, k));
      if (!c.length) continue;
      gl.bindVertexArray(t.vao); gl.uniform3fv(PM.lo, t.lo); gl.uniform3fv(PM.step_, t.step);
      for (let i = 0; i < c.length;) {
        let n = c[i][1], j = i + 1;
        while (j < c.length && c[j][0] === c[i][0] + n) n += c[j++][1];
        gl.drawElements(gl.TRIANGLES, n, gl.UNSIGNED_INT, c[i][0] * 4); drawn += n / 3; i = j;
      }
    }
  }
  if (S.look.water && S.water && S.water.length) {
    gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, S.water, gl.DYNAMIC_DRAW);
    gl.vertexAttrib4f(1, 0.18, 0.62, 1.0, 1);
    gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.uniform1f(PB.alpha, 0.38); gl.drawArrays(gl.TRIANGLES, 0, S.water.length / 3);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  const s = S.rows[S.sel];
  if (s && s.was && s.s.includes("moved")) {
    gl.useProgram(PL.p); gl.uniformMatrix4fv(PL.m, false, F.m); gl.uniform3fv(PL.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([...s.was.p, ...s.p]), gl.DYNAMIC_DRAW);
    gl.disable(gl.DEPTH_TEST); gl.drawArrays(gl.LINES, 0, 2); gl.enable(gl.DEPTH_TEST);
  }
  const ties = linkLines(F, s);
  if (ties.length) {
    gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, ties, gl.DYNAMIC_DRAW); gl.vertexAttrib4f(1, 0.55, 0.85, 1, 1);
    gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    if (S.look.xray) { gl.disable(gl.DEPTH_TEST); gl.uniform1f(PB.alpha, 0.25); gl.drawArrays(gl.LINES, 0, ties.length / 3); gl.enable(gl.DEPTH_TEST); }
    gl.uniform1f(PB.alpha, 0.85); gl.drawArrays(gl.LINES, 0, ties.length / 3);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  const sbox = s ? selectedBoxLines(s) : null;
  if (sbox && sbox.length) {
    gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, sbox, gl.DYNAMIC_DRAW); gl.vertexAttrib4f(1, 1, 0.68, 0.2, 1);
    gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.disable(gl.DEPTH_TEST); gl.uniform1f(PB.alpha, 0.35); gl.drawArrays(gl.LINES, 0, sbox.length / 3); gl.enable(gl.DEPTH_TEST);
    gl.uniform1f(PB.alpha, 0.95); gl.drawArrays(gl.LINES, 0, sbox.length / 3);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  for (const [set, px] of [[wire, 0], [ring, 20], [pts, 11]]) {
    if (!set.n) continue;
    const G = px ? PP : PB, shape = px ? gl.POINTS : gl.LINES;
    gl.useProgram(G.p); gl.uniformMatrix4fv(G.m, false, F.m); gl.uniform3fv(G.e, F.e); if (px) gl.uniform1f(G.px, px * devicePixelRatio); gl.bindVertexArray(set.vao);
    if (S.look.xray) {
      gl.disable(gl.DEPTH_TEST); gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.uniform1f(G.alpha, 0.38); gl.drawArrays(shape, 0, set.n);
      gl.enable(gl.DEPTH_TEST); gl.depthMask(true); gl.disable(gl.BLEND);
    }
    gl.uniform1f(G.alpha, 1); gl.drawArrays(shape, 0, set.n);
  }
  gl.bindVertexArray(null);
  labels(F);
  return drawn;
}
const l2 = $("labels").getContext("2d");
function labels(F) {
  l2.clearRect(0, 0, F.w, F.h);
  S.drawnLabels = [];
  const boxOf = (r, p, strong) => {
    const [name, dim] = labelOf(r);
    if (!name) return null;
    l2.font = `${(strong ? 13 : 11) * devicePixelRatio}px system-ui, sans-serif`;
    const t = name + (r.s && !r.s.includes("edited") ? ` (${r.s.join(", ")})` : ""), w = l2.measureText(t).width, x = p[0] + 9 * devicePixelRatio, y = p[1] + 4 * devicePixelRatio;
    return { r, t, dim, strong, x, y, w };
  };
  const put = b => {
    l2.font = `${(b.strong ? 13 : 11) * devicePixelRatio}px system-ui, sans-serif`;
    l2.fillStyle = b.strong ? "#000d" : "#0008"; l2.fillRect(b.x - 3, b.y - 12 * devicePixelRatio, b.w + 6, 16 * devicePixelRatio);
    l2.fillStyle = b.dim ? (b.strong ? "#b8c0cc" : "#7d8794") : b.strong ? "#fff" : TAGS[b.r.col][1]; l2.fillText(b.t, b.x, b.y);
    S.drawnLabels.push({ text: b.t, dim: b.dim, strong: b.strong });
  };
  if (S.look.labels && S.map && S.label !== "none") {
    const near = [];
    for (const i of S.shown) { const r = S.rows[i]; if (visibleY(r)) { const p = project(F, r.p); if (p && p[2] < 60 && p[0] > 0 && p[0] < F.w && p[1] > 0 && p[1] < F.h) near.push([p, r, labelOf(r)[1] ? 1 : 0]); } }
    near.sort((a, b) => a[2] - b[2] || a[0][2] - b[0][2]);
    const taken = [];
    for (const [p, r] of near.slice(0, 150)) {
      if (taken.length >= 40) break;
      const b = boxOf(r, p, false);
      if (!b || taken.some(q => b.x < q.x + q.w + 8 && q.x < b.x + b.w + 8 && Math.abs(q.y - b.y) < 16 * devicePixelRatio)) continue;
      taken.push(b); put(b);
    }
  }
  for (const i of new Set([S.sel, S.hover])) {
    const r = S.rows[i]; if (!r || !S.shown.includes(i)) continue;
    const p = project(F, r.p); if (!p) continue;
    l2.strokeStyle = "#fff"; l2.lineWidth = 2 * devicePixelRatio; l2.beginPath(); l2.arc(p[0], p[1], 10 * devicePixelRatio, 0, 7); l2.stroke(); const b = boxOf(r, p, true); if (b) put(b);
  }
  if (S.multi && S.multi.size) {
    l2.strokeStyle = "#ff9f1a"; l2.lineWidth = 2.5 * devicePixelRatio;
    for (const mi of S.multi) {
      const mr = S.rows[mi]; if (!mr) continue;
      const mp = project(F, mr.p); if (!mp) continue;
      l2.beginPath(); l2.arc(mp[0], mp[1], 12 * devicePixelRatio, 0, 7); l2.stroke();
    }
  }
  drawEnemyDots(F, l2); drawGs(F, l2); drawSilver(F, l2); if (window.LogicEditor && window.LogicEditor.drawUncovered) window.LogicEditor.drawUncovered(F, l2); compass(F); drawLink(F);
  if (S.ground) { const p = project(F, S.ground); if (p) { l2.strokeStyle = "#ff0"; l2.lineWidth = 2 * devicePixelRatio; l2.beginPath(); l2.moveTo(p[0] - 9, p[1]); l2.lineTo(p[0] + 9, p[1]); l2.moveTo(p[0], p[1] - 9); l2.lineTo(p[0], p[1] + 9); l2.stroke(); } }
}
const AXES = [[[1, 0, 0], "+X", "#ff8080"], [[0, 1, 0], "+Y", "#9be38a"], [[0, 0, 1], "+Z", "#80b8ff"]];
function compass(F) {
  const k = devicePixelRatio, x = F.w - 140 * k, y = F.h - 60 * k;
  l2.fillStyle = "#0009"; l2.beginPath(); l2.arc(x, y, 52 * k, 0, 7); l2.fill();
  l2.font = `bold ${12 * k}px system-ui, sans-serif`; l2.textAlign = "center"; l2.textBaseline = "middle"; l2.lineWidth = 2 * k;
  for (const [a, name, colour] of AXES) {
    const [dx, dy] = axisOnScreen(F, a);
    l2.strokeStyle = l2.fillStyle = colour;
    l2.beginPath(); l2.moveTo(x, y); l2.lineTo(x + dx * 30 * k, y + dy * 30 * k); l2.stroke();
    if (Math.hypot(dx, dy) > 0.2) l2.fillText(name, x + dx * 41 * k, y + dy * 41 * k);
  }
  l2.textAlign = "left"; l2.textBaseline = "alphabetic";
}
const axisOnScreen = (F, a) => [dot(a, F.r), -dot(a, F.u)];
const inCut = y => !S.cutOn || (y <= S.cut + 2 && (!S.flOn || y >= S.fl - 2));
const visibleY = r => inCut(r.p[1]);

let dirty = true, last = 0;
const keys = new Set();
const touch = () => { dirty = true; };
function size() {
  const w = Math.max(1, Math.round($("view").clientWidth * devicePixelRatio)), h = Math.max(1, Math.round($("view").clientHeight * devicePixelRatio));
  for (const c of [$("gl"), $("labels")]) if (c.width !== w || c.height !== h) { c.width = w; c.height = h; dirty = true; }
}
function move(dt) {
  const k = { w: [0, 1], s: [0, -1], a: [-1, 0], d: [1, 0] };
  let x = 0, z = 0, y = 0;
  for (const n in k) if (keys.has(n)) { x += k[n][0]; z += k[n][1]; }
  if (keys.has("e")) y++; if (keys.has("q")) y--;
  if (!x && !y && !z) return;
  const v = (S.mode === "fly" ? 18 : Math.max(8, S.d * 0.6)) * (keys.has("shift") ? 5 : 1) * dt;
  const f = S.mode === "fly" ? fwd() : [-sin(S.yaw), 0, -cos(S.yaw)];
  S.t = add(add(add(S.t, f, z * v), rightv(), x * v), [0, 1, 0], y * v);
  changed();
}
function loop(now) {
  move(Math.min(0.1, (now - last) / 1000)); last = now; size();
  if (dirty) { dirty = false; const a = performance.now(); S.drawn = draw(); S.ms = performance.now() - a; status(); }
  requestAnimationFrame(loop);
}
function bench(n = 60) {
  size(); const px = new Uint8Array(4), t = []; let d = 0;
  for (let i = 0; i < n; i++) { const a = performance.now(); S.yaw += 0.0001; d = draw(); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); t.push(performance.now() - a); }
  t.sort((a, b) => a - b); dirty = true;
  return { frames: n, median_ms: +t[n >> 1].toFixed(2), worst_ms: +t[n - 1].toFixed(2), triangles: d, canvas: [gl.canvas.width, gl.canvas.height] };
}

function addTile(id, buf) {
  const dv = new DataView(buf);
  if (dv.getUint32(0, false) !== 0x4D565431) throw new Error("not a tile of the viewer");
  const ln = dv.getUint32(4, true), h = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 8, ln)));
  if (!h.tris) return null;
  const t = { id, lo: h.lo, step: h.step, chunks: h.chunks, tris: h.tris, v: new Uint16Array(buf, 8 + ln, h.verts * 4), ix: new Uint32Array(buf, 8 + ln + h.verts * 8, h.tris * 3),
    surfs: h.surfs || null, surfnote: h.surfnote || "", sf: h.surfs ? new Uint16Array(buf, 8 + ln + h.verts * 8 + h.tris * 12, h.tris) : null };
  t.vao = gl.createVertexArray(); t.vb = gl.createBuffer(); t.ib = gl.createBuffer();
  gl.bindVertexArray(t.vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, t.vb); gl.bufferData(gl.ARRAY_BUFFER, t.v, gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 4, gl.UNSIGNED_SHORT, false, 8, 0);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, t.ib); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, t.ix, gl.STATIC_DRAW);
  gl.bindVertexArray(null);
  return t;
}
function drop() { for (const t of S.tiles) { gl.deleteVertexArray(t.vao); gl.deleteBuffer(t.vb); gl.deleteBuffer(t.ib); } S.tiles = []; }
async function openMap(name, view, keep) {
  const seq = ++S.seq, began = performance.now();
  if (S.check && !keep) { const c = typeof P !== "undefined" && P.byName.get(S.check); if (!c || !c.maps.includes(name)) S.check = ""; }
  if (typeof svOnMapChange === "function") svOnMapChange("");
  if (window.LogicEditor && window.LogicEditor.onMapChange) window.LogicEditor.onMapChange("");
  if (window.EditorModes && window.EditorModes.onMapChange) window.EditorModes.onMapChange("");
  drop(); S.map = null; S.rows = []; S.shown = []; S.sel = S.hover = -1; S.ground = null; S.failed = []; S.empty = S.loaded = 0; S.loadMs = 0; S.wait = name; S.water = null; S.waterMap = "";
  $("card").style.display = $("none").style.display = "none"; listMaps(); rebuild(); absentShow();
  let m;
  try { m = await get("/api/map?name=" + encodeURIComponent(name)); } catch (e) { if (seq === S.seq) { S.wait = ""; fail(`${name} can't be shown: ${e.message}`); status(); } return; }
  if (seq !== S.seq) return;
  S.map = m; S.rows = m.rows; S.wait = "";
  for (const r of S.rows) { r.col = COLOUR_ORDER.find(t => r.tags.includes(t)); r.kind = kindOf(r.n); }
  kindCheck();
  const ps = S.rows.map(r => r.p), mid = k => { const v = ps.map(p => p[k]).sort((a, b) => a - b); return v.length ? v[v.length >> 1] : 0; };
  const st = S.rows.find(r => r.n === "StartPos");
  S.start = { t: st ? st.p.slice() : [mid(0), mid(1), mid(2)], d: 70, yaw: 0.6, pitch: -0.7, mode: "orbit" };
  Object.assign(S, view || S.start); S.t = S.t.slice();
  const ys = ps.map(p => p[1]).sort((a, b) => a - b);
  S.lo = ys.length ? ys[0] - 5 : 0; S.hi = ys.length ? ys[ys.length - 1] + 20 : 100;
  if (!(S.cutOn && S.cut >= S.lo && S.cut <= S.hi)) { S.cutOn = false; S.cut = S.hi; }
  if (!(S.cutOn && S.flOn && S.fl >= S.lo && S.fl < S.cut)) { S.flOn = false; S.fl = S.lo; }
  cutShow(); rebuild(); showMods(); notes(); absentShow(); modeShow(); changed();
  if (typeof svOnMapChange === "function") svOnMapChange(m.name);
  if (window.LogicEditor && window.LogicEditor.onMapChange) window.LogicEditor.onMapChange(m.name);
  if (window.EditorModes && window.EditorModes.onMapChange) window.EditorModes.onMapChange(m.name);
  const mid2 = t => t.tile && m.tiles.length > 1 ? Math.hypot(t.at[0] + 125 - S.t[0], t.at[2] + 125 - S.t[2]) : 0;
  const todo = m.tiles.slice().sort((a, b) => mid2(a) - mid2(b));
  const batch = m.tiles.length > 64 ? 8 : 4;
  const work = async () => {
    while (seq === S.seq && todo.length) {
      const ids = todo.splice(0, batch).map(t => t.id);
      let got;
      try { got = unpackTiles(await get(`/api/tiles?map=${encodeURIComponent(name)}&ids=${encodeURIComponent(ids.join(","))}`, "buffer")); }
      catch (e) { got = ids.map(id => ({ id, why: e.message })); }
      if (seq !== S.seq) return;
      for (const g of got) {
        if (g.why) S.failed.push(g.why);
        else { const x = addTile(g.id, g.buf); if (x) S.tiles.push(x); else S.empty++; }
        S.loaded++;
      }
      touch(); status();
    }
  };
  await Promise.all(Array.from({ length: PARALLEL }, work));
  if (seq !== S.seq) return;
  S.loadMs = performance.now() - began;
  if (!S.tiles.length) fail(`NO COLLISION FOR THIS MAP. Its actors are shown, its ground isn't. ${S.failed[0] || "The game's collision file holds no triangle."}`);
  else if (S.failed.length) fail(`ONLY PART OF THIS MAP'S GROUND IS SHOWN: ${S.failed.length} of its ${m.tiles.length} tiles can't be read. All its actors are shown. (Click to hide this.)`);
  notes(); touch(); status();
}
function absentShow() {
  const m = S.map && S.map.named, box = $("absent");
  if (!S.dataReady || !S.data.length) { box.style.display = "none"; return; }
  box.style.display = "block";
  const line = t => el("div", { textContent: t }), item = t => el("li", { textContent: t });
  const lines = [], rows = [];
  const g = m && m.logic;
  if (g) lines.push(line(g.known ? `${g.with} of ${g.with + g.without} data rows of this map have a logic entry, ${g.without} have none` : "The logic can't be read (see the notes): no check shows what it needs"));
  if (m) for (const a of m.absent) {
    const s = m.src[a.d];
    rows.push(item(`${a.f.filter(f => f !== "named").map(dataLabel).join(", ") || "OOTRR's own names"}: ${s.n}${s.v ? " (" + s.v + ")" : ""} [${s.k}, ${s.f}]${s.t ? " - " + s.t : ""}`));
  }
  const kinds = [...new Set(S.unmappable.map(u => u.k))];
  const un = k => el("ol", {}, ...S.unmappable.filter(u => k === undefined || u.k === k).map(u => item(`${u.f.filter(f => f !== "named").map(dataLabel).join(", ") || "OOTRR's own names"}: ${u.n} [${u.k}, ${u.file}]`)));
  const none = el("details", {}, el("summary", { textContent: `Not on any map (${S.unmappable.length})` }), el("div", { className: "soft", textContent: "These data rows have no actor and no map at all, so no map can show them. They are the same on every map." }),
    ...(kinds.length > 1 ? kinds.flatMap(k => [el("div", { className: "soft", textContent: `${k} (${S.unmappable.filter(u => u.k === k).length})` }), un(k)]) : [un()]));
  box.replaceChildren(el("summary", { textContent: `Named by the data, not placed on this map (${m ? m.absent.length : 0})` }),
    ...lines, ...(m ? (rows.length ? [el("ol", {}, ...rows)] : [line("none: every row of the data that belongs to this map has an actor on it")]) : [line("no map is open")]),
    none);
}
function notes() {
  const out = [...(S.notes || []), ...(S.map ? S.map.notes : [])];
  if (S.failed.length) out.unshift(`No collision for ${S.failed.length} of ${S.map.tiles.length} ${S.map.tiles.length > 1 ? "tiles" : "files"}: ${[...new Set(S.failed)].slice(0, 3).join(" | ")}`);
  if (S.empty) out.unshift(`${S.empty} of ${S.map.tiles.length} tiles hold no triangle`);
  if (S.boxesWhy) out.unshift(S.boxesWhy);
  const seen = S.rows.filter(r => r.m !== undefined).length, said = S.map ? S.map.totals.reduce((n, t) => n + t.rows, 0) : 0;
  if (seen !== said) out.unshift(`The comparison found ${said} OOTRR rows and ${seen} arrived: some are missing from the page`);
  $("notes").replaceChildren(...out.map(t => el("div", { textContent: t })));
  $("notesum").textContent = `Notes (${out.length})`; $("notebox").style.display = out.length ? "" : "none";
}

const markOf = r => { const n = ootrrNames(r), out = []; if (P.seedChecks && n.some(x => P.seedChecks.has(x))) out.push("check");
  if (P.reached && n.some(x => P.reached.has(x))) out.push("reach"); if (S.foundChecks && (n.some(x => S.foundChecks.has(x)) || dataRows(r).some(s => S.foundChecks.has(`${s.k}:${r.h}`)))) out.push("got"); return out; };
const modOn = i => S.modon[i] !== false;
function kindCheck() {
  const base = S.rows.filter(r => r.tags.includes("base")), seen = {};
  for (const r of base) seen[r.kind] = (seen[r.kind] || 0) + 1;
  const sum = KINDS.reduce((s, k) => s + (seen[k.id] || 0), 0);
  S.kindSum = { rows: base.length, sum, ok: sum === base.length };
  if (!S.kindSum.ok) console.warn(`mapview: the sub-type counts add up to ${sum}, but the map has ${base.length} game actors`, seen);
  else console.info(`mapview: sub-type counts add up to ${sum} of ${base.length} game actors`);
}
function rowTags(r) {
  const nf = [...(r.nf || []), ...markOf(r)], own = r.tags.map(t => t === "base" ? kindTag(r.kind) : t);
  if (r.m !== undefined) return modOn(r.m) ? [...own, ...nf] : [];
  if ((r.by || []).some(modOn)) return [];
  return Object.keys(r.gate || {}).some(i => modOn(+i)) ? [...own, "gate", ...nf] : [...own, ...nf];
}
const isData = t => !(t in TAGS) && !isKindTag(t);
function fillSet(set, pos, col) {
  gl.bindBuffer(gl.ARRAY_BUFFER, set.pos); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(pos), gl.DYNAMIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER, set.col); gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(col), gl.DYNAMIC_DRAW);
  set.n = pos.length / 3;
}
const isEnemy = n => n.startsWith("Enemy_");
const searchText = r => {
  const names = ootrrNames(r), src = dataRows(r);
  return [r.n, r.h, r.check, kindLabel(r.kind), r.was && r.was.n, labelOf(r)[0], ...names, ...names.map(placedItem), ...src.flatMap(s => [s.n, s.o])].filter(Boolean).join("\n").toLowerCase();
};
const isArea = n => n === "Area" || n.endsWith("Area") || n.startsWith("Area") || n.includes("AirWall");
function areaBox(r) {
  if (!r || !r.sc || r.sc.length !== 3 || !isArea(r.n)) return null;
  const [sx, sy, sz] = r.sc.map(v => Math.max(0.25, Math.abs(v)));
  return [[-sx, -sy, -sz], [sx, sy, sz]];
}
function selectedBoxLines(r) {
  const b = areaBox(r) || enemyBox(r);
  return b ? new Float32Array(boxLines(r, b)) : null;
}
function enemyBox(r) {
  const b = S.boxes; if (!b || !isEnemy(r.n)) return null;
  const own = r.m !== undefined && b.mods[r.m]; return (own && own[r.n]) || b.game[r.n] || null;
}
function emKindBox(kind) {
  const b = S.boxes;
  if (b && b.game && b.game[kind]) return b.game[kind];
  const k = EM.kinds && EM.kinds.find(x => x.kind === kind);
  if (k && k.base && b && b.game && b.game[k.base]) return b.game[k.base];
  if (k && k.radius > 0 && k.height > 0) return [[-k.radius, 0, -k.radius], [k.radius, k.height, k.radius]];
  return null;
}
function turned(v, r) {
  const [cx, cy, cz] = r.map(cos), [sx, sy, sz] = r.map(sin);
  const y1 = cx * v[1] - sx * v[2], z1 = sx * v[1] + cx * v[2], x2 = cy * v[0] + sy * z1, z2 = cy * z1 - sy * v[0];
  return [cz * x2 - sz * y1, sz * x2 + cz * y1, z2];
}
const EDGES = [0, 1, 2, 3].flatMap(i => [[i, i | 4]]).concat([0, 1, 4, 5].map(i => [i, i | 2]), [0, 2, 4, 6].map(i => [i, i | 1]));
function boxLines(r, b) {
  const at = [0, 1, 2, 3, 4, 5, 6, 7].map(i => add(r.p, turned([b[i & 1][0], b[i >> 1 & 1][1], b[i >> 2][2]], r.r && r.r.length === 3 ? r.r : [0, 0, 0]), 1));
  return EDGES.flatMap(([i, j]) => [...at[i], ...at[j]]);
}
async function needBoxes() {
  if (S.boxes || S.boxesBusy || !S.dataReady) return;
  const seq = S.gameSeq; S.boxesBusy = true; S.boxesWhy = "";
  try { const b = await get("/api/boxes"); if (seq === S.gameSeq) S.boxes = b; } catch (e) { if (seq === S.gameSeq) { S.boxes = { game: {}, mods: [] }; S.boxesWhy = `The enemies' sizes can't be read, so no box is drawn: ${e.message}`; } }
  S.boxesBusy = false;
  if (seq !== S.gameSeq) return needBoxes();
  notes(); rebuild();
}
async function needWater() {
  if (!S.map || S.waterBusy || S.waterMap === S.map.name) return;
  const name = S.map.name;
  S.waterBusy = true;
  try {
    const j = await get("/api/water?map=" + encodeURIComponent(name) + "&mesh=1");
    if (S.map && S.map.name === name) {
      S.water = Array.isArray(j.tris) && j.tris.length ? new Float32Array(j.tris) : new Float32Array(0);
      S.waterMap = name;
      touch();
    }
  } catch (_) {
    if (S.map && S.map.name === name) { S.water = new Float32Array(0); S.waterMap = name; }
  } finally {
    S.waterBusy = false;
  }
}
function rebuild() {
  if (S.look.boxes) needBoxes();
  if (S.look.water) needWater();
  const n = Object.fromEntries(allKeys().map(k => [k, 0])), tot = { ...n }, q = S.q.trim().toLowerCase(), pos = [], col = [], rpos = [], rcol = [], rc = hex(NAMED_COLOUR), wpos = [], wcol = [];
  S.shown = []; let found = 0, unnamed = 0, above = 0, noBox = 0, byOrigin = 0;
  S.rows.forEach((r, i) => {
    const tags = rowTags(r); for (const t of tags) tot[t]++;
    if (q && !searchText(r).includes(q)) { if (tags.some(t => S.on[t])) unnamed++; return; }
    for (const t of tags) n[t]++;
    if (!tags.some(t => S.on[t])) return;
    if (emBuiltHidden(r, tags)) { byOrigin++; return; }
    if (!visibleY(r)) { above++; return; }
    found++; r.col = COLOUR_ORDER.find(t => tags.includes(t)) || "base"; S.shown.push(i);
    pos.push(...r.p); const c = hex(TAGS[r.col][1]); if (tags.includes("got")) { c[0] *= 0.45; c[1] *= 0.45; c[2] *= 0.45; }
    col.push(c[0] * 255, c[1] * 255, c[2] * 255, r.col === "base" ? 128 : 255);
    if (S.look.boxes && S.boxes && !S.boxesWhy && isEnemy(r.n)) {
      const b = enemyBox(r);
      if (!b) noBox++; else { const l = boxLines(r, b); wpos.push(...l); for (let k = 0; k < l.length; k += 3) wcol.push(c[0] * 255, c[1] * 255, c[2] * 255, 255); }
    }
    if (S.look.areas && isArea(r.n)) {
      const ab = areaBox(r);
      if (ab) { const l = boxLines(r, ab); wpos.push(...l); for (let k = 0; k < l.length; k += 3) wcol.push(94, 200, 255, 190); }
    }
    if (tags.some(t => isData(t) && S.on[t])) { rpos.push(...r.p); rcol.push(rc[0] * 255, rc[1] * 255, rc[2] * 255, 255); }
  });
  if (S.look.boxes && S.boxes && !S.boxesWhy && EM.open && S.map && S.map.name === EM.name && !EM.why) {
    for (const r of EM.rows) {
      if (emOrigin(r) === "vanilla" || !emShown(r)) continue;
      const b = emKindBox(r.kind);
      if (!b) noBox++; else {
        const l = boxLines({ p: r.pos, r: [0, r.rot_y || 0, 0] }, b), c = hex(emColour(emOrigin(r)));
        wpos.push(...l); for (let k = 0; k < l.length; k += 3) wcol.push(c[0] * 255, c[1] * 255, c[2] * 255, 255);
      }
    }
  }
  fillSet(pts, pos, col); fillSet(ring, rpos, rcol); fillSet(wire, wpos, wcol);
  for (const k of allKeys()) {
    const e = $("n_" + k); if (!e) continue;
    e.textContent = S.map ? (q ? `${n[k]} / ${tot[k]}` : `${n[k]}`) + (absentOf(k) ? ` (+${absentOf(k)} not placed)` : "") : "";
    const dead = S.map && !tot[k] && !absentOf(k) && !S.mods.length && !(k === "got" && S.foundChecks), box = e.parentElement; if (box) box.style.display = dead ? "none" : "";
  }
  for (const g of document.querySelectorAll("#filters .kgroup")) { const ks = [...g.querySelectorAll("label")]; g.style.display = ks.length && ks.every(l => l.style.display === "none") ? "none" : ""; }
  $("qn").textContent = S.map ? (q ? `${found} of ${S.rows.length} actors shown` : `${found} actors shown`) + (unnamed ? `, ${unnamed} hidden by the search` : "") + (byOrigin ? `, ${byOrigin} hidden by the origin boxes` : "") + (S.map && EM.off.size && EM.name === S.map.name && EM.why && !EM.why.startsWith("loading") ? `, the origin boxes hide nothing: ${EM.why}` : "") + (above ? `, ${above} hidden outside the height slice` : "") + (noBox ? `, ${noBox} enemies with no box: no size found for them` : "") : "";
  touch();
}
function check(id, text, on, set, extra) {
  const i = el("input", { type: "checkbox", checked: on, id });
  i.addEventListener("change", () => { set(i.checked); i.blur(); changed(); });
  return el("label", {}, i, ...(extra || []), el("span", { textContent: text }));
}
const absentOf = k => S.map && S.map.named ? S.map.named.absent.filter(a => a.f.includes(k)).length : 0;
function showFilters() {
  const setAll = v => { for (const k of allKeys().filter(x => !FIXED.has(x))) { S.on[k] = v(k); const c = $("f_" + k); if (c) c.checked = S.on[k]; } rebuild(); changed(); };
  const buttons = () => {
    const d = el("div", { className: "row" });
    for (const [t, v] of [["Everything", () => true], ["Only interesting", k => isKindTag(k) ? KIND_BY_TAG[k].group === "Interesting" : k in TAGS], ["None", () => false], ["Only OOTRR", k => k === "ootrr"]]) {
      const b = el("button", { textContent: t }); b.addEventListener("click", () => setAll(v)); d.append(b);
    }
    return d;
  };
  const kindRow = k => {
    const t = kindTag(k.id), l = check("f_" + t, k.label, S.on[t], v => { S.on[t] = v; rebuild(); }, [el("span", { className: "dot" })]);
    l.querySelector(".dot").style.background = TAGS.base[1]; l.append(el("span", { className: "n", id: "n_" + t })); return l;
  };
  const kindGroups = () => [el("h4", { textContent: "The game's own actors, by kind" }), ...KIND_GROUPS.map(g => el("div", { className: "kgroup" }, el("h5", { textContent: g + (g === "Interesting" ? " (on by default)" : " (off by default)") }), ...KINDS.filter(k => k.group === g).map(kindRow)))];
  $("filters").replaceChildren(buttons(), ...kindGroups(), el("h4", { textContent: "OOTRR and other kinds" }), ...Object.keys(TAGS).filter(k => k !== "base" && !FIXED.has(k)).map(k => {
    const l = check("f_" + k, TAGS[k][0], S.on[k], v => { S.on[k] = v; rebuild(); }, [Object.assign(el("span", { className: "dot" }), {})]);
    l.querySelector(".dot").style.background = TAGS[k][1]; l.append(el("span", { className: "n", id: "n_" + k })); return l;
  }));
  $("dfilters").replaceChildren(...(S.data.length ? [
    el("div", { className: "soft", textContent: "Named by OOTRR's data (a green ring; shown with any of the switches above that are on). One actor can be in several." }),
    ...S.data.map(f => {
      const l = check("f_" + f.id, f.label, S.on[f.id], v => { S.on[f.id] = v; rebuild(); }, [Object.assign(el("span", { className: "dot" }), {})]);
      l.querySelector(".dot").style.cssText = `background:${NAMED_COLOUR};border-radius:50%`; l.title = f.why; l.append(el("span", { className: "n", id: "n_" + f.id })); return l;
    }),
    (() => { const b = el("button", { textContent: "Only what the data names" }); b.title = "Everything above off, every data filter on";
      b.addEventListener("click", () => setAll(k => isData(k))); return el("div", { className: "row" }, b); })()] : [el("div", { className: "soft", textContent: S.dataReady ? "The filters of the data files are NOT available: see Notes." : "connecting..." })]));
  $("look").replaceChildren(...Object.keys(LOOK).filter(k => k !== "mesh").map(k => check("l_" + k, LOOK[k][0], S.look[k], v => { S.look[k] = v; rebuild(); })));
  $("collision").replaceChildren(check("l_mesh", LOOK.mesh[0], S.look.mesh, v => { S.look.mesh = v; legendState(); rebuild(); }));
  $("legend").replaceChildren(...Object.keys(WALLS).map(k => {
    const l = check("w_" + k, WALLS[k][0], S.walls[k], v => { S.walls[k] = v; touch(); }, [el("span", { className: "dot" })]);
    l.querySelector(".dot").style.background = WALLS[k][1]; return l;
  }));
  legendState();
}
function legendState() {
  $("legend").className = S.look.mesh ? "" : "off";
  for (const i of $("legend").querySelectorAll("input")) i.disabled = !S.look.mesh;
}
function showMods() {
  $("modbox").style.display = S.mods.length ? "" : "none";
  if (!S.mods.length) return;
  const t = S.map ? S.map.totals : [];
  $("mods").replaceChildren(...S.mods.map((m, i) => {
    const l = check("m_" + i, m.name, modOn(i), v => { S.modon[i] = v; rebuild(); });
    const x = t[i]; l.append(el("span", { className: "n", textContent: x ? `+${x.added} moved ${x.moved} renamed ${x.changed} edited ${x.edited} -${x.removed}` : "" })); return l;
  }));
}
const cutFrac = v => (S.hi - v) / (S.hi - S.lo || 1);
function cutShow() {
  if (S.flOn && !(S.fl < S.cut)) { S.flOn = false; S.fl = S.lo; }
  const fl = S.flOn ? S.fl : S.lo, a = cutFrac(S.cut) * 100, b = cutFrac(fl) * 100;
  $("cuton").checked = S.cutOn; $("cutv").textContent = S.cutOn ? S.cut.toFixed(0) : "off"; $("cutfv").textContent = S.cutOn && S.flOn ? S.fl.toFixed(0) : "off";
  $("cutbox").className = S.cutOn ? (S.flOn ? "" : "nofl") : "off"; $("cuthi").textContent = S.hi.toFixed(0); $("cutlo").textContent = S.lo.toFixed(0);
  $("cuth").style.top = a + "%"; $("cutf").style.top = b + "%"; $("cutband").style.top = a + "%"; $("cutband").style.height = Math.max(0, b - a) + "%";
}
const cutDrag = { m: null };
const cutVal = e => { const b = $("cut").getBoundingClientRect(); return S.hi - Math.min(1, Math.max(0, (e.clientY - b.top) / (b.height || 1))) * (S.hi - S.lo); };
const cutGap = () => (S.hi - S.lo) * 0.01;
function cutSet(top, fl) {
  S.cutOn = true; S.cut = Math.min(S.hi, Math.max(S.lo, top));
  if (fl === null) S.flOn = false;
  else { S.fl = Math.max(S.lo, Math.min(fl, S.cut - cutGap())); S.flOn = S.fl > S.lo + cutGap() / 2; }
  cutShow(); rebuild(); changed();
}
$("cut").addEventListener("pointerdown", e => {
  if (e.button !== 0 || !(S.hi > S.lo)) return;
  const b = $("cut").getBoundingClientRect(), py = f => b.top + f * b.height, v = cutVal(e);
  const pt = py(cutFrac(S.cut)), pf = py(cutFrac(S.flOn ? S.fl : S.lo));
  const dt = Math.abs(e.clientY - pt), df = Math.abs(e.clientY - pf);
  let m;
  if (Math.min(dt, df) <= 7) m = dt < df || (dt === df && e.clientY < pt) ? "top" : "fl";
  else if (S.cutOn && S.flOn && e.clientY > pt && e.clientY < pf) m = "band";
  else m = e.clientY < pt || !S.flOn ? "top" : "fl";
  cutDrag.m = m; cutDrag.v0 = v; cutDrag.t0 = S.cut; cutDrag.f0 = S.flOn ? S.fl : S.lo; cutDrag.fon = S.flOn;
  $("cut").setPointerCapture(e.pointerId); e.preventDefault(); cutMove(e, true);
});
function cutMove(e, first) {
  if (!cutDrag.m) return;
  const v = cutVal(e);
  if (cutDrag.m === "top") cutSet(S.flOn ? Math.max(v, S.fl + cutGap()) : v, S.flOn ? S.fl : null);
  else if (cutDrag.m === "fl") cutSet(S.cutOn ? S.cut : S.hi, v);
  else if (!first) {
    const d = Math.max(S.lo - cutDrag.f0, Math.min(S.hi - cutDrag.t0, v - cutDrag.v0));
    S.cutOn = true; S.cut = cutDrag.t0 + d; S.fl = cutDrag.f0 + d; S.flOn = true; cutShow(); rebuild(); changed();
  }
}
$("cut").addEventListener("pointermove", e => cutMove(e, false));
$("cut").addEventListener("pointerup", () => { cutDrag.m = null; });
$("cut").addEventListener("pointercancel", () => { cutDrag.m = null; });
$("cuton").addEventListener("change", () => { S.cutOn = $("cuton").checked; cutShow(); rebuild(); changed(); });
$("q").addEventListener("input", () => { S.q = $("q").value; rebuild(); changed(); });
$("mapq").addEventListener("input", listMaps);
function listMaps() {
  const q = $("mapq").value.toLowerCase().split(/\s+/).filter(Boolean), now = S.map ? S.map.name : S.wait;
  const rows = S.maps.filter(m => q.every(w => (m.name + " " + m.area + " " + m.age).toLowerCase().includes(w)));
  $("maps").replaceChildren(...rows.map(m => {
    const d = el("div", { className: m.name === now ? "on" : "", title: m.variant ? `the same files as ${m.variant}` : m.area }, el("span", { textContent: m.name }), el("span", { textContent: m.age + (m.mods.length ? " *" : "") }));
    d.addEventListener("click", () => openMap(m.name)); return d;
  }));
  if (!rows.length) $("maps").textContent = S.maps.length ? "no map has that name" : "connecting...";
  const on = $("maps").querySelector(".on");
  if (on) $("maps").scrollTop = on.offsetTop - $("maps").offsetTop - 60;
}
function status() {
  if (!S.map) { $("status").textContent = S.wait ? `loading ${S.wait}...` : "pick a map"; return; }
  const total = S.map.tiles.length, e = eye();
  $("status").textContent = `${S.map.name}: ${S.loaded < total ? `loading ${S.loaded} of ${total}, ` : ""}${S.tiles.reduce((n, t) => n + t.tris, 0).toLocaleString("en")} triangles` +
    `${S.loadMs ? `, loaded in ${(S.loadMs / 1000).toFixed(1)} s` : ""} | ${S.shown.length} actors | camera ${e.map(v => v.toFixed(2)).join(", ")}`;
}

function hashText() {
  const n = v => +v.toFixed(3), p = new URLSearchParams();
  if (S.map) p.set("map", S.map.name);
  p.set("cam", [S.mode, ...S.t.map(n), n(S.d), n(S.yaw), n(S.pitch)].join(","));
  p.set("show", Object.keys(TAGS).filter(k => k !== "base" && !FIXED.has(k) && S.on[k]).join(","));
  p.set("kinds", KINDS.filter(k => S.on[kindTag(k.id)]).map(k => k.id).join(","));
  if (S.data.length) p.set("named", S.data.filter(d => S.on[d.id]).map(d => d.id).join(","));
  p.set("look", Object.keys(LOOK).filter(k => S.look[k]).join(","));
  p.set("walls", Object.keys(WALLS).filter(k => S.walls[k]).join(","));
  if (S.check) p.set("check", S.check);
  if (S.mods.length) p.set("mods", S.mods.map((m, i) => modOn(i) ? 1 : 0).join(""));
  if (S.cutOn && S.cut !== L.cut) p.set("cut", n(S.cut));
  if (S.cutOn && S.flOn) p.set("floor", n(S.fl));
  if (S.q) p.set("q", S.q);
  if (S.ltab !== "map") p.set("ltab", S.ltab);
  p.set("label", S.label);
  if (D.on) { p.set("tab", "deps"); if (D.root) p.set("dep", D.root); }
  return "#" + p;
}
let linkTimer = 0;
function changed() {
  touch();
  if (S.map && !linkTimer) linkTimer = setTimeout(() => {
    linkTimer = 0;
    if (S.map && (!window.DevTools || window.DevTools.currentTab() === "map")) history.replaceState(null, "", hashText());
  }, 300);
}
function readHash() {
  if (window.DevTools && window.DevTools.parseHashTab && window.DevTools.parseHashTab(location.hash) !== "map") {
    return { map: null, view: null };
  }
  const p = new URLSearchParams(location.hash.slice(1)), c = (p.get("cam") || "").split(",");
  if (p.has("show")) { const l = p.get("show").split(","); for (const k in TAGS) if (!FIXED.has(k)) S.on[k] = l.includes(k); if (!p.has("kinds")) for (const k of KINDS) S.on[kindTag(k.id)] = l.includes("base"); }
  if (p.has("kinds")) { const l = p.get("kinds").split(","); for (const k of KINDS) S.on[kindTag(k.id)] = l.includes(k.id); }
  S.dataOn = p.has("named") ? p.get("named").split(",") : [];
  for (const d of S.data) S.on[d.id] = S.dataOn.includes(d.id);
  if (p.has("look")) { const l = p.get("look").split(","); for (const k in LOOK) S.look[k] = l.includes(k); }
  if (p.has("walls")) { const l = p.get("walls").split(","); for (const k in WALLS) S.walls[k] = l.includes(k); }
  S.check = p.get("check") || "";
  D.want = p.get("tab") === "deps" ? p.get("dep") || "" : null;
  if (p.has("mods")) S.modon = [...p.get("mods")].map(v => v === "1");
  S.q = p.get("q") || ""; $("q").value = S.q;
  ltabShow(p.get("ltab"));
  S.label = Object.hasOwn(LABELS, p.get("label")) ? p.get("label") : "ootrr"; $("label").value = S.label;
  S.cutOn = p.has("cut") && isFinite(+p.get("cut")); if (S.cutOn) S.cut = +p.get("cut");
  S.flOn = S.cutOn && p.has("floor") && isFinite(+p.get("floor")); if (S.flOn) S.fl = +p.get("floor");
  const v = c.slice(1).map(Number);
  return { map: p.get("map"), view: v.length === 6 && v.every(isFinite) && ["orbit", "fly"].includes(c[0]) ? { mode: c[0], t: v.slice(0, 3), d: Math.max(0.5, v[3]), yaw: v[4], pitch: v[5] } : null };
}
function applyMapHash() {
  const h = readHash(); showFilters(); rebuild(); showMods();
  if (h.map && S.maps.length && (!S.map || h.map !== S.map.name)) openMap(h.map, h.view);
  else { if (h.view) { Object.assign(S, h.view); modeShow(); cutShow(); touch(); } if (S.sel >= 0) select(S.sel); }
}
$("label").append(...Object.entries(LABELS).map(([value, text]) => el("option", { value, textContent: "Names: " + text })));
$("label").addEventListener("change", () => { S.label = $("label").value; $("label").blur(); rebuild(); if (S.sel >= 0) select(S.sel); changed(); });
async function copy(text, b) {
  let ok = true;
  try { await navigator.clipboard.writeText(text); } catch {
    const a = el("textarea", { value: text }); document.body.append(a); a.select(); ok = document.execCommand("copy"); a.remove();
  }
  const was = b.dataset.t || b.textContent; b.dataset.t = was; b.textContent = ok ? "Copied" : "Couldn't copy: " + text; setTimeout(() => { b.textContent = was; }, 1500);
}

function pickActor(x, y) {
  const F = frame(); let best = -1, bd = 12 * devicePixelRatio, bz = 1e9;
  for (const i of S.shown) {
    const r = S.rows[i]; if (!visibleY(r)) continue;
    const p = project(F, r.p); if (!p) continue;
    const d = Math.hypot(p[0] - x, p[1] - y), k = (r.s && r.s.includes("removed") ? 4 : r.col === "base" ? 2 : 0) * devicePixelRatio;
    if (d + k < bd - 1 || (d + k < bd + 1 && p[2] < bz)) { best = i; bd = d + k; bz = p[2]; }
  }
  return best;
}
function pickGround(x, y) {
  const h = pickHit(x, y);
  return h ? h.at : null;
}
function pickHit(x, y) {
  const F = frame(), dx = (x / F.w * 2 - 1) / F.ax, dy = (1 - y / F.h * 2) / F.k, D = add(add(F.f, F.r, dx), F.u, dy), O = F.e;
  let best = 1e9, bn = null, bt = null, bk = -1;
  if (!S.look.mesh) return null;
  for (const t of S.tiles) for (const c of t.chunks) {
    let a = F.near, b = best;
    for (let k = 0; k < 3; k++) { const i = 1 / D[k], p = (c[2 + k] - O[k]) * i, q = (c[5 + k] - O[k]) * i; a = Math.max(a, Math.min(p, q)); b = Math.min(b, Math.max(p, q)); }
    if (!(a <= b)) continue;
    const P = k => { const j = t.ix[k] * 4; return [t.lo[0] + t.v[j] * t.step[0], t.lo[1] + t.v[j + 1] * t.step[1], t.lo[2] + t.v[j + 2] * t.step[2]]; };
    for (let k = c[0]; k < c[0] + c[1]; k += 3) {
      if ((t.v[t.ix[k] * 4 + 3] & 3) === 0 && !S.walls.soft) continue;
      const A = P(k), e1 = sub(P(k + 1), A), e2 = sub(P(k + 2), A), n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
      const den = dot(n, D); if (Math.abs(den) < 1e-12) continue;
      const s = dot(n, sub(A, O)) / den; if (s < F.near || s >= best) continue;
      const q = sub(add(O, D, s), A), d00 = dot(e1, e1), d01 = dot(e1, e2), d11 = dot(e2, e2), d20 = dot(q, e1), d21 = dot(q, e2), m = d00 * d11 - d01 * d01;
      const v = (d11 * d20 - d01 * d21) / m, w = (d00 * d21 - d01 * d20) / m;
      if (!(v >= -1e-6 && w >= -1e-6 && v + w <= 1 + 1e-6)) continue;
      if (!S.walls.ceiling && n[1] / Math.hypot(...n) < -0.3) continue;
      if (S.cutOn && (O[1] + D[1] * s > S.cut || (S.flOn && O[1] + D[1] * s < S.fl))) continue;
      best = s; bn = n; bt = t; bk = k;
    }
  }
  if (!(best < 1e9)) return null;
  const nl = Math.hypot(...bn) || 1, toward = dot(bn, D) > 0 ? -1 : 1;
  return { at: add(O, D, best), normal: bn.map(v => toward * v / nl), up: bn[1] / nl, fl: bt.v[bt.ix[bk] * 4 + 3], surf: bt.sf ? bt.surfs[bt.sf[bk / 3]] : null, surfnote: bt.surfnote };
}
function wallKind(fl, up) {
  const s = fl & 3;
  return s === 0 ? "soft" : fl & 32 ? "hidden" : fl & 16 ? "climb" : s === 2 ? "unknown" : fl & 4 ? "moves"
    : up > 0.766 ? "floor" : up > 0.3 ? "steep" : up < -0.3 ? "ceiling" : "wall";
}
const surfaceWord = up => up > 0.3 ? "Floor" : up < -0.3 ? "Ceiling" : "Wall";
function surfaceCard(h) {
  card("Surface", [], h.at, null, true); $("card").lastChild.remove();
  const sec = (head, rows) => { const dl = el("dl"); for (const [k, v] of rows) if (v) dl.append(el("dt", { textContent: k }), el("dd", { textContent: v })); return [el("h4", { textContent: head }), dl]; };
  const [mat, owner] = h.surf || [null, null];
  $("card").append(...sec("Surface", [["Surface", surfaceWord(h.up)], ["Class", WALLS[wallKind(h.fl, h.up)][0]], ["Material", mat], ["Owner", owner]]),
    ...(h.surfnote ? [el("div", { className: "soft", textContent: h.surfnote })] : []), ...sec("Position", [["Position", two(h.at)]]));
}
const two = p => p.map(v => v.toFixed(2)).join(", ");
const BIG = 160;
function rawBox(t) { return el("details", { className: "small" }, el("summary", { textContent: "logic text" }), el("code", { textContent: t })); }
function nodeEl(n) {
  if (n.loop) return el("div", { className: "leaf", textContent: `${n.n} (this word is part of its own meaning, so it is not opened again)` });
  const body = [];
  if (n.plain && n.plain !== n.n) body.push(n.plain.length > BIG
    ? el("details", { className: "small" }, el("summary", { textContent: "what it means (long)" }), el("div", { className: "mean", textContent: n.plain }))
    : el("div", { className: "mean", textContent: n.plain }));
  body.push(...n.kids.map(nodeEl));
  if (n.cut) body.push(el("div", { className: "leaf", textContent: "The words inside this one are not listed here." }));
  if (n.raw) body.push(rawBox(n.raw));
  if (!body.length) return el("div", { className: "leaf", textContent: n.n });
  return el("details", { className: "node" }, el("summary", { textContent: n.n }), el("div", { className: "body" }, ...body));
}
function pathBox(p, i, n) {
  const line = (t, className = "") => el("div", { textContent: t, className });
  const box = el("div", { className: "path" });
  if (n > 1) box.append(line(`Path ${i + 1} of ${n}`, "soft"));
  box.append(line(`Area: ${p.area}${p.scene && p.scene !== p.area ? ", in " + p.scene : ""}`));
  const tree = p.tree || [];
  if (p.parts && p.parts.length) box.append(line(p.all ? "Needs all of:" : "Needs one of:"), el("ol", {}, ...p.parts.map((t, k) => el("li", {}, tree[k] ? nodeEl({ ...tree[k], n: t }) : el("span", { textContent: t })))));
  else {
    box.append(line(p.plain === "nothing is needed" ? "Needs: nothing else" : p.plain ? `Needs: ${p.plain}` : "Needs: not explained, see the logic text"));
    if (tree[0] && tree[0].kids.length) box.append(...tree[0].kids.map(nodeEl));
  }
  if (p.when) box.append(line(`${p.when}`, "when"));
  if (p.note) box.append(line(p.note, "when"));
  if (p.unexplained.length) box.append(line(`Not explained: ${p.unexplained.join(", ")}`, "odd"));
  box.append(rawBox(p.rule));
  return box;
}
function needsOf(r) {
  const rows = dataRows(r);
  if (!rows.length) return null;
  const known = S.map.named.logic.known, seen = new Set(), out = [];
  for (const s of rows) {
    if (!s.l.length || seen.has(s.lk)) continue;
    seen.add(s.lk);
    out.push(el("h4", { textContent: `To get ${s.lk}` }), ...s.l.map((p, i) => pathBox(p, i, s.l.length)));
  }
  if (!out.length) out.push(el("h4", { textContent: "What it needs" }), el("div", { className: "odd", textContent: known ? "No logic for this location." : "The logic can't be read: see the notes." }));
  else out.push(el("div", { className: "soft", textContent: "How to get to the area has rules of its own, not shown here." }));
  return el("div", { id: "needs" }, ...out);
}
function card(title, rows, pos, needs, warp) {
  const dl = el("dl"); for (const [k, v] of rows) if (v !== "" && v !== undefined) dl.append(el("dt", { textContent: k }), el("dd", { textContent: v }));
  const b = el("button", { textContent: "Copy position", id: "copypos" }); b.addEventListener("click", () => copy(two(pos), b));
  const g = el("button", { textContent: "Go there" }); g.addEventListener("click", () => { if (S.mode === "fly") { S.t = add(pos, fwd(), -8); } else { S.t = pos.slice(); S.d = Math.min(S.d, 20); } changed(); });
  const c = el("button", { textContent: "Close" }); c.addEventListener("click", () => { S.sel = -1; S.ground = null; S.check = ""; $("card").style.display = "none"; changed(); });
  const enemyRow = rows.find(([k, v]) => (k === "Actor" || k === "Kind") && String(v || "").startsWith("Enemy_"));
  const enemyKind = enemyRow ? String(enemyRow[1]) : "";
  $("card").replaceChildren(el("b", { textContent: title }), el("div", { className: "row" }, b, g, c), ...(warp && !HOSTED && window.LONGSHOT_MOD ? [warpBox(pos, enemyKind)] : []), ...(needs ? [needs] : []), dl); $("card").style.display = "block";
}
const GROUP_WORDS = { ai: "AI group", same: "simultaneous group", far: "far-delete group" };
function linkedOf(r) {
  if (!r || !S.map || !r.h) return [];
  if (S.linked && S.linked.row === r && S.linked.rows === S.rows) return S.linked.list;
  if (S.hashAt !== S.rows) { S.hashAt = S.rows; S.byHash = new Map(); S.rows.forEach((q, i) => { if (q.h && !S.byHash.has(q.h)) S.byHash.set(q.h, i); }); }
  const out = new Map(), put = (h, k) => { if (h === r.h) return; const o = out.get(h) || { h, kinds: [] }; if (!o.kinds.includes(k)) o.kinds.push(k); out.set(h, o); };
  for (const l of r.links || []) put(l.h, l.d === "to" ? `${l.k}, this points at it` : `${l.k}, it points at this`);
  for (const g of r.groups || []) { const q = S.map.groups[g]; for (const h of q.m) put(h, `${GROUP_WORDS[q.k] || q.k}${q.n ? " " + q.n : ""}`); }
  const list = [...out.values()].map(o => ({ ...o, i: S.byHash.get(o.h) })).filter(o => o.i !== undefined);
  S.linked = { row: r, rows: S.rows, list };
  return list;
}
function linkLines(F, r) {
  if (!r || S.sel < 0) return new Float32Array(0);
  const v = [];
  for (const o of linkedOf(r)) {
    const b = S.rows[o.i].p, d = sub(b, r.p), len = Math.hypot(d[0], d[1], d[2]);
    if (len < 0.01) continue;
    const mid = add(r.p, d, 0.5), step = Math.max(0.05, Math.hypot(mid[0] - F.e[0], mid[1] - F.e[1], mid[2] - F.e[2]) * 0.012), n = Math.min(400, Math.ceil(len / step));
    for (let k = 0; k < n; k++) { const a = k * len / n, e = a + len / n * 0.4; v.push(r.p[0] + d[0] * a / len, r.p[1] + d[1] * a / len, r.p[2] + d[2] * a / len, r.p[0] + d[0] * e / len, r.p[1] + d[1] * e / len, r.p[2] + d[2] * e / len); }
  }
  return new Float32Array(v);
}
function linkedEl(r) {
  const list = linkedOf(r);
  if (!list.length) return null;
  const items = list.map(o => { const q = S.rows[o.i], b = el("button", { textContent: labelOf(q)[0] || q.n, title: "Select this actor" }); b.addEventListener("click", () => select(o.i)); return el("li", {}, b, el("span", { className: "soft", textContent: ` ${o.h}: ${o.kinds.join("; ")}` })); });
  const box = el("details", { id: "linked" }, el("summary", { textContent: `Linked actors (${list.length})` }), el("ol", {}, ...items));
  box.open = list.length <= 8;
  return box;
}
function select(i) {
  S.sel = i; S.ground = null; const r = S.rows[i];
  const src = S.map && S.map.named ? S.map.named.src : [], dlab = d => { const x = S.data.find(q => q.id === d); return x ? x.label + (x.setting ? ` (${x.setting})` : "") : d; };
  const title = labelOf(r)[0] || labelOf(r, "ootrr")[0], names = ootrrNames(r); S.check = names[0] || "";
  const logicName = names[0] || r.check || "";
  if (logicName && typeof lwSelect === "function") lwSelect({ kind: "location", id: logicName, label: logicName });
  const dropSummary = [r.drop ? `Drop__DropActor: ${r.drop}` : "", r.dtab ? `Drop__DropTable: ${r.dtab}` : "", r.dsub ? `Substitute: ${r.dsub}` : "", r.dchk ? `CheckActor: ${r.dchk}` : ""].filter(Boolean).join("\n");
  card(title, [["game's name", title !== r.n ? r.n : ""], ["hash", r.h || "none in the file"],["position", two(r.p) + (r.nopos ? " (none in the file)" : "")], ["base drop", dropSummary], ["category", rowTags(r).filter(t => !isData(t)).map(tagLabel).join("; ")],
    ["named by the data", (r.dn || []).map(d => { const s = src[d]; return `${s.f}: ${s.n}${s.o && s.o !== s.n ? " / " + s.o : ""}${s.v ? " (vanilla: " + s.v + ")" : ""} [${s.k}]${s.t ? " - " + s.t : ""}${s.u ? " - the data has no logic location for it" : ""}`; }).join("\n")],
    ["data filters", (r.nf || []).map(dlab).join("\n")],
    ["mod", r.m !== undefined ? S.mods[r.m].name : "none (the game's own)"], ["what it does", r.s ? r.s.join(", ") : ""],
    ["was at", r.was && r.s.includes("moved") ? two(r.was.p) : ""], ["was named", r.was && r.was.n !== r.n ? r.was.n : ""], ["changed", (r.keys || []).join(", ")],
    ["gate", rowTags(r).includes("gate") ? r.gatename : ""], ["check", r.check], ["file", r.f], ["turn", r.r ? r.r.join(", ") : ""], ["size", enemyBox(r) ? enemyBox(r)[1].map((v, i) => (v - enemyBox(r)[0][i]).toFixed(2)).join(" by ") : ""]], r.p, needsOf(r));
  const lines = stateLines(names); if (lines.length) $("card").querySelector(".row").after(...lines);
  $("card").querySelector(".row").append(...copies(names[0], r.h, r.p));
  if (window.DevTools) {
    const nav = el("div", { className: "row dt-navrow" });
    for (const gi of r.groups || []) {
      const g = S.map && S.map.groups && S.map.groups[gi];
      if (!g || g.k !== "ai") continue;
      const b = el("button", { className: "dt-linkbtn", textContent: "Graph: " + (g.n || "AiGroup") });
      b.addEventListener("click", () => window.DevTools.openGraph("", { hash: g.h, logic: g.n, map: S.map.area, actorHash: r.h }));
      nav.append(b);
    }
    if (r.n) {
      const bp = el("button", { className: "dt-linkbtn", textContent: isEnemy(r.n) ? "Graph: Enemy Pack / AI" : "Graph: Actor Pack" });
      bp.addEventListener("click", () => window.DevTools.openGraphKind(r.n));
      nav.append(bp);
    }
    if (isEnemy(r.n)) {
      const bd = el("button", { className: "dt-linkbtn", textContent: "Data: Placements" });
      bd.addEventListener("click", () => window.DevTools.openData("placements", r.h || r.n));
      nav.append(bd);
    } else if (r.h && (r.groups || []).length) {
      const bd = el("button", { className: "dt-linkbtn", textContent: "RomFS: AiGroups" });
      bd.addEventListener("click", () => window.DevTools.openRomfs("groups", S.map ? S.map.name : ""));
      nav.append(bd);
    }
    if (nav.childNodes.length) $("card").querySelector(".row").after(nav);
  }
  const lk = linkedEl(r); if (lk) $("card").append(lk);
  if (window.CrossMap && window.CrossMap.attachCard && S.map && r.h) {
    window.CrossMap.attachCard($("card"), S.map.name, r);
  }
  changed();
}
async function refreshMapActors(keepHash) {
  if (!S.map) return;
  const name = S.map.name;
  try {
    const [m, sj] = await Promise.all([
      get("/api/map?name=" + encodeURIComponent(name)),
      get("/api/search").catch(() => null)
    ]);
    if (!S.map || S.map.name !== name) return;
    S.map.named = m.named;
    S.map.rows = m.rows;
    S.rows = m.rows;
    for (const r of S.rows) { r.col = COLOUR_ORDER.find(t => r.tags.includes(t)); r.kind = kindOf(r.n); }
    kindCheck();
    if (sj && sj.checks && typeof P !== "undefined") {
      P.checks = sj.checks;
      P.byName = new Map(sj.checks.map(c => [c.n, c]));
      if (typeof showFound === "function") showFound();
    }
    rebuild();
    absentShow();
    if (window.LogicEditor && window.LogicEditor.onMapActorsRefreshed) window.LogicEditor.onMapActorsRefreshed();
    if (keepHash) {
      const idx = S.rows.findIndex(r => r.h === String(keepHash));
      if (idx >= 0) select(idx);
    }
  } catch (e) {
    fail(`Map reload failed: ${e.message}`);
  }
}
function updateMultiBar() {
  const bar = $("msel-bar"), cnt = $("msel-cnt");
  if (!bar || !cnt) return;
  const n = S.multi ? S.multi.size : 0;
  bar.style.display = n ? "inline-flex" : "none";
  cnt.textContent = n + " selected";
}
function clearMulti() { if (S.multi) S.multi.clear(); updateMultiBar(); touch(); }
if ($("msel-clear")) $("msel-clear").addEventListener("click", clearMulti);
if ($("msel-edit")) $("msel-edit").addEventListener("click", () => {
  const hashes = [...S.multi].map(i => S.rows[i] && S.rows[i].h).filter(Boolean);
  if (hashes.length && window.DevTools) window.DevTools.openLogic({ sub: "edit", hashes });
});
function click(x, y, shift) {
  const i = pickActor(x, y);
  if (i >= 0) {
    if (shift && S.multi) {
      if (S.multi.has(i)) S.multi.delete(i); else S.multi.add(i);
      updateMultiBar(); touch();
      return;
    }
    return select(i);
  }
  const h = pickHit(x, y), g = h ? h.at : null; S.sel = -1; S.ground = g;
  if (h) surfaceCard(h); else $("card").style.display = "none";
  touch();
}

let drag = null;
const C = $("gl"), at = e => { const b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
C.addEventListener("contextmenu", e => e.preventDefault());
C.addEventListener("pointerdown", e => { C.focus(); try { C.setPointerCapture(e.pointerId); } catch {} drag = { x: e.clientX, y: e.clientY, far: 0, pan: e.button !== 0 || e.shiftKey, b: e.button }; });
C.addEventListener("pointermove", e => {
  if (!drag) { const i = pickActor(...at(e)); if (i !== S.hover) { S.hover = i; touch(); } return; }
  const dx = e.clientX - drag.x, dy = e.clientY - drag.y; drag.x = e.clientX; drag.y = e.clientY; drag.far += Math.abs(dx) + Math.abs(dy);
  if (drag.far < 4) return;
  if (drag.pan) { const k = (S.mode === "fly" ? 20 : S.d) * 2 * Math.tan(FOV / 2) / C.clientHeight; S.t = add(add(S.t, rightv(), -dx * k), upv(), dy * k); }
  else { const k = S.mode === "fly" ? 0.003 : 0.006; S.yaw -= dx * k; S.pitch = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, S.pitch - dy * k)); }
  changed();
});
C.addEventListener("pointerup", e => { if (drag && drag.far < 4 && drag.b === 0 && !gsClick(...at(e), e.shiftKey) && !svClick(...at(e), e.shiftKey) && !(window.LogicEditor && window.LogicEditor.uncoveredClick && window.LogicEditor.uncoveredClick(...at(e)))) click(...at(e), e.shiftKey); drag = null; });
C.addEventListener("pointercancel", () => { drag = null; });
C.addEventListener("wheel", e => {
  e.preventDefault(); const k = Math.sign(e.deltaY);
  if (S.mode === "fly") S.t = add(S.t, fwd(), -k * 6 * (e.shiftKey ? 5 : 1)); else S.d = Math.max(0.5, Math.min(6000, S.d * (k > 0 ? 1.15 : 1 / 1.15)));
  changed();
}, { passive: false });
function setMode(m) {
  if (m === S.mode) return;
  if (m === "fly") S.t = eye(); else S.t = add(S.t, fwd(), S.d);
  S.mode = m; modeShow(); changed();
}
function modeShow() { $("orbit").className = S.mode === "orbit" ? "on" : ""; $("fly").className = S.mode === "fly" ? "on" : ""; }
function topDown() { setMode("orbit"); S.yaw = 0; S.pitch = -Math.PI / 2; changed(); }
$("orbit").addEventListener("click", () => setMode("orbit"));
$("fly").addEventListener("click", () => setMode("fly"));
$("top").addEventListener("click", topDown);
$("reset").addEventListener("click", () => { if (S.start) { Object.assign(S, S.start); S.t = S.start.t.slice(); modeShow(); changed(); } });
$("link").addEventListener("click", () => { history.replaceState(null, "", hashText()); copy(location.href, $("link")); });
$("campos").addEventListener("click", () => copy(two(eye()), $("campos")));
const typing = e => e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement || Boolean(e.target && e.target.isContentEditable) || document.body.dataset.tab !== "map";
window.addEventListener("keydown", e => {
  if (typing(e) || e.ctrlKey || e.altKey || e.metaKey) return;
  const k = e.key.toLowerCase(); keys.add(k);
  if (e.repeat) return;
  move(0.03);
  if (k === "f") setMode(S.mode === "fly" ? "orbit" : "fly"); else if (k === "t") topDown(); else if (k === "r") $("reset").click();
});
window.addEventListener("keyup", e => keys.delete(e.key.toLowerCase()));
window.addEventListener("blur", () => keys.clear());
C.addEventListener("webglcontextlost", e => { e.preventDefault(); fail("The graphics card dropped this page. Reload it."); });

async function loadMaps() {
  S.dataReady = false; S.map = null; S.gameSeq++; S.boxes = null; S.boxesWhy = "";
  let r;
  try { r = await get("/api/maps"); } catch (e) { fail(`The list of maps can't be read: ${e.message}`); $("maps").textContent = "none"; return false; }
  S.maps = r.maps; S.mods = r.mods; S.notes = r.notes; S.data = [{ id: "check", setting: "", label: "Checks with these settings", why: "What the chosen settings or seed make a check" }, { id: "reach", setting: "", label: "Can be reached", why: "What the logic says can be reached with the chosen items" },
    { id: "got", setting: "", label: "Collected in the running game", why: "Needs a running game" }, ...r.named.filters.filter(f => !f.setting)]; S.unmappable = r.named.unmappable;
  $("source").textContent = `Names and rules from OOTRR ${r.source.text || "(commit not known)"}`;
  S.dataReady = true; for (const d of S.data) S.on[d.id] = (S.dataOn || []).includes(d.id);
  $("none").style.display = "none";
  showFilters(); listMaps(); showMods(); notes(); status(); absentShow(); rebuild();
  return true;
}
window.mapview = { S, bench, frame, project, inCut, touch, pickActor, pickGround, pickHit, openMap, refreshMapActors, two, labelOf, select, draw, hashText, applyMapHash };
