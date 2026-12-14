// logic-graphs.js: the page around the node graph viewer (node-graph.js): the list of AiGroups, filters, search, side panel, the address hash.
// Everything shown is computed from /data/logic-graphs/index.json and <map>.json (gate facts: gates.json). No innerHTML, no eval: data only ever becomes text.
//
// Gate links (for the later move of the old Gate graphs links onto this page). Both forms are read from the address hash:
//   #logic-graphs?gate=<gate id>   opens the map group that holds that gate; its section in the details card is open and scrolled to.
//                                  <gate id> is the full id (Map/Module), or a module name, or the tail of an id (the old page's rule, gate-graphs.js).
//   #logic-graphs?gm=<map>         the whole-map form of the old page (m=<map>): draws every gate of the map together (gates.json maps.<map>), boxes with the same id are one box.
//   #logic-graphs?gate=<id>&gv=1   draws that gate's own small role graph (gates.json gates.<id>), as the old Gate graphs tab did.
//   h=<role,role>                  in those two drawings: the roles hidden (trigger, enemy, counter, flag, event, door, chest, switch, timer, other).
(function () {
  'use strict';
  var BASE = '/data/logic-graphs/';
  function $(id) { return document.getElementById(id); }
  function h(tag, attrs) {
    var e = document.createElement(tag), a = attrs || {};
    Object.keys(a).forEach(function (k) { if (k === 'text') e.textContent = a[k]; else e.setAttribute(k, a[k]); });
    for (var i = 2; i < arguments.length; i++) { var c = arguments[i]; if (c === null || c === undefined) continue; e.appendChild(typeof c === 'string' ? document.createTextNode(c) : c); }
    return e;
  }
  function enc(s) { return encodeURIComponent(s); }
  function cut(s, n) { s = String(s); return s.length > n ? s.slice(0, n - 1) + '…' : s; }
  function val(v) { if (v === null || v === undefined) return ''; if (typeof v === 'object') return JSON.stringify(v); return String(v); }
  function fail(text) { $('cnt').textContent = 'No data'; var b = $('boot-error') || h('div', { id: 'boot-error', role: 'alert' }); b.textContent = text; document.body.insertBefore(b, document.body.firstChild); }
  function note(t) { $('note').textContent = t; clearTimeout(note.t); note.t = setTimeout(function () { $('note').textContent = ''; }, 5000); }

  // ---- state: the address hash when opened alone, the service manager's state when framed
  var KEYS = ['m', 'g', 'n', 'f', 'fm', 'fg', 'fe', 'ff', 'fk', 'fs', 'fd', 'fv', 'gate', 'gv', 'gm', 'q', 'nb', 'no', 'c', 'gd', 'h', 'd'];   // h = hidden file types (pack view) or hidden roles (a gate drawing), and d = "only what differs" of a kind's pack view (g=kind:<kind>); n there is a file's path
  function blank() { var o = {}; KEYS.forEach(function (k) { o[k] = ''; }); return o; }
  var S = blank(), lastSent = null;
  var framed = false; try { framed = window.parent !== window; } catch (e) { framed = false; }
  var inited = !framed;
  function ser(s) { var p = []; KEYS.forEach(function (k) { if ((s || S)[k]) p.push(k + '=' + enc(String((s || S)[k]).slice(0, 300))); }); return p.join('&'); }
  function parse(str) {
    var o = blank();
    String(str || '').split('&').forEach(function (p) { var i = p.indexOf('='); if (i < 1) return; var k = p.slice(0, i); if (!(k in o)) return; try { o[k] = decodeURIComponent(p.slice(i + 1)); } catch (e) { /* skip */ } });
    return o;
  }
  function post(m) { try { m.t = 'ootrr-table'; m.v = 1; window.parent.postMessage(m, '*'); } catch (e) { /* none */ } }
  var saveT, pushNext = false;
  function flush() {
    var s = ser(); if (s === lastSent) { pushNext = false; return; }
    if (framed) { if (!inited) return; lastSent = s; post({ op: 'state', s: s, push: pushNext }); pushNext = false; return; }
    lastSent = s;
    var u = s ? '#' + s : location.pathname + location.search;
    try { if (pushNext) history.pushState(null, '', u); else history.replaceState(null, '', u); } catch (e) { try { location.hash = s; } catch (e2) { /* none */ } }
    pushNext = false;
  }
  function save(push) { if (push) pushNext = true; clearTimeout(saveT); saveT = setTimeout(flush, 120); }

  // ---- data
  var IDX = null, GROUPS = [], BYKEY = {}, GATEOF = {}, GINFO = {}, MAPS = [], KINDS = [], CLASSES = [], CLSCOUNT = {}, FAMCOUNT = {};
  var CACHE = {};       // map -> Promise of the map file
  var DEEP = {};        // group key -> lowercased text of its nodes (filled while searching)
  var deepState = { started: false, done: 0, total: 0 };
  function getJson(path) {
    return fetch(path, { cache: 'no-cache' }).then(function (r) {
      return r.text().then(function (t) {
        var p = null; try { p = JSON.parse(t); } catch (e) { /* said below */ }
        if (!r.ok || p === null) throw new Error((p && p.error) || ('The server answered ' + r.status + ' for ' + path));
        return p;
      });
    });
  }
  function loadAi(kind) {   // the AI graphs of one enemy kind: { kind, graphs: { file: record } }, the same record shape as a map group
    var k = 'ai:' + kind;
    if (!CACHE[k]) { CACHE[k] = getJson(BASE + 'ai/' + enc(kind) + '.json').catch(function (e) { delete CACHE[k]; throw e; }); }
    return CACHE[k];
  }
  function loadSeq(file) {
    var k = 'seq:' + file;
    if (!CACHE[k]) { CACHE[k] = getJson('/api/graph/ainb?path=' + enc(file)).catch(function (e) { delete CACHE[k]; throw e; }); }
    return CACHE[k];
  }
  function loadEvFlow(file) {
    var k = 'evflow:' + file;
    if (!CACHE[k]) { CACHE[k] = getJson('/api/graph/eventflow?name=' + enc(file)).catch(function (e) { delete CACHE[k]; throw e; }); }
    return CACHE[k];
  }
  function loadMap(m) {
    if (!CACHE[m]) { CACHE[m] = getJson(BASE + enc(IDX.maps[m].file)).catch(function (e) { delete CACHE[m]; throw e; }); }
    return CACHE[m];
  }
  function recText(r) {
    var t = [];
    (r.nodes || []).forEach(function (n) {
      t.push(n.cls, n.short || '', n.id);
      if (n.actor) { t.push(n.actor.gyaml || '', n.actor.instance || ''); var d = n.actor.dynamic || {}; Object.keys(d).forEach(function (k) { t.push(k, val(d[k])); }); }
      Object.keys(n.params || {}).forEach(function (k) { t.push(k, val(n.params[k])); });
      (n.ins || []).concat(n.outs || []).forEach(function (p) { t.push(p.name); });
    });
    (r.frames || []).forEach(function (f) { t.push(f.file || ''); });
    (r.wires || []).forEach(function (w) { if (w.name) t.push(w.name); });
    Object.keys(r.gamedata || {}).forEach(function (k) { t.push(k); });
    return t.join(' ').toLowerCase();
  }
  function deepSearch() {   // reads every map file once (one at a time), keeps only the text, so the list can match nodes, flags, events and pins
    if (deepState.started) return; deepState.started = true; deepState.total = MAPS.length;
    var i = 0;
    function next() {
      if (i >= MAPS.length || i > 500) { deepState.done = MAPS.length; $('note').textContent = 'deep search ready: ' + MAPS.length + ' maps read'; applyFilters(); return; }
      var m = MAPS[i++];
      loadMap(m).then(function (f) {
        Object.keys(f.groups || {}).forEach(function (k) { DEEP[k] = recText(f.groups[k]); });
        if (!(m === S.m)) delete CACHE[m];   // keep in memory only the map in use
        deepState.done = i; $('note').textContent = 'deep search: ' + i + ' of ' + MAPS.length + ' maps read'; if (i % 4 === 0 && typeof Palette !== 'undefined') Palette.refresh(); next();
      }).catch(function (e) { $('note').textContent = 'deep search stopped at ' + m + ': ' + String(e && e.message || e); });
    }
    next();
  }

  // ---- the list
  var FAMS = ['ActorLogic', 'GameData', 'Operate', 'Hold/Trigger', 'other'];   // the filter's node families (family() below is the side panel's own word split)
  function famOf(c) {
    c = String(c || '');
    if (/^ActorLogic/.test(c)) return 'ActorLogic';
    if (/GameData/.test(c)) return 'GameData';
    if (/^Operate/.test(c)) return 'Operate';
    if (/^(Hold|Trigger)/.test(c)) return 'Hold/Trigger';
    return 'other';
  }
  function isDiff(g) {   // "differs from the original": a kind whose pack has a changed, added or removed member; an AI graph that is a changed or added member of a copy
    if (g.type === 'kind') { var d = g.differs; return !!(d && (d.changed || d.added || d.removed)); }
    if (g.type === 'ai') return g.differs === 'changed' || g.differs === 'added';
    return false;
  }
  function passes(g) {   // the Filters popover, for one index entry of any source (map logic, enemy kind, AI graph): the palette and the count both use it
    var t = g.type || 'map';
    if (t === 'gate' || t === 'gatemap') {   // a gate or a whole map: only the map and verdict filters know them (no enemy list, no node classes in the index entry)
      if (S.fs || S.fe || S.fd || S.fk || S.ff) return false;
      if (S.fm && g.map !== S.fm) return false;
      if (S.fv && !(t === 'gate' ? g.verdict === S.fv : !!(g.counts && g.counts[S.fv]))) return false;
      return true;
    }
    if (S.fs && S.fs !== t) return false;                                  // source
    if (S.fm && !(t === 'map' && g.map === S.fm)) return false;            // a map has only map logic
    if (S.fg && !(t === 'map' && g.gates && g.gates.length)) return false;
    if (S.fv && !(t === 'map' && (g.verdicts || []).indexOf(S.fv) >= 0)) return false;   // verdict: a group passes when one of its gates has it
    if (S.fe && !(t === 'map' ? (g.enemies && g.enemies[S.fe]) : g.kind === S.fe)) return false;
    if (S.fd && !isDiff(g)) return false;
    var cl = g.classes || {};
    if (S.fk && !cl[S.fk]) return false;                                   // node class: a group passes with a node of that class
    var ff = S.ff ? S.ff.split(',') : [];
    if (ff.length && !Object.keys(cl).some(function (c) { return ff.indexOf(famOf(c)) >= 0; })) return false;   // node families: any chosen one
    return true;
  }
  function entryOk(it) {   // a palette row {grp, key}: the filters, from the index entry it stands for
    if (it.grp === 'maps') return !(S.fg || S.fv || S.fe || S.fd || S.ff || S.fk) && (!S.fs || S.fs === 'map') && (!S.fm || S.fm === it.key);
    var g = BYKEY[it.key]; return !g || passes(g);
  }
  function enemySummary(g) { return Object.keys(g.enemies || {}).map(function (k) { return k + (g.enemies[k] > 1 ? ' x' + g.enemies[k] : ''); }).join(', '); }
  // the active filters: [{ label, clear() }] for the chips beside the Filters button
  var SRCNAME = { map: 'map logic', kind: 'enemy kinds', ai: 'AI graphs' };
  function activeFilters() {
    var out = [];
    function add(label, keys) { out.push({ label: label, keys: keys }); }
    if (S.fs) add('source: ' + (SRCNAME[S.fs] || S.fs), ['fs']);
    if (S.fm) add('map: ' + S.fm, ['fm']);
    if (S.fg) add('has a gate', ['fg']);
    if (S.fv) add('verdict: ' + S.fv, ['fv']);
    if (S.fd) add('differs from the original', ['fd']);
    if (S.fe) add('enemy: ' + S.fe, ['fe']);
    if (S.ff) add('families: ' + S.ff.split(',').join(', '), ['ff']);
    if (S.fk) add('class: ' + S.fk, ['fk']);
    return out;
  }
  function applyFilters() {   // after any change of a filter: the chips, the count, the palette's results
    var act = activeFilters(), box = $('achips'), n = 0;
    box.replaceChildren();
    act.forEach(function (f) {
      var c = h('span', { class: 'fchip', title: 'remove this filter', role: 'button', tabindex: '0' }, f.label + ' ', h('b', { text: '×' }));
      function drop() { f.keys.forEach(function (k) { S[k] = ''; }); syncControls(); applyFilters(); save(); }
      c.onclick = drop; c.onkeydown = function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); drop(); } };
      box.appendChild(c);
    });
    $('fbtn').textContent = 'Filters' + (act.length ? ' (' + act.length + ')' : '');
    GROUPS.forEach(function (g) { if (passes(g)) n++; });
    $('cnt').textContent = act.length ? n + ' of ' + GROUPS.length + ' entries pass' : GROUPS.length + ' entries';
    if (typeof Palette !== 'undefined') Palette.refresh();
    if (DR.open) drawerRender();
  }
  function fillSelects() {
    var fm = $('fm'), fe = $('fe');
    fm.replaceChildren(h('option', { value: '', text: 'all maps' })); fe.replaceChildren(h('option', { value: '', text: 'all enemy kinds' }));
    MAPS.forEach(function (m) { fm.appendChild(h('option', { value: m, text: m })); });
    KINDS.forEach(function (k) { fe.appendChild(h('option', { value: k, text: k })); });
    var fk = $('fk'); fk.replaceChildren(h('option', { value: '', text: 'any node class' }));
    CLASSES.forEach(function (c) { fk.appendChild(h('option', { value: c, text: (c || '(empty class name)') + ' (' + CLSCOUNT[c] + ' groups)' })); });
    drawFilterChips();
  }
  function drawFilterChips() {   // one chip per node family with the number of groups holding one; click toggles (any chosen family passes)
    var box = $('fchips'), on = S.ff ? S.ff.split(',') : [];
    box.replaceChildren();
    FAMS.forEach(function (f) {
      var c = h('span', { class: 'chip' + (on.indexOf(f) >= 0 ? ' on' : ''), text: f + ' ' + (FAMCOUNT[f] || 0), title: 'groups holding a node of the ' + f + ' family' });
      c.onclick = function () {
        var cur = S.ff ? S.ff.split(',') : [], i = cur.indexOf(f);
        if (i >= 0) cur.splice(i, 1); else cur.push(f);
        S.ff = FAMS.filter(function (x) { return cur.indexOf(x) >= 0; }).join(','); drawFilterChips(); applyFilters(); save();
      };
      box.appendChild(c);
    });
  }
  function syncControls() { $('fm').value = S.fm; $('fe').value = S.fe; $('fk').value = S.fk; $('fs').value = S.fs; $('fv').value = S.fv; drawFilterChips(); $('fg').checked = !!S.fg; $('fd').checked = !!S.fd; if ($('q') !== document.activeElement) $('q').value = S.q; }

  // ---- the graph
  var NG = NodeGraph.create($('svg'));
  var REC = null, nodeById = {}, frameById = {}, token = 0, selWire = null, famOff = {};
  var GVIEW = null;   // set while a gate's own graph or a whole map is drawn: { kind: 'gate' | 'map', id, stats }. REC is then the gates.json record in the viewer's own shape.
  function family(cls) { var m = /^[A-Z][a-z0-9]*/.exec(cls || ''); return m ? m[0] : String(cls || '?'); }
  function hue(s) { var x = 0; for (var i = 0; i < s.length; i++) x = (x * 31 + s.charCodeAt(i)) % 360; return x; }
  function eventNode(rec) {   // the first node that is an event request actor (its event is what a gate's logic fires), else the first node
    var ns = rec.nodes || [], i;
    for (i = 0; i < ns.length; i++) { var a = ns[i].actor; if (a && a.dynamic && a.dynamic.RequestEventName !== undefined) return ns[i].id; }
    for (i = 0; i < ns.length; i++) if (/Event/.test(ns[i].cls || '')) return ns[i].id;
    return ns.length ? ns[0].id : null;
  }
  function nbState() {
    var on = !GVIEW && (S.no === '1' || (S.no === '' && REC && (REC.nodes || []).length > 80));
    var n = Math.max(1, Math.min(30, parseInt(S.nb, 10) || 3));
    var c = S.c && nodeById[S.c] ? S.c : (REC ? eventNode(REC) : null);
    return { on: !!(on && c !== null && REC), n: n, c: c };
  }
  function applyNb() {
    var st = nbState(), count;
    if (!REC || PV.active() || GVIEW) return;   // a pack view and a gate drawing have no neighbourhood
    if (st.on) count = NG.setNeighbourhood(st.c, st.n); else count = NG.setNeighbourhood(null, null);
    $('nbon').checked = st.on; $('nbn').value = st.n;
    $('nbc').textContent = st.c !== null ? label(st.c) : '';
    $('nbnote').textContent = st.on ? count + ' of ' + (REC.nodes || []).length + ' boxes drawn' : (REC.nodes || []).length + ' boxes drawn (all)';
    if (S.n && nodeById[S.n]) NG.highlight(S.n);
  }
  function label(id) {
    if (GVIEW && nodeById[id]) return (nodeById[id].title || id) + ' [' + nodeById[id].cls + ']';
    if (nodeById[id]) return nodeById[id].cls + (nodeById[id].short ? ' (' + nodeById[id].short + ')' : '') + (isOurs(nodeById[id]) ? ' (ours)' : '') + ' #' + id;
    if (frameById[id]) return 'frame ' + frameById[id].file + ' #' + id;
    return String(id);
  }
  var PV = PackView.attach({   // the pack view of an enemy kind (packview.js)
    $: $, h: h, NG: NG, base: BASE, getJson: getJson, S: function () { return S; }, save: save, framed: function () { return framed; }, post: post,
    hint: function (t) { $('hint').textContent = t; }, note: note, side: function (p) { drawHead(); side(p); }, hasKind: function (id) { return !!(BYKEY[id] && BYKEY[id].type === 'kind'); },
    pickKind: function (id) { pickKind(id); }, openGraph: function (key) { if (BYKEY[key] || ensureAiEntry(key)) pickGroup(key); else note('No AI graph is listed for that file.'); }
  });
  function parseAiKey(k) {
    if (!k || String(k).slice(0, 3) !== 'ai:') return null;
    var rest = String(k).slice(3), i = rest.indexOf(':');
    if (i < 1 || i >= rest.length - 1) return null;
    return { kind: rest.slice(0, i), file: rest.slice(i + 1) };
  }
  function ensureAiEntry(k) {
    if (BYKEY[k]) return BYKEY[k];
    var p = parseAiKey(k);
    if (!p || !BYKEY[p.kind] || BYKEY[p.kind].type !== 'kind') return null;
    var e = { key: k, type: 'ai', kind: p.kind, file: p.file, title: p.file.replace(/^AI\//, ''), map: '', classes: {} };
    BYKEY[k] = e;
    return e;
  }
  function ensureEvFlowEntry(k) {
    if (BYKEY[k]) return BYKEY[k];
    if (!k || String(k).slice(0, 7) !== 'evflow:') return null;
    var name = String(k).slice(7);
    if (!name) return null;
    var e = { key: k, type: 'evflow', file: name, title: name, map: '', classes: {} };
    BYKEY[k] = e;
    return e;
  }
  function openEventFlow(name) {
    var clean = String(name || '').replace(/^evflow:/, '');
    if (!clean) return;
    var key = 'evflow:' + clean;
    ensureEvFlowEntry(key);
    pickGroup(key);
  }
  function openGroup(key, fresh) {
    var g = BYKEY[key] || ensureAiEntry(key) || ensureEvFlowEntry(key), my = ++token;
    if (/^g[mv]:/.test(key)) return openGateGraph(key, fresh);   // gm:<map> (whole map) or gv:<gate id> (the gate's own graph)
    GVIEW = null; document.body.classList.remove('gview');
    clearAiDiff(); closeGFind(); closePops();
    if (PV.isKey(key)) {   // the pack view of a kind: the same viewer, a record built from kinds.json
      return PV.open(PV.kindOf(key), function () { return my === token; }).then(function (rec) {
        if (my !== token || !rec) return;
        REC = rec; nodeById = {}; frameById = {}; famOff = {}; selWire = null;
        drawHead(); drawChips(); side(!!fresh); updateDiffBtn(); refreshOverlays();
      }).catch(function (e) { if (my === token) { REC = null; PV.leave(); drawHead(); fail(String(e && e.message || e)); } });
    }
    PV.leave();
    if (!g) { REC = null; NG.show(null, {}); drawHead(); drawChips(); side(); updateDiffBtn(); refreshOverlays(); return Promise.resolve(); }
    var isAi = g.type === 'ai', isSeq = g.type === 'seq', isEv = g.type === 'evflow';
    $('hint').textContent = 'loading ' + (isAi ? g.kind : (isSeq || isEv ? g.title || g.file : g.map)) + '...';
    var loader = isAi ? loadAi(g.kind) : isSeq ? loadSeq(g.file) : isEv ? loadEvFlow(g.file) : loadMap(g.map);
    return loader.then(function (f) {
      if (my !== token) return;
      REC = isAi ? ((f.graphs || {})[g.file] || null) : (isSeq || isEv) ? f : (f.groups[key] || null);
      nodeById = {}; frameById = {};
      if (REC) { (REC.nodes || []).forEach(function (n) { nodeById[n.id] = n; }); (REC.frames || []).forEach(function (fr) { frameById[fr.id] = fr; }); }
      if (!REC) { fail(isAi ? 'The AI file of ' + g.kind + ' has no graph ' + g.file : 'The map file ' + g.map + ' has no group ' + key); return; }
      $('hint').textContent = 'drag the background to pan, the wheel to zoom, a box to move it, a frame title to fold it, click a box or a wire for its fields';
      famOff = {}; selWire = null;
      var fold = S.f ? S.f.split(',').filter(function (x) { return !!frameById[x]; }) : [];
      NG.show(REC, { folded: fold });
      NG.setGameData(S.gd !== '0');
      if (S.n && !nodeById[S.n]) S.n = '';
      applyNb();
      drawHead(); drawChips(); side(!!fresh); updateDiffBtn(); refreshOverlays();
    }).catch(function (e) { if (my === token) fail(String(e && e.message || e)); });
  }
  // ---- a gate's own graph and a whole map (gates.json): the viewer draws the record as it is (nodes' cls = the role); the page adds the role colours,
  // the arrow labels and the role chips after each draw (the viewer itself is not edited). Roles hidden by a chip are left out of the record handed to the viewer.
  var ROLES = ['trigger', 'enemy', 'counter', 'flag', 'event', 'door', 'chest', 'switch', 'timer', 'other'];
  var ROLEWHAT = { trigger: 'a trigger volume or switch-like actor', enemy: 'an enemy', counter: 'an enemy counter', flag: 'a flag', event: 'an event', door: 'a door', chest: 'a chest', switch: 'a switch', timer: 'a timer', other: 'any other box' };
  function roleOf(c) { return ROLES.indexOf(c) >= 0 ? c : 'other'; }
  function hiddenRoles() { var o = {}; (S.h ? S.h.split(',') : []).forEach(function (r) { if (r) o[r] = true; }); return o; }
  function openGateGraph(key, fresh) {   // key: gm:<map> or gv:<gate id>; token was already moved on by openGroup
    var my = token, isMap = key.slice(0, 2) === 'gm', id = key.slice(3);
    PV.leave(); clearAiDiff();
    document.body.classList.add('gview');
    $('hint').textContent = 'loading gates...';
    return loadGates().then(function () {
      if (my !== token) return;
      var rec = (isMap ? GMAPS : GATES)[id];
      if (!rec) { REC = null; GVIEW = null; document.body.classList.remove('gview'); NG.show(null, {}); drawHead(); drawChips(); side(); updateDiffBtn(); refreshOverlays(); fail('gates.json has no ' + (isMap ? 'whole map ' : 'gate ') + id + ' (ootrr-devtools does not serve gate facts yet).'); return; }
      REC = rec; GVIEW = { kind: isMap ? 'map' : 'gate', id: id, stats: null, shown: [], drawn: null };
      nodeById = {}; frameById = {};
      (REC.nodes || []).forEach(function (n) { nodeById[n.id] = n; });
      famOff = {}; selWire = null;
      if (S.n && !nodeById[S.n]) S.n = '';
      $('hint').textContent = 'drag the background to pan, the wheel to zoom, a box to move it, click a box or an arrow for its fields; the role chips hide a kind of box';
      drawGate();
      drawHead(); drawChips(); side(!!fresh); updateDiffBtn(); refreshOverlays();
    }).catch(function (e) { if (my === token) fail(String(e && e.message || e)); });
  }
  function drawGate() {   // (re)draw the record without the hidden roles and their arrows
    var hid = hiddenRoles(), keep = {}, deg = {};
    var ns = (REC.nodes || []).filter(function (n) { if (hid[roleOf(n.cls)]) return false; keep[n.id] = true; return true; });
    var ws = (REC.wires || []).filter(function (w) { return keep[w.from[0]] && keep[w.to[0]]; });
    ws.forEach(function (w) { deg[w.from[0]] = true; deg[w.to[0]] = true; });
    var linked = ns.filter(function (n) { return deg[n.id]; }).length;
    GVIEW.shown = ws; GVIEW.drawn = S.h; GVIEW.stats = { boxes: ns.length, linked: linked, alone: ns.length - linked, arrows: ws.length };
    if (S.n && !keep[S.n]) S.n = '';
    selWire = null;
    NG.show(Object.assign({}, REC, { nodes: ns, wires: ws }), { folded: [] });
    if (S.n) NG.select(S.n);
    $('nbnote').textContent = ns.length + ' of ' + (REC.nodes || []).length + ' boxes drawn'; $('nbc').textContent = '';
    markGate();
  }
  function wireText(w) { return cut(w.name || '', 34) + (w.count > 1 ? ' (+' + (w.count - 1) + ')' : ''); }   // the "means" text, and "(+n)" for the n other links merged into the arrow
  function wireTip(w) { return (w.links && w.links.length ? w.links : [w]).map(function (x) { return (x.signal || '') + ' -> ' + (x.input || '') + (x.via && x.via.length ? '  via ' + x.via.join(' / ') : '') + '\n' + (x.means || w.name || ''); }).join('\n\n'); }
  function markGate() {   // classes on the boxes (gr-<role>), the arrows' labels and hover texts; run after every draw and every box move
    if (!GVIEW) return;
    var svg = $('svg'), gs = svg.querySelectorAll('g.ng-node:not([data-gr])'), i;
    for (i = 0; i < gs.length; i++) {
      var g = gs[i], n = nodeById[g.getAttribute('data-id')]; if (!n) continue;
      g.setAttribute('data-gr', '1'); g.classList.add('gr-' + roleOf(n.cls));
      var t = g.querySelector('title'); if (t) t.textContent = (n.title || n.id) + ' [' + n.cls + ']' + (n.params && n.params.actor ? '\n' + n.params.actor : '');
    }
    var ws = svg.querySelectorAll('g.ng-wires > g.ng-wire'), list = GVIEW.shown || [];
    if (ws.length !== list.length) return;
    var placed = [];
    for (i = 0; i < ws.length; i++) {
      var w = list[i], line = ws[i].querySelector('.ng-line'), tx = ws[i].querySelector('.gr-wl');
      if (!tx) {
        var hit = ws[i].querySelector('.ng-hit title'); if (hit) hit.textContent = wireTip(w);
        tx = document.createElementNS('http://www.w3.org/2000/svg', 'text'); tx.setAttribute('class', 'gr-wl'); tx.setAttribute('text-anchor', 'middle'); tx.textContent = wireText(w); ws[i].appendChild(tx);
      }
      if (line && line.getTotalLength) {
        try {
          var len = line.getTotalLength(), p = line.getPointAtLength(len / 2), lx = p.x, ly = p.y - 4, tries = 0;
          while (tries < 8 && placed.some(function (q) { return Math.abs(q[0] - lx) < 110 && Math.abs(q[1] - ly) < 14; })) {
            ly += (tries % 2 === 0 ? -1 : 1) * (Math.floor(tries / 2) + 1) * 14;
            tries++;
          }
          placed.push([lx, ly]);
          tx.setAttribute('x', lx); tx.setAttribute('y', ly);
        } catch (e) { /* no position */ }
      }
    }
  }
  var gobs = null;
  function watchGate() {   // the viewer redraws on re-layout and moves wires with a box: mark again
    if (gobs || typeof MutationObserver === 'undefined') return;
    gobs = new MutationObserver(function () { if (GVIEW) markGate(); });
    gobs.observe($('svg'), { childList: true, subtree: true, attributes: true, attributeFilter: ['d'] });
  }
  function drawRoleBar() {   // chips with counts: click hides or shows that role; the caption says how many boxes have no arrow in this view
    var bar = $('rolebar'); bar.replaceChildren();
    if (!GVIEW || !REC || PV.active()) { bar.hidden = true; return; }
    bar.hidden = false;
    var cnt = {}, hid = hiddenRoles();
    (REC.nodes || []).forEach(function (n) { var r = roleOf(n.cls); cnt[r] = (cnt[r] || 0) + 1; });
    bar.appendChild(h('span', { class: 'lab', text: 'roles' }));
    ROLES.forEach(function (r) {
      if (!cnt[r]) return;
      var c = h('span', { class: 'chip gr-' + r + (hid[r] ? ' off' : ''), role: 'button', tabindex: '0', 'data-role': r, text: r + ' ' + cnt[r], title: (hid[r] ? 'hidden: click to show. ' : 'click to hide. ') + ROLEWHAT[r] });
      function flip() { if (hid[r]) delete hid[r]; else hid[r] = true; S.h = ROLES.filter(function (x) { return hid[x]; }).join(','); drawGate(); drawRoleBar(); drawHead(); side(); save(); }
      c.onclick = flip; c.onkeydown = function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); flip(); } };
      bar.appendChild(c);
    });
    var st = GVIEW.stats; if (st && st.alone) bar.appendChild(h('span', { class: 'gcap', text: st.alone + ' boxes with no arrow in this view' }));
  }
  function pickGroup(key, gate) { var g = BYKEY[key]; recent('group', key); S.g = key; S.gate = gate || ''; S.gv = ''; S.gm = ''; S.m = g && g.map ? g.map : ''; S.n = ''; S.f = ''; S.c = ''; S.h = ''; S.d = ''; openGroup(key, true); save(true); }
  function pickKind(key) {   // an enemy kind opens its pack view (g=kind:<kind>); coming back from one of its AI graphs keeps the chips and "only what differs"
    var g = BYKEY[key]; if (!g || g.type !== 'kind') { note('No enemy kind ' + key + '.'); return; }
    var m = PV.recall(g.kind);
    S.g = 'kind:' + g.kind; S.gate = ''; S.m = ''; S.n = m.n; S.f = ''; S.c = ''; S.h = m.h; S.d = m.d; recent('kind', key); openGroup(S.g, true); save(true);
  }
  function pickResult(r) {   // from the palette
    if (r.grp === 'kind') return pickKind(r.key);
    if (r.grp === 'maps') { S.fm = r.key; syncControls(); applyFilters(); save(); return; }
    if (r.grp === 'gate') { var id = String(r.key).replace(/^gate:/, ''); if (GATEOF[id]) pickGroup(GATEOF[id], id); else note('No map logic group holds the gate ' + id + '.'); return; }   // as the gate= link does
    if (r.grp === 'gatemap') { var e = BYKEY[r.key]; if (e && e.map) openWholeMap(e.map); else note('No whole map ' + r.key + '.'); return; }
    pickGroup(r.key);
  }
  function openWholeMap(m) {   // the whole map: every gate of it together (gm=<map>)
    S.gm = m; S.gate = ''; S.gv = ''; S.g = ''; S.m = m; S.n = ''; S.f = ''; S.c = ''; S.h = ''; S.d = '';
    openGroup(viewKey(), true); save(true);
  }
  function openGateGraphOf(id) {   // a gate's own graph (gate=<id>&gv=1); g keeps the map logic group that holds it, for the way back
    S.gm = ''; S.gate = id; S.gv = '1'; S.g = GATEOF[id] || ''; S.m = BYKEY[S.g] ? (BYKEY[S.g].map || '') : (GINFO[id] && GINFO[id].map) || ''; S.n = ''; S.f = ''; S.c = ''; S.h = ''; S.d = '';
    openGroup(viewKey(), true); save(true);
  }
  function viewKey() { return S.gm ? 'gm:' + S.gm : (S.gate && S.gv === '1' ? 'gv:' + S.gate : S.g); }   // what is to be drawn: a whole map, a gate's own graph, or a group
  NG.onSelect(function (s) {
    if (PV.active()) { PV.select(s); side(!!s); save(); return; }
    if (!s) { S.n = ''; selWire = null; } else if (s.type === 'node') { S.n = s.item.id; selWire = null; } else { selWire = s.item; S.n = ''; }
    side(!!s); save();
  });
  NG.onFold(function (list) { S.f = list.join(','); save(); });
  function jump(id) {   // from the side panel: a node (centre the neighbourhood on it when one is on) or nothing for a frame
    if (!nodeById[id]) return;
    S.n = id; selWire = null;
    var st = nbState(); if (st.on) { S.c = id; applyNb(); } else NG.highlight(id);
    NG.select(id);
    if (typeof NG.focusNode === 'function') NG.focusNode(id);
    side(true); save(true);
  }

  // ---- the map link (the map-link skill: the Map entry's own address, map name, position, distance 6)
  var MAPBASE = null;
  function r3(v) { return Math.round(v * 1000) / 1000; }
  function mapUrl(map, pos) {
    if (typeof MAPBASE !== 'string' || typeof map !== 'string' || !/^[A-Za-z0-9_]{1,64}$/.test(map) || !Array.isArray(pos) || pos.length !== 3 || !pos.every(function (v) { return typeof v === 'number' && isFinite(v) && Math.abs(v) < 1e6; })) return null;
    var u; try { u = new URL(MAPBASE); } catch (e) { return null; }
    if (u.protocol !== 'http:' || (u.hostname !== '127.0.0.1' && u.hostname !== 'localhost')) return null;
    return u.origin + '/#map=' + enc(map) + '&cam=orbit,' + pos.map(r3).join(',') + ',6,0.8,0.5';
  }
  function mapBox(map, pos, actor) {
    var dt = null; try { dt = window.parent && window.parent.DevTools; } catch (e) { dt = null; }
    if (dt && typeof dt.openMapActor === 'function') {
      var wrap = h('div', { class: 'pad' });
      var btn = h('button', { text: 'Show on Map (box + linked actors)' });
      btn.onclick = function () {
        var scene = (REC && REC.scene) || map || '';
        var dec = (actor && actor.dec_hash) || '';
        dt.openMapActor(scene, dec, { pos: pos, gyaml: actor && actor.gyaml, group: S.g });
      };
      wrap.appendChild(btn);
      if (actor && (actor.dec_hash || actor.gyaml)) {
        var dbtn = h('button', { text: 'Show in Data', style: 'margin-left:6px' });
        dbtn.onclick = function () {
          dt.openData(actor.gyaml && actor.gyaml.indexOf('Enemy_') === 0 ? 'placements' : 'groups', actor.dec_hash || actor.gyaml || S.g);
        };
        wrap.appendChild(dbtn);
      }
      return wrap;
    }
    var u = mapUrl(map, pos);
    if (!u) return h('div', { class: 'pad', text: MAPBASE ? 'No position for this actor, so no Map link.' : 'The Map is not listed in the service table, so no Map link.' });
    var a = h('a', { href: u, target: '_blank', rel: 'noopener', text: 'Open in the Map' });
    var inp = h('input', { class: 'url', readonly: 'readonly', value: u }); inp.onclick = function () { inp.select(); };
    return h('div', { class: 'pad' }, a, h('div', {}, inp), h('div', { text: '(inside the service manager the click may be blocked: copy the address from the box above)' }));
  }

  // ---- the head, the chips, the side panel
  function row(k, v) { return h('div', { class: 'row' }, h('span', { class: 'k', text: k + ': ' }), typeof v === 'string' ? document.createTextNode(v) : v); }
  function crumbParts(g) {   // source › item › graph, e.g. Map › IceCavern › Room01 logic, Actor › Enemy_Gerudo_Fighter › brain.root
    if (g.type === 'ai') return ['Actor', g.kind || '', String(g.file || '').replace(/^AI\//, '').replace(/\.ainb$/, '').replace(/^.*?\.(brain\.)/, '$1')];
    if (g.type === 'seq') return [g.folder || 'Sequence', g.title || g.file || ''];
    if (g.type === 'evflow') return ['EventFlow', g.title || g.file || ''];
    return ['Map', g.map || '', String(g.logic || g.file || '').replace(/\.logic\.module$/, '') + (g.room === null || g.room === undefined ? '' : ' · room ' + g.room)];
  }
  function factsText(g) {
    var n = (REC.nodes || []).length + ' nodes, ' + (REC.wires || []).length + ' wires';
    if (g.type !== 'ai' && g.gates && g.gates.length) n += ', gate';
    return n;
  }
  function drawHead() {   // the bar's breadcrumb with a short facts line; the full facts go to the top of the details panel (factsBox)
    var b = $('crumb'); b.replaceChildren();
    if (GVIEW && REC && !PV.active()) {   // Gate › <map> › <gate> or Gate › <map> › whole map
      $('start').hidden = true;
      var whole = GVIEW.kind === 'map', gp = ['Gate', REC.map || '', whole ? 'whole map' : (REC.module || GVIEW.id)];
      gp.forEach(function (p, i) {
        if (i) b.appendChild(h('span', { class: 'sepc', text: '›' }));
        var s = h('span', { text: p });
        if (i === 1 && !whole && REC.map && BYKEY['gatemap:' + REC.map]) { s.className = 'lnk'; s.title = 'draw every gate of ' + REC.map + ' together'; s.onclick = function () { openWholeMap(REC.map); }; }
        b.appendChild(s);
      });
      var gs = GVIEW.stats; b.appendChild(h('span', { class: 'facts', text: gs ? gs.boxes + ' boxes, ' + gs.arrows + ' arrows' : '' }));
      b.title = gp.join(' › ') + ' (' + (whole ? 'gm:' : 'gate:') + GVIEW.id + ')';
      return;
    }
    var pack = PV.active(), g = pack ? BYKEY[PV.kindOf(S.g)] : BYKEY[S.g];
    $('start').hidden = !!(g && REC);
    if (!g || !REC) { b.textContent = 'Logic Graphs'; b.removeAttribute('title'); return; }
    var ps = pack ? [g.category || 'Actor', g.kind] : crumbParts(g);
    ps.forEach(function (p, i) {
      if (i) b.appendChild(h('span', { class: 'sepc', text: '›' }));
      var s = h('span', { text: p });
      if (!pack && g.type === 'ai' && i === 1 && BYKEY[g.kind] && BYKEY[g.kind].type === 'kind') { s.className = 'lnk'; s.title = 'back to the pack view of ' + g.kind; s.onclick = function () { pickKind(g.kind); }; }
      b.appendChild(s);
    });
    var pst = pack ? PV.state() : null;
    b.appendChild(h('span', { class: 'facts', text: pack ? (pst.total ? pst.shown + ' of ' + pst.total + ' files' + (pst.drawn < pst.shown ? ', ' + pst.drawn + ' drawn' : '') : 'no pack') : factsText(g) }));
    b.title = ps.join(' › ') + ' (' + (pack ? S.g : g.key) + ')';
  }
  function factsBox() {   // the facts that used to be the head: the key, the size, the gate and the enemies
    var g = BYKEY[S.g], b = h('div', { class: 'facts' }), c = g.counts || {};
    if (g.type === 'ai' || g.type === 'seq' || g.type === 'evflow') {
      b.appendChild(row(g.type === 'evflow' ? 'EventFlow' : g.type === 'seq' ? (g.folder || 'Sequence') : 'AI graph', g.key));
      b.appendChild(row('size', (REC.nodes || []).length + ' nodes, ' + (REC.wires || []).length + ' wires' + (c.exec ? ' (' + c.exec + ' exec, ' + (c.signal || 0) + ' signal)' : '') + ', ' + (REC.frames || []).length + ' frames'));
      if (AI_DIFF.on && AI_DIFF.summary) {
        var sm = AI_DIFF.summary;
        b.appendChild(row('vs vanilla (' + AI_DIFF.base + ')', sm.changed.length + ' changed, ' + sm.added.length + ' added, ' + sm.removed.length + ' removed, ' + sm.wireDiffs + ' wire diffs'));
        if (sm.changed.length || sm.added.length || sm.removed.length) {
          var dl = h('div', { class: 'dlist' });
          sm.changed.concat(sm.added, sm.removed).slice(0, 30).forEach(function (it) {
            var r = h('div', { class: 'e dl' }, h('span', { class: 'dif ' + it.op, text: it.op[0] }), h('span', { class: 'lnk', text: label(it.id) }));
            r.onclick = function () { jump(it.id); }; dl.appendChild(r);
          });
          b.appendChild(dl);
        }
      }
      return b;
    }
    b.appendChild(row('AiGroup', g.key));
    b.appendChild(row('size', (REC.nodes || []).length + ' nodes, ' + (REC.wires || []).length + ' wires (' + (c.signal || 0) + ' signal, ' + (c.link || 0) + ' link, ' + (c.effect || 0) + ' effect), ' + (REC.frames || []).length + ' frames, ' + (c.cosmetic || 0) + ' cosmetic left out'));
    b.appendChild(row('gate', (g.gates && g.gates.length) ? g.gates.join('; ') : '-'));
    b.appendChild(row('enemies', enemySummary(g) || '-'));
    return b;
  }
  function drawChips() {   // the class-family chips (the "classes" popover) and the GameData button, both read back from the page state
    var box = $('chips'); box.replaceChildren();
    drawRoleBar();
    if (PV.active()) return;   // the pack view has its own type chips (#pvbar)
    var gdb = $('gdbtn'); gdb.setAttribute('aria-pressed', S.gd === '0' ? 'false' : 'true');
    if (!REC) { box.appendChild(h('span', { class: 'lab', text: 'Pick a group to see the node classes it holds.' })); return; }
    var cnt = {}; (REC.nodes || []).forEach(function (n) { var f = family(n.cls); cnt[f] = (cnt[f] || 0) + 1; });
    Object.keys(cnt).sort().forEach(function (f) {
      var c = h('span', { class: 'chip' + (famOff[f] ? '' : ' off'), text: f + ' ' + cnt[f], title: 'node classes starting with ' + f });
      c.style.background = 'hsl(' + hue(f) + ',45%,38%)';
      c.onclick = function () { if (famOff[f]) delete famOff[f]; else famOff[f] = true; drawChips(); side(true); };
      box.appendChild(c);
    });
  }
  function kv(k, v) { return h('tr', {}, h('td', { text: k }), h('td', {}, typeof v === 'string' ? document.createTextNode(v) : v)); }
  function nodeLink(id) {
    var s = h('span', { text: label(id) });
    if (nodeById[id]) { s.className = 'lnk'; s.onclick = function () { jump(id); }; }
    return s;
  }
  // ours = not the game's: the effect node (class EventFlow) and the pin Links (NodeGraph.isOurs / isOurPin when node-graph.js has them, else the same two facts here)
  function isOurs(n) { return typeof NodeGraph.isOurs === 'function' ? !!NodeGraph.isOurs(n) : !!n && n.cls === 'EventFlow'; }
  function isOurPin(p) { return typeof NodeGraph.isOurPin === 'function' ? !!NodeGraph.isOurPin(p) : p === 'Links'; }
  // the details card: floats at the top right over the graph. Shown while pinned, or open (a box or wire was picked, and it was not collapsed since); else a thin "details" tab on the right edge.
  // CARD = { pinned, open } is kept in localStorage ('logic-graphs.card').
  var CARDKEY = 'logic-graphs.card';
  var CARD = { pinned: false, open: false };
  try { var cs = JSON.parse(localStorage.getItem(CARDKEY) || '{}'); CARD.pinned = !!cs.pinned; CARD.open = !!cs.open || CARD.pinned; } catch (e) { /* no storage: defaults */ }
  function saveCard() { try { localStorage.setItem(CARDKEY, JSON.stringify(CARD)); } catch (e) { /* no storage */ } }
  function side(picked) {   // picked: something was just chosen (a box, a wire, a class list, a kind), so an unpinned card opens
    var s = $('side'), b = $('sbody'), want = !!(REC && (PV.active() || GVIEW || gateIds(BYKEY[S.g]).length || selWire || (S.n && nodeById[S.n]) || Object.keys(famOff).length));
    if (picked && want && !CARD.open) { CARD.open = true; saveCard(); }
    var vis = CARD.pinned || CARD.open;
    b.replaceChildren(); s.hidden = !vis; $('stab').hidden = vis;
    $('spin').setAttribute('aria-pressed', CARD.pinned ? 'true' : 'false'); $('spin').textContent = CARD.pinned ? 'pinned' : 'pin';
    $('scol').disabled = CARD.pinned; $('scol').title = CARD.pinned ? 'unpin the card to collapse it' : 'collapse the card to a tab';
    if (!vis) return;
    if (!want) { b.appendChild(h('div', { class: 'pad', text: REC ? 'Click a box or a wire for its fields.' : 'Pick a graph (Browse, or the search box), then click a box or a wire.' })); return; }
    if (PV.active()) { PV.card(b); return; }
    if (GVIEW) { gateViewCard(b); return; }
    b.appendChild(factsBox());
    if (!selWire && !(S.n && nodeById[S.n])) gateSections(b, BYKEY[S.g]);   // a picked box or wire has the card to itself; click the background to see the gates again
    sideBody(b);
  }
  $('spin').onclick = function () { CARD.pinned = !CARD.pinned; if (CARD.pinned) CARD.open = true; saveCard(); side(); };
  $('scol').onclick = function () { if (CARD.pinned) return; CARD.open = false; saveCard(); side(); };
  $('stab').onclick = function () { CARD.open = true; saveCard(); side(); };
  function sideBody(s) {
    if (selWire) { wirePanel(s, selWire); return; }
    var n = S.n && nodeById[S.n];
    if (!n) {
      var on = Object.keys(famOff);
      if (!on.length) return;
      var ns = (REC.nodes || []).filter(function (x) { return famOff[family(x.cls)]; });
      s.appendChild(h('div', { class: 'sec', text: ns.length + ' nodes of ' + on.join(', ') }));
      ns.slice(0, 300).forEach(function (x) { var r = h('div', { class: 'e', text: label(x.id) }); r.onclick = function () { jump(x.id); }; s.appendChild(r); });
      return;
    }
    s.appendChild(h('h3', { text: n.cls + (n.short ? ' (' + n.short + ')' : '') + (isOurs(n) ? ' (ours)' : '') }));
    if (typeof NG.trace === 'function') {
      var trBar = h('div', { class: 'pad' });
      var trOut = h('div', { class: 'pad' });
      trOut.style.display = 'none';
      function runTrace(dir, title) {
        var res = NG.trace(n.id, dir);
        trOut.replaceChildren();
        if (dir === 'both') { trOut.style.display = 'none'; return; }
        trOut.style.display = 'block';
        var others = (res.nodes || []).filter(function (id) { return id !== n.id && nodeById[id]; });
        trOut.appendChild(h('div', { class: 'sec', text: title + ' (' + others.length + ' nodes, ' + (res.wires || 0) + ' wires)' }));
        if (!others.length) { trOut.appendChild(h('div', { text: 'No connected nodes in this direction.' })); return; }
        others.slice(0, 60).forEach(function (oid) {
          var on = nodeById[oid], lbl = (on.actor && on.actor.gyaml) ? (on.actor.gyaml + ' (' + on.cls + ')') : (on.cls + (on.short ? ' · ' + on.short : ''));
          var rowEl = h('div', { class: 'e' }, h('span', { class: 'lnk', text: lbl }));
          rowEl.onclick = function () { jump(oid); };
          trOut.appendChild(rowEl);
        });
      }
      var bFwd = h('button', { text: 'Trace Forward →', title: 'Highlight everything downstream triggered by this node' });
      bFwd.style.marginRight = '6px';
      bFwd.onclick = function () { runTrace('fwd', 'Downstream'); };
      var bBack = h('button', { text: '← Trace Backward', title: 'Highlight everything upstream that drives or unlocks this node' });
      bBack.style.marginRight = '6px';
      bBack.onclick = function () { runTrace('back', 'Upstream'); };
      var bBoth = h('button', { text: 'Both', title: 'Reset highlight to both directions' });
      bBoth.onclick = function () { runTrace('both', ''); };
      trBar.appendChild(bFwd); trBar.appendChild(bBack); trBar.appendChild(bBoth);
      s.appendChild(trBar);
      s.appendChild(trOut);
    }
    var t = h('table');
    t.appendChild(kv('id', n.id));
    if (n.module !== null && n.module !== undefined) t.appendChild(kv('frame', label(n.module)));
    if (n.actor) {
      Object.keys(n.actor).forEach(function (k) { if (k === 'dynamic') return; t.appendChild(kv(k, val(n.actor[k]))); });
      Object.keys(n.actor.dynamic || {}).forEach(function (k) { t.appendChild(kv(k, val(n.actor.dynamic[k]))); });
    }
    Object.keys(n).forEach(function (k) { if (['id', 'cls', 'short', 'module', 'actor', 'params', 'ins', 'outs'].indexOf(k) < 0) t.appendChild(kv(k, val(n[k]))); });
    s.appendChild(t);
    if (GVIEW && n.params && Array.isArray(n.params.gates) && n.params.gates.length) {   // a whole map's box shared by several gates: open any one of them
      s.appendChild(h('div', { class: 'sec', text: 'In gates (' + n.params.gates.length + ')' }));
      n.params.gates.forEach(function (id) { var r = h('div', { class: 'e' }, h('span', { class: 'lnk', text: gateName(id) })); r.title = 'draw this gate on its own'; r.onclick = function () { openGateGraphOf(id); }; s.appendChild(r); });
    }
    var ps = Object.keys(n.params || {});
    s.appendChild(h('div', { class: 'sec', text: 'Parameters (' + ps.length + ')' }));
    var pt = h('table'); ps.forEach(function (k) { pt.appendChild(kv(k, val(n.params[k]))); }); s.appendChild(pt);
    if (AI_DIFF.on && AI_DIFF.nodeDiffs && AI_DIFF.nodeDiffs[n.id]) {
      var nd = AI_DIFF.nodeDiffs[n.id];
      s.appendChild(h('div', { class: 'sec', text: 'Diff vs vanilla (' + AI_DIFF.base + '): ' + nd.op }));
      if (nd.fields && nd.fields.length) {
        var dft = h('table');
        nd.fields.forEach(function (fd) {
          var cell = h('span');
          if (fd.op === 'changed') { cell.appendChild(h('span', { class: 'diff-old', text: val(fd.old) })); cell.appendChild(h('span', { class: 'diff-new', text: '→ ' + val(fd.new) })); }
          else if (fd.op === 'added') cell.appendChild(h('span', { class: 'diff-new', text: '+ ' + val(fd.new) }));
          else cell.appendChild(h('span', { class: 'diff-old', text: '- ' + val(fd.old) }));
          dft.appendChild(kv(fd.key, cell));
        });
        s.appendChild(dft);
      }
    }
    var flags = []; Object.keys(REC.gamedata || {}).forEach(function (f) { var d = REC.gamedata[f]; if ((d.reads || []).indexOf(n.id) >= 0) flags.push({ dir: 'reads', name: f }); if ((d.writes || []).indexOf(n.id) >= 0) flags.push({ dir: 'writes', name: f }); });
    if (flags.length) {
      s.appendChild(h('div', { class: 'sec', text: 'GameData flag' }));
      flags.forEach(function (fl) {
        var rowEl = h('div', { class: 'pad' }, h('span', { text: fl.dir + ' ' }));
        var lnk = h('span', { class: 'lnk', text: fl.name, title: 'Inspect this flag across the whole game in the Flags tab' });
        lnk.onclick = function () {
          try { if (window.parent && window.parent.DevTools && window.parent.DevTools.openFlag) window.parent.DevTools.openFlag(fl.name); } catch (e) { /* ignore */ }
        };
        rowEl.appendChild(lnk);
        s.appendChild(rowEl);
      });
    }
    var jumps = [];
    if (n.actor && n.actor.gyaml && BYKEY[n.actor.gyaml]) {
      var jb = h('button', { text: 'Actor Pack: ' + n.actor.gyaml });
      jb.onclick = function () { pickKind(n.actor.gyaml); };
      jumps.push(jb);
    }
    var evName = (n.actor && n.actor.dynamic && n.actor.dynamic.RequestEventName)
      || (n.params && (n.params.RequestEventName || n.params.EventName || n.params.flow)) || '';
    if (evName && typeof evName === 'string') {
      var eb = h('button', { text: 'Open EventFlow: ' + evName });
      eb.onclick = function () { openEventFlow(evName); };
      jumps.push(eb);
    }
    if (jumps.length) {
      s.appendChild(h('div', { class: 'sec', text: 'Jump to' }));
      var jp = h('div', { class: 'pad' });
      jumps.forEach(function (b) { b.style.marginRight = '6px'; b.style.marginBottom = '4px'; jp.appendChild(b); });
      s.appendChild(jp);
    }
    renderRelatedMapLinks(s, n);
    var gpos = GVIEW && n.params && Array.isArray(n.params.pos) ? n.params.pos : null;   // a gate drawing keeps the position among the parameters
    if (n.actor || gpos) { s.appendChild(h('div', { class: 'sec', text: 'Map & Data' })); s.appendChild(mapBox((gpos && n.params.map) || REC.map, n.actor ? n.actor.pos : gpos, n.actor)); }
    pinSection(s, n, 'ins', 'Input pins', 'to', 'from');
    pinSection(s, n, 'outs', 'Output pins', 'from', 'to');
    if (nbState().on && nbState().c !== n.id) { var cb = h('button', { text: 'centre the neighbourhood here' }); cb.onclick = function () { S.c = n.id; applyNb(); side(); save(true); }; s.appendChild(h('div', { class: 'pad' }, cb)); }
    renderAnnotationBox(s, n);
  }
  function pinSection(s, n, which, title, mine, other) {
    var by = {}; (REC.wires || []).forEach(function (w) { if (w[mine][0] === n.id) (by[w[mine][1]] = by[w[mine][1]] || []).push(w); });
    var names = (n[which] || []).map(function (p) { return p.name; });
    Object.keys(by).forEach(function (k) { if (names.indexOf(k) < 0) names.push(k); });
    s.appendChild(h('div', { class: 'sec', text: title + ' (' + names.length + ')' }));
    names.forEach(function (p) {
      s.appendChild(h('div', { class: 'pin', text: p + (isOurPin(p) ? ' (ours)' : '') + (by[p] ? '' : '  (not wired)') }));
      (by[p] || []).forEach(function (w) {
        var oid = w[other][0], r = h('div', { class: 'e' }, (which === 'ins' ? '← ' : '→ '), nodeLink(oid), ' . ' + w[other][1] + (w.kind && w.kind !== 'signal' ? '  [' + w.kind + (w.name ? ': ' + w.name : '') + ']' : ''));
        s.appendChild(r);
      });
    });
  }
  function wirePanel(s, w) {
    s.appendChild(h('h3', { text: (w.kind || 'signal') + ' wire' + (w.name ? ' ' + w.name : '') }));
    var t = h('table');
    t.appendChild(kv('from', h('span', {}, nodeLink(w.from[0]), ' . ' + w.from[1])));
    t.appendChild(kv('to', h('span', {}, nodeLink(w.to[0]), ' . ' + w.to[1])));
    Object.keys(w).forEach(function (k) { if (['from', 'to', 'kind', 'name'].indexOf(k) < 0 && typeof w[k] !== 'object') t.appendChild(kv(k, val(w[k]))); });
    s.appendChild(t);
    if (GVIEW && Array.isArray(w.links)) {   // an arrow of a gate drawing stands for every link between its two boxes: each one, with its means and via
      w.links.forEach(function (x, i) {
        s.appendChild(h('div', { class: 'sec', text: 'Link ' + (i + 1) + ' of ' + w.links.length }));
        var lt = h('table'); Object.keys(x).forEach(function (k) { lt.appendChild(kv(k, val(x[k]))); }); s.appendChild(lt);
      });
    }
  }
  function gateName(id) { var gi = GINFO[id]; return gi ? 'room ' + gi.room + ' · ' + gi.module : id; }
  function gateViewCard(b) {   // the details card of a gate's own graph or a whole map; a picked box or arrow has the card to itself (click the background for the head again)
    var picked = selWire || (S.n && nodeById[S.n]);
    if (picked) { sideBody(b); return; }
    var st = GVIEW.stats || { boxes: 0, linked: 0, alone: 0, arrows: 0 };
    if (GVIEW.kind === 'gate') {
      var gk = GATEOF[GVIEW.id], nav = h('div', { class: 'facts' });
      if (gk) { var lg = h('span', { class: 'lnk', text: 'the map logic group of this gate' }); lg.onclick = function () { pickGroup(gk, GVIEW.id); }; nav.appendChild(row('real logic', lg)); }
      nav.appendChild(row('boxes', st.linked + ' linked, ' + st.alone + ' with no arrow here; ' + st.arrows + ' arrows'));
      b.appendChild(nav);
      b.appendChild(gateSection(GVIEW.id, REC));
      return;
    }
    var hd = h('div', { class: 'facts' }), counts = REC.counts || {}, gl = REC.gates || [];
    hd.appendChild(h('h3', { text: REC.map + ': every gate of the map, boxes shared by id' }));
    hd.appendChild(row('gates', Object.keys(counts).sort().map(function (v) { return counts[v] + ' ' + v; }).join(', ') + ' (' + gl.length + ')'));
    var ol = h('div');
    gl.forEach(function (g, i) {
      if (i) ol.appendChild(document.createTextNode(' | '));
      var a = h('span', { class: 'lnk', text: 'room ' + (g.room === null || g.room === undefined ? '?' : g.room) + ' ' + g.module, title: g.verdict + ': draw this gate on its own' });
      a.onclick = function () { openGateGraphOf(g.id); }; ol.appendChild(a);
    });
    hd.appendChild(row('open one', ol));
    var hid = (REC.stats && REC.stats.hidden) || 0;
    hd.appendChild(row('boxes', st.linked + ' linked, ' + st.alone + ' with no arrow here; ' + st.arrows + ' arrows (cosmetic arrows hidden by the generator: ' + hid + ')'));
    b.appendChild(hd);
  }

  // ---- the gate sections of a map group's details card: everything the old Gate graphs tab showed about a gate (gates.json, read once)
  var GATES = null, GMAPS = {}, gatesAsked = null;
  function loadGates() {   // gates.json: { gates: { <id>: record }, maps: { <map>: record } }; one promise, retried after a failure
    if (!gatesAsked) gatesAsked = getJson(BASE + 'gates.json').then(function (d) { GMAPS = (d && d.maps) || {}; GATES = (d && d.gates) || {}; return GATES; }).catch(function (e) { gatesAsked = null; throw e; });
    return gatesAsked;
  }
  function vlabel(v) { return v || '?'; }
  function gateIds(g) { return (g && (g.type || 'map') === 'map' && g.gates) ? g.gates : []; }
  function resolveGate(x) {   // the gate= forms: the full id, a module name, or the tail of an id (the old page's rule); '' when none
    x = String(x || '').replace(/^gate:/, ''); if (!x) return '';
    if (GATEOF[x]) return x;
    var hit = Object.keys(GATEOF).sort().filter(function (id) { return id.slice(-x.length - 1) === '/' + x; })[0];
    return hit || '';
  }
  function jsonText(v) { return typeof v === 'string' ? v : JSON.stringify(v, null, 1); }
  function fold(title, v) { if (v === null || v === undefined || (Array.isArray(v) && !v.length) || (typeof v === 'object' && !Array.isArray(v) && !Object.keys(v).length) || v === '') return null; return h('details', { class: 'gfold' }, h('summary', { text: title }), h('pre', { text: jsonText(v) })); }
  function gateSection(id, r) {
    var sel = S.gate === id, sec = h('div', { class: 'gsec' + (sel ? ' sel' : ''), 'data-gate': id });
    if (!r) { sec.appendChild(h('div', { class: 'ghead', text: id })); sec.appendChild(h('div', { class: 'pad', text: 'gates.json has no record of this gate.' })); return sec; }
    var head = h('div', { class: 'ghead', title: 'select this gate (its id goes in the address as gate=)' }, h('span', { class: 'badge ' + vclass(r.verdict || ''), text: vlabel(r.verdict) }), ' ' + (r.map || '') + ' · room ' + (r.room === null || r.room === undefined ? '?' : r.room) + ' · ' + (r.module || id));
    head.onclick = function () { S.gate = id; side(); save(true); };
    sec.appendChild(head);
    if (!GVIEW) { var db = h('button', { class: 'gdraw', title: 'draw this gate on its own as a small role graph (gate=<id>&gv=1)', text: 'draw this gate' }); db.onclick = function () { openGateGraphOf(id); }; sec.appendChild(h('div', { class: 'gbtn' }, db)); }
    var f = h('div', { class: 'facts gfacts' });
    f.appendChild(row('rule', r.truth || '-'));
    f.appendChild(row('before', (r.before || []).join('; ') || '-'));
    f.appendChild(row('after', (r.after || []).join('; ') || '-'));
    f.appendChild(row('enemies', Object.keys(r.enemies || {}).map(function (k) { return k + ' x' + r.enemies[k]; }).join(', ') || '-'));
    if (r.must_look) f.appendChild(row('must look at', String(r.must_look)));
    var ml = r.map_link, u = ml ? mapUrl(ml.map, ml.pos) : null;
    f.appendChild(row('map', u ? h('a', { href: u, target: '_blank', rel: 'noopener', text: 'first enemy (' + (ml.label || '?') + ') in the Map' }) : (ml ? (MAPBASE ? 'no usable position for the first enemy' : 'the Map is not listed in the service table') : 'no enemy with a position')));
    f.appendChild(row('arrows', (r.arrows === undefined ? '?' : r.arrows) + ' (cosmetic arrows hidden by the generator: ' + (r.arrows_hidden || 0) + ')'));
    sec.appendChild(f);
    var sg = r.sightings || [];
    if (sg.length) {
      sec.appendChild(h('div', { class: 'gsight-h', text: 'Sightings (' + sg.length + '): what a person saw, not a fact of the data' }));
      sg.forEach(function (s) { sec.appendChild(h('div', { class: 'sight' }, h('b', { text: (s.who || '') + ' ' + (s.date || '') + ': ' }), (s.words || '') + (s.where ? '  (' + s.where + ')' : ''))); });
    }
    [fold('why the scanner flagged it', r.why_flagged), fold("wired to the enemies' death", r.wired_to_death), fold('beyond the graph', r.beyond_graph), fold('scanner fields', r.scanner_fields)].forEach(function (d) { if (d) sec.appendChild(d); });
    return sec;
  }
  function gateSections(b, g) {   // one section per gate of the group; filled when gates.json has arrived
    var ids = gateIds(g); if (!ids.length) return;
    var box = h('div', { class: 'gates' });
    box.appendChild(h('div', { class: 'sec', text: ids.length === 1 ? 'Gate' : 'Gates (' + ids.length + ')' }));
    var body = h('div', { class: 'gbody' }, h('div', { class: 'pad', text: 'connecting...' }));
    box.appendChild(body);
    box.appendChild(h('div', { class: 'pad gdata', text: 'Gate facts: ' + BASE + 'gates.json, served by ootrr-devtools (empty until gate facts are ported).' }));
    b.appendChild(box);
    loadGates().then(function (all) {
      if (!body.isConnected) return;
      body.replaceChildren(); ids.forEach(function (id) { body.appendChild(gateSection(id, all[id])); });
      var sel = S.gate && body.querySelector('[data-gate="' + S.gate.replace(/["\\]/g, '') + '"]');
      if (sel && sel.scrollIntoView) sel.scrollIntoView({ block: 'start' });
    }).catch(function (e) { if (body.isConnected) body.replaceChildren(h('div', { class: 'pad', text: 'The gate facts could not be read: ' + String(e && e.message || e) })); });
  }

  // ---- controls
  // the search box drives the palette (palette.js); the Filters popover narrows its results through opts.filter
  $('q').addEventListener('input', function () { S.q = $('q').value; if (S.q.trim().length >= 2) deepSearch(); save(); });
  function startPalette() {
    Palette.init({
      input: $('q'),
      source: function () { return { groups: GROUPS, maps: IDX.maps }; },
      deep: function (key) { return DEEP[key] || ''; },
      deepState: function () { return deepState; },
      filter: entryOk,
      pick: pickResult
    });
  }
  // popovers: the Filters one (anchored under #fbtn) and the classes one (over the graph); a click elsewhere or Esc closes them
  function popover(btn, pop, anchor) {
    function set(on) {
      pop.hidden = !on; btn.setAttribute('aria-expanded', on ? 'true' : 'false');
      if (on && anchor) {
        var r = btn.getBoundingClientRect(), w = Math.min(460, window.innerWidth - 20);
        pop.style.top = Math.round(r.bottom + 4) + 'px';
        pop.style.left = Math.max(10, Math.min(Math.round(r.left), window.innerWidth - w - 10)) + 'px';
      }
    }
    btn.addEventListener('click', function () { var on = pop.hidden; closePops(); set(on); });
    pop.set = set;
  }
  function closePops() { ['fpop', 'cpop'].forEach(function (id) { if ($(id).set) $(id).set(false); }); }
  popover($('fbtn'), $('fpop'), true); popover($('clsbtn'), $('cpop'), false);
  document.addEventListener('mousedown', function (e) {
    ['fpop', 'cpop'].forEach(function (id) { var p = $(id), b = $(id === 'fpop' ? 'fbtn' : 'clsbtn'); if (!p.hidden && !p.contains(e.target) && e.target !== b) p.set(false); });
  });
  document.addEventListener('keydown', function (e) { if (e.key === 'Escape') closePops(); });
  function setFilter(k, v) { S[k] = v; applyFilters(); save(); }
  $('fs').addEventListener('change', function () { setFilter('fs', $('fs').value); });
  $('fm').addEventListener('change', function () { setFilter('fm', $('fm').value); });
  $('fe').addEventListener('change', function () { setFilter('fe', $('fe').value); });
  $('fk').addEventListener('change', function () { setFilter('fk', $('fk').value); });
  $('fv').addEventListener('change', function () { setFilter('fv', $('fv').value); });
  $('fg').addEventListener('change', function () { setFilter('fg', $('fg').checked ? '1' : ''); });
  $('fd').addEventListener('change', function () { setFilter('fd', $('fd').checked ? '1' : ''); });
  $('clr').onclick = function () { S.q = ''; S.fs = ''; S.fm = ''; S.fg = ''; S.fv = ''; S.fd = ''; S.fe = ''; S.ff = ''; S.fk = ''; syncControls(); $('q').value = ''; applyFilters(); if (typeof Palette !== 'undefined') Palette.close(); save(); };
  $('gdbtn').onclick = function () { S.gd = S.gd === '0' ? '' : '0'; NG.setGameData(S.gd !== '0'); drawChips(); save(); };

  // ---- the Browse drawer: Enemy kinds, Maps, Gates, Recent. It slides over the graph, closes on a pick, on Esc and on a click outside;
  // the Filters popover's active filters narrow every list (passes()).
  var RECENTKEY = 'logic-graphs.recent', TABKEY = 'logic-graphs.drawer-tab', RECENT_MAX = 15;
  var DTABS = ['kinds', 'maps', 'gates', 'recent'];
  var DR = { open: false, tab: 'kinds', kindOpen: {}, mapOpen: {} };
  try { var t0 = localStorage.getItem(TABKEY); if (DTABS.indexOf(t0) >= 0) DR.tab = t0; } catch (e) { /* none */ }
  var MADE = null, madeAsked = false, BYMAP = null;
  function recentList() {
    var a = []; try { a = JSON.parse(localStorage.getItem(RECENTKEY) || '[]'); } catch (e) { a = []; }
    return Array.isArray(a) ? a.filter(function (x) { return x && (x.t === 'kind' || x.t === 'group') && typeof x.k === 'string'; }).slice(0, RECENT_MAX) : [];
  }
  function recent(t, key) {   // the last 15 opened items, newest first
    var a = recentList().filter(function (x) { return !(x.t === t && x.k === key); });
    a.unshift({ t: t, k: key });
    try { localStorage.setItem(RECENTKEY, JSON.stringify(a.slice(0, RECENT_MAX))); } catch (e) { /* no storage */ }
    if (DR.open && DR.tab === 'recent') drawerRender();
  }
  function loadMade() {   // what each custom copy is made from: kinds.json, read once when the Enemy kinds tab first shows
    if (madeAsked) return; madeAsked = true;
    getJson(BASE + 'kinds.json').then(function (d) {
      MADE = {}; Object.keys(d.kinds || {}).forEach(function (k) { if (d.kinds[k] && d.kinds[k].made_from) MADE[k] = d.kinds[k].made_from; });
    }).catch(function () { MADE = {}; }).then(function () { updateDiffBtn(); if (DR.open && DR.tab === 'kinds') drawerRender(); });
  }
  function dmatch(text, q) { return !q || String(text).toLowerCase().indexOf(q) >= 0; }
  function drow(cls, label, sub, onclick, title) {
    var r = h('div', { class: 'dr ' + cls, role: 'button', tabindex: '0' }, h('span', { class: 'dl', text: label }), sub ? h('span', { class: 'ds', text: sub }) : null);
    if (title) r.title = title;
    r.onclick = onclick; r.onkeydown = function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); onclick(e); } };
    return r;
  }
  function dhead(text) { return h('div', { class: 'dh', text: text }); }
  function dnone(b, text) { b.appendChild(h('div', { class: 'none', text: text })); }
  function aiLabel(a) { return String(a.file || a.title || a.key).replace(/^AI\//, '').replace(/\.ainb$/, ''); }
  function logicLabel(g) { return String(g.logic || g.file || g.key).replace(/\.logic\.module$/, '') + (g.room === null || g.room === undefined ? '' : '  · room ' + g.room); }
  function dpickGroup(key, gate) { closeDrawer(); pickGroup(key, gate); }
  function dopenMap(m) { closeDrawer(); openWholeMap(m); }
  function dpickKind(key) { closeDrawer(); pickKind(key); }
  function foldBtn(open, flip) { var f = h('span', { class: 'fold', text: open ? '▾' : '▸', title: open ? 'fold' : 'unfold' }); f.onclick = function (e) { e.stopPropagation(); flip(); }; return f; }
  function drawKinds(b, q) {
    loadMade();
    var ais = {}; GROUPS.forEach(function (a) { if (a.type === 'ai' && passes(a)) (ais[a.kind] = ais[a.kind] || []).push(a); });
    var rows = [];
    GROUPS.forEach(function (g) {
      if (g.type !== 'kind' || !passes(g)) return;
      var sub = (ais[g.kind] || []).filter(function (a) { return dmatch(aiLabel(a) + ' ' + g.kind, q); });
      if (!dmatch((g.title || '') + ' ' + g.kind, q) && !sub.length) return;
      rows.push({ g: g, ais: dmatch((g.title || '') + ' ' + g.kind, q) ? (ais[g.kind] || []) : sub, all: (ais[g.kind] || []).length });
    });
    function byTitle(x, y) { var a = (x.g.title || x.g.kind).toLowerCase(), c = (y.g.title || y.g.kind).toLowerCase(); return a < c ? -1 : a > c ? 1 : 0; }
    var custom = rows.filter(function (r) { return r.g.custom; }).sort(byTitle), goal = rows.filter(function (r) { return !r.g.custom; }).sort(byTitle);
    if (!rows.length) { dnone(b, 'No enemy kind passes the filters' + (q ? ' and the text' : '') + '.'); return; }
    function put(list, title) {
      if (!list.length) return;
      b.appendChild(dhead(title + ' (' + list.length + ')'));
      list.forEach(function (r) {
        var g = r.g, open = !!DR.kindOpen[g.kind] || (!!q && !dmatch((g.title || '') + ' ' + g.kind, q));   // a kind shown only for its AI graphs unfolds
        var sub = g.custom ? 'made from ' + (MADE === null ? '...' : (MADE[g.kind] || 'unknown')) : r.all + ' AI graph' + (r.all === 1 ? '' : 's');
        var row = drow(g.custom ? 'custom' : '', g.title || g.kind, sub, function () { dpickKind(g.key); }, g.kind + (g.custom ? ' (custom copy)' : ''));
        row.insertBefore(r.all ? foldBtn(open, function () { DR.kindOpen[g.kind] = !open; drawerRender(); }) : h('span', { class: 'fold' }), row.firstChild);
        b.appendChild(row);
        if (open) r.ais.forEach(function (a) {
          var ar = drow('sub', aiLabel(a), '', function () { dpickGroup(a.key); }, a.file + (a.differs ? ' (' + a.differs + ')' : ''));
          if (a.differs === 'changed' || a.differs === 'added') ar.appendChild(h('span', { class: 'dif-sm ' + a.differs, text: a.differs }));
          b.appendChild(ar);
        });
      });
    }
    put(custom, 'Custom copies'); put(goal, 'Goal kinds');
  }
  function drawMaps(b, q) {
    if (!BYMAP) { BYMAP = {}; GROUPS.forEach(function (g) { if ((g.type || 'map') === 'map') (BYMAP[g.map] = BYMAP[g.map] || []).push(g); }); }   // filled once, from the index
    var any = activeFilters().length > 0, shown = 0;
    MAPS.forEach(function (m) {
      var all = BYMAP[m] || [], nameHit = dmatch(m, q);
      var list = all.filter(function (g) { return passes(g) && (nameHit || dmatch(logicLabel(g) + ' ' + (g.gates || []).join(' '), q)); });
      if (!list.length && (any || !nameHit || all.length)) return;
      shown++;
      var open = !!DR.mapOpen[m] || (!!q && !nameHit);
      var row = drow('', m, list.length === all.length ? all.length + ' groups' : list.length + ' of ' + all.length + ' groups', function () { DR.mapOpen[m] = !open; drawerRender(); }, 'open or fold the groups of ' + m);
      row.insertBefore(foldBtn(open, function () { DR.mapOpen[m] = !open; drawerRender(); }), row.firstChild);
      b.appendChild(row);
      if (open) list.forEach(function (g) { b.appendChild(drow('sub', logicLabel(g), (g.counts && g.counts.nodes ? g.counts.nodes + ' nodes' : '') + (g.gates && g.gates.length ? ' · gate' : ''), function () { dpickGroup(g.key); }, g.key)); });
    });
    if (!shown) dnone(b, 'No map has a group that passes the filters' + (q ? ' and the text' : '') + '.');
  }
  function vclass(v) { return /^REAL/.test(v) ? 'real' : /^COSMETIC/.test(v) ? 'cos' : 'not'; }
  function drawGates(b, q) {
    var rows = [];
    if (!GATES) loadGates().then(function () { if (DR.open && DR.tab === 'gates') drawerRender(); }, function () { /* the rows still show room and module from the index */ });
    function gateEnemies(id) { var r = GATES && GATES[id]; return r ? Object.keys(r.enemies || {}).map(function (k) { return k + ' x' + r.enemies[k]; }).join(', ') : ''; }
    GROUPS.forEach(function (g) {
      if ((g.type || 'map') !== 'map' || !g.gates || !g.gates.length || !passes(g)) return;
      g.gates.forEach(function (id, i) {
        var v = (g.verdicts && g.verdicts[i]) || '?', gi = GINFO[id] || {};
        if (S.fv && v !== S.fv) return;   // the verdict filter is per gate
        var en = gateEnemies(id);
        var gmap = gi.map || g.map;   // the gate's own map (a group's map can be the shared folder, e.g. Graveyard for Graveyard_Adult)
        if (dmatch(id + ' ' + gmap + ' ' + v + ' room ' + gi.room + ' ' + en, q)) rows.push({ id: id, v: v, g: g, map: gmap, room: gi.room, module: gi.module || id.replace(/^.*\//, ''), en: en });
      });
    });
    rows.sort(function (x, y) { return x.map < y.map ? -1 : x.map > y.map ? 1 : x.id < y.id ? -1 : x.id > y.id ? 1 : 0; });
    if (!rows.length) { dnone(b, 'No gate passes the filters' + (q ? ' and the text' : '') + '.'); return; }
    var cnt = {}; rows.forEach(function (r) { cnt[r.v] = (cnt[r.v] || 0) + 1; });
    b.appendChild(dhead(rows.length + ' gates: ' + Object.keys(cnt).sort().map(function (v) { return cnt[v] + ' ' + v; }).join(', ')));
    var lastMap = null;
    rows.forEach(function (r) {
      if (r.map !== lastMap) {
        lastMap = r.map; var mh = dhead(r.map), mp = r.map; mh.setAttribute('data-map', mp);
        if (S.gm === mp) mh.className += ' on';   // the map being drawn whole
        if (BYKEY['gatemap:' + mp]) { var wm = h('span', { class: 'wm lnk', role: 'button', tabindex: '0', title: 'draw every gate of ' + mp + ' together', text: 'whole map' }); wm.onclick = function (e) { e.stopPropagation(); dopenMap(mp); }; wm.onkeydown = function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); dopenMap(mp); } }; mh.appendChild(wm); }
        b.appendChild(mh);
      }
      var row = drow('gate', 'room ' + (r.room === undefined || r.room === '' ? '?' : r.room) + ' · ' + r.module, r.v + (r.en ? ' · ' + r.en : ''), function () { dpickGroup(r.g.key, r.id); }, r.id + ' (' + r.v + ')');
      row.insertBefore(h('span', { class: 'vdot ' + vclass(r.v), title: r.v }), row.firstChild);
      b.appendChild(row);
    });
  }
  function drawRecent(b, q) {
    var n = 0, total = 0;
    recentList().forEach(function (x) {
      var g = BYKEY[x.k]; if (!g) return; total++;
      if (!passes(g)) return;
      var label = x.t === 'kind' ? (g.title || g.kind) : g.type === 'ai' ? aiLabel(g) : logicLabel(g);
      var sub = x.t === 'kind' ? 'enemy kind' : g.type === 'ai' ? g.kind : g.map;
      if (!dmatch(label + ' ' + sub, q)) return;
      n++; b.appendChild(drow('', label, sub, function () { if (x.t === 'kind') dpickKind(x.k); else dpickGroup(x.k); }, x.k));
    });
    if (!n) dnone(b, total ? 'Nothing recent passes the filters' + (q ? ' and the text' : '') + '.' : 'Nothing opened yet: the last ' + RECENT_MAX + ' items you open appear here.');
  }
  function drawerRender() {
    var b = $('dbody'), q = $('dq').value.trim().toLowerCase();
    DTABS.forEach(function (t) { $('dt-' + t).setAttribute('aria-selected', t === DR.tab ? 'true' : 'false'); });
    var top = b.scrollTop; b.replaceChildren();
    if (!IDX) { dnone(b, 'connecting...'); return; }
    ({ kinds: drawKinds, maps: drawMaps, gates: drawGates, recent: drawRecent })[DR.tab](b, q);
    b.scrollTop = top;
  }
  function openDrawer() {
    closePops(); if (typeof Palette !== 'undefined') Palette.close();
    DR.open = true; $('drawer').hidden = false; $('browse').setAttribute('aria-expanded', 'true');
    drawerRender(); $('dq').focus();
  }
  function closeDrawer() { DR.open = false; $('drawer').hidden = true; $('browse').setAttribute('aria-expanded', 'false'); }
  DTABS.forEach(function (t) { $('dt-' + t).onclick = function () { DR.tab = t; try { localStorage.setItem(TABKEY, t); } catch (e) { /* none */ } $('dbody').scrollTop = 0; drawerRender(); }; });
  $('dq').addEventListener('input', drawerRender);
  $('browse').onclick = function () { if (DR.open) closeDrawer(); else openDrawer(); };
  document.addEventListener('mousedown', function (e) { if (DR.open && !$('drawer').contains(e.target) && !$('browse').contains(e.target)) closeDrawer(); });
  document.addEventListener('keydown', function (e) { if (e.key === 'Escape' && DR.open) { closeDrawer(); $('browse').focus(); } });
  $('fit').onclick = function () { NG.fit(); };
  $('relay').onclick = function () { NG.relayout(); };
  function zoom(dy) { var svg = $('svg'), r = svg.getBoundingClientRect(); svg.dispatchEvent(new WheelEvent('wheel', { deltaY: dy, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, bubbles: true, cancelable: true })); }
  $('zin').onclick = function () { zoom(-100); }; $('zout').onclick = function () { zoom(100); };
  $('nbon').addEventListener('change', function () { S.no = $('nbon').checked ? '1' : '0'; applyNb(); save(); });
  $('nbn').addEventListener('change', function () { S.nb = String(Math.max(1, Math.min(30, parseInt($('nbn').value, 10) || 3))); applyNb(); save(); });

  // ---- Tier 1-3 enhancements: inline AI diff vs vanilla, minimap, in-graph find (Ctrl+F), AI<->map cross-links, mod-design annotations
  var AI_DIFF = { on: false, base: '', origRec: null, nodeDiffs: {}, wireDiffs: {}, summary: null };
  function clearAiDiff() { AI_DIFF = { on: false, base: '', origRec: null, nodeDiffs: {}, wireDiffs: {}, summary: null }; $('diffbtn').setAttribute('aria-pressed', 'false'); }
  function diffTargetForCurrent() {
    var g = BYKEY[S.g];
    if (!g || !REC || PV.active() || GVIEW) return null;
    if (IDX && IDX.has_mod) {
      if (g.type === 'map' && g.map) {
        return { label: 'vanilla', load: function () { return getJson('/api/graph/map?name=' + enc(g.map) + '&mod=none').then(function (f) { return (f.groups || {})[g.key] || null; }); } };
      }
      if (g.type === 'evflow' && g.file) {
        return { label: 'vanilla', load: function () { return getJson('/api/graph/eventflow?name=' + enc(g.file) + '&mod=none'); } };
      }
      if (g.type === 'seq' && g.file) {
        return { label: 'vanilla', load: function () { return getJson('/api/graph/ainb?path=' + enc(g.file) + '&mod=none'); } };
      }
      if (g.type === 'ai' && g.kind) {
        return { label: 'vanilla', load: function () { return getJson('/api/graph/ai?kind=' + enc(g.kind) + '&mod=none').then(function (bf) { return (bf.graphs || {})[g.file] || null; }); } };
      }
    }
    if (g.type === 'ai') {
      var base = (MADE && MADE[g.kind]) || '';
      if (base) {
        return { label: base, load: function () { return loadAi(base).then(function (bf) { return (bf.graphs || {})[g.file] || (bf.graphs || {})[g.file.replace(g.kind, base)] || null; }); } };
      }
    }
    return null;
  }
  function updateDiffBtn() {
    loadMade();
    var tgt = diffTargetForCurrent(), btn = $('diffbtn');
    btn.hidden = !tgt;
    btn.setAttribute('aria-pressed', AI_DIFF.on ? 'true' : 'false');
    btn.textContent = AI_DIFF.on ? 'diff vs ' + (AI_DIFF.base || 'vanilla') + ' (on)' : 'diff vs vanilla';
  }
  function wireKey(w) { return w.from[0] + '|' + w.from[1] + '->' + w.to[0] + '|' + w.to[1] + '|' + (w.kind || 'signal'); }
  function computeAiDiff(curRec, baseRec) {
    var byA = {}, byB = {}, nd = {}, wd = {}, changed = [], added = [], removed = [], mergedNodes = (curRec.nodes || []).slice(), mergedWires = (curRec.wires || []).slice();
    (baseRec.nodes || []).forEach(function (n) { byA[n.id] = n; });
    (curRec.nodes || []).forEach(function (n) { byB[n.id] = n; });
    Object.keys(byB).forEach(function (id) {
      var a = byA[id], b = byB[id];
      if (!a) { nd[id] = { op: 'added', fields: [] }; added.push({ id: id, op: 'added' }); return; }
      var pa = a.params || {}, pb = b.params || {}, fds = [];
      if (a.cls !== b.cls) fds.push({ key: 'cls', op: 'changed', old: a.cls, new: b.cls });
      Object.keys(Object.assign({}, pa, pb)).sort().forEach(function (k) {
        var ha = Object.prototype.hasOwnProperty.call(pa, k), hb = Object.prototype.hasOwnProperty.call(pb, k);
        if (ha && !hb) fds.push({ key: k, op: 'removed', old: pa[k] });
        else if (hb && !ha) fds.push({ key: k, op: 'added', new: pb[k] });
        else if (JSON.stringify(pa[k]) !== JSON.stringify(pb[k])) fds.push({ key: k, op: 'changed', old: pa[k], new: pb[k] });
      });
      if (fds.length) { nd[id] = { op: 'changed', fields: fds }; changed.push({ id: id, op: 'changed' }); }
    });
    Object.keys(byA).forEach(function (id) {
      if (!byB[id]) { nd[id] = { op: 'removed', fields: [] }; removed.push({ id: id, op: 'removed' }); mergedNodes.push(byA[id]); }
    });
    var wa = {}, wb = {};
    (baseRec.wires || []).forEach(function (w) { wa[wireKey(w)] = w; });
    (curRec.wires || []).forEach(function (w) { wb[wireKey(w)] = w; });
    var wDiffs = 0;
    Object.keys(wb).forEach(function (k) { if (!wa[k]) { wd[k] = 'added'; wDiffs++; } });
    Object.keys(wa).forEach(function (k) { if (!wb[k]) { wd[k] = 'removed'; wDiffs++; mergedWires.push(wa[k]); } });
    return { rec: Object.assign({}, curRec, { nodes: mergedNodes, wires: mergedWires }), nodeDiffs: nd, wireDiffs: wd, summary: { changed: changed, added: added, removed: removed, wireDiffs: wDiffs } };
  }
  function applyDiffClasses() {
    var svg = $('svg');
    svg.querySelectorAll('.ng-diff-changed,.ng-diff-added,.ng-diff-removed').forEach(function (el) { el.classList.remove('ng-diff-changed', 'ng-diff-added', 'ng-diff-removed'); });
    if (!AI_DIFF.on) return;
    svg.querySelectorAll('g.ng-node').forEach(function (g) {
      var d = AI_DIFF.nodeDiffs[g.getAttribute('data-id')];
      if (d) g.classList.add('ng-diff-' + d.op);
    });
  }
  $('diffbtn').onclick = function () {
    var tgt = diffTargetForCurrent();
    if (!tgt || !REC) return;
    if (AI_DIFF.on) {
      var orig = AI_DIFF.origRec; clearAiDiff();
      if (orig) { REC = orig; nodeById = {}; (REC.nodes || []).forEach(function (n) { nodeById[n.id] = n; }); NG.show(REC, {}); applyNb(); }
      updateDiffBtn(); side(); refreshOverlays(); return;
    }
    note('Loading ' + tgt.label + ' for diff...');
    tgt.load().then(function (baseRec) {
      if (!baseRec) { note('No matching vanilla graph found for diff.'); return; }
      var orig = REC, res = computeAiDiff(REC, baseRec);
      AI_DIFF = { on: true, base: tgt.label, origRec: orig, nodeDiffs: res.nodeDiffs, wireDiffs: res.wireDiffs, summary: res.summary };
      REC = res.rec; nodeById = {}; (REC.nodes || []).forEach(function (n) { nodeById[n.id] = n; });
      NG.show(REC, {}); applyNb(); updateDiffBtn(); side(true); refreshOverlays();
      note('Diff ready: ' + res.summary.changed.length + ' changed, ' + res.summary.added.length + ' added, ' + res.summary.removed.length + ' removed, ' + res.summary.wireDiffs + ' wire diffs.');
    }).catch(function (e) { note('Could not load vanilla graph: ' + String(e && e.message || e)); });
  };

  // ---- Enemy AI <-> Map logic / events cross-links
  function renderRelatedMapLinks(s, n) {
    var g = BYKEY[S.g];
    if (!g || g.type !== 'ai') return;
    var p = n.params || {}, terms = [];
    ['EventParamKey', 'EventName', 'RequestEventName', 'BlackboardKey', 'KeyName'].forEach(function (k) { if (p[k]) terms.push(String(p[k])); });
    Object.keys(p).forEach(function (k) { if (/Event|Prison|Arrest/i.test(k) && p[k]) terms.push(String(p[k])); });
    if (/Arrest|Prison|Event/i.test(n.cls || '')) terms.push(n.cls);
    var kws = terms.join(' ').replace(/([a-z])([A-Z])/g, '$1 $2').split(/[^A-Za-z0-9_]+/).filter(function (w) { return w.length >= 4 && !/^(Bool|True|False|Event|Node|Param|Request|Execute|Blackboard|IsRequest|Query)$/i.test(w); });
    var baseKind = (MADE && MADE[g.kind]) || g.kind;
    var hits = [];
    GROUPS.forEach(function (mg) {
      if ((mg.type || 'map') !== 'map') return;
      var score = 0, why = [];
      if (mg.enemies && (mg.enemies[g.kind] || mg.enemies[baseKind])) { score += 2; why.push('places ' + (mg.enemies[g.kind] ? g.kind : baseKind)); }
      var fl = (mg.flags || []).concat(mg.events || []);
      kws.forEach(function (kw) {
        var kl = kw.toLowerCase();
        var m = fl.filter(function (x) { return x.toLowerCase().indexOf(kl) >= 0; });
        if (m.length) { score += 3; why.push(m[0]); }
      });
      if (score >= 2) hits.push({ g: mg, score: score, why: why.slice(0, 2).join(', ') });
    });
    if (!hits.length) return;
    hits.sort(function (a, b) { return b.score - a.score; });
    s.appendChild(h('div', { class: 'sec', text: 'Related map logic (' + Math.min(hits.length, 8) + ')' }));
    hits.slice(0, 8).forEach(function (it) {
      var r = h('div', { class: 'e' }, h('span', { class: 'lnk', text: it.g.map + ' · ' + logicLabel(it.g) }), ' — ' + it.why);
      r.onclick = function () { pickGroup(it.g.key); };
      s.appendChild(r);
    });
  }

  // ---- Corner Minimap
  var MM_ON = true;
  var MM_COLORS = { actor: '#4f8fd6', gamedata: '#4fc08a', operate: '#d6a24f', holdtrig: '#c06fd0', control: '#7cc4fa', neutral: '#8a8f9c' };
  function drawMinimap() {
    var box = $('minimap'), ms = $('mmsvg');
    if (!MM_ON || !REC) { box.hidden = true; return; }
    var bb = NG.getBounds(), nodes = NG.getDrawn();
    if (!bb || !nodes.length) { box.hidden = true; return; }
    box.hidden = false;
    while (ms.firstChild) ms.removeChild(ms.firstChild);
    var NS = 'http://www.w3.org/2000/svg', mw = box.clientWidth || 190, mh = box.clientHeight || 124, pad = 6;
    var sc = Math.min((mw - 2 * pad) / Math.max(bb.w, 1), (mh - 2 * pad) / Math.max(bb.h, 1));
    var ox = (mw - bb.w * sc) / 2 - bb.x0 * sc, oy = (mh - bb.h * sc) / 2 - bb.y0 * sc;
    nodes.forEach(function (n) {
      var rc = document.createElementNS(NS, 'rect');
      rc.setAttribute('x', ox + n.x * sc); rc.setAttribute('y', oy + n.y * sc);
      rc.setAttribute('width', Math.max(2, n.w * sc)); rc.setAttribute('height', Math.max(2, n.h * sc));
      rc.setAttribute('fill', MM_COLORS[n.fam] || '#8a8f9c'); rc.setAttribute('opacity', '0.85');
      ms.appendChild(rc);
    });
    var v = NG.getView(), sr = $('svg').getBoundingClientRect();
    if (sr.width > 0 && sr.height > 0 && v.k > 0) {
      var vx = -v.x / v.k, vy = -v.y / v.k, vw = sr.width / v.k, vh = sr.height / v.k;
      var vr = document.createElementNS(NS, 'rect');
      vr.setAttribute('x', ox + vx * sc); vr.setAttribute('y', oy + vy * sc);
      vr.setAttribute('width', Math.max(8, vw * sc)); vr.setAttribute('height', Math.max(8, vh * sc));
      vr.setAttribute('fill', 'rgba(106,160,255,0.18)'); vr.setAttribute('stroke', '#6aa0ff'); vr.setAttribute('stroke-width', '1.5');
      ms.appendChild(vr);
    }
    box._mm = { ox: ox, oy: oy, sc: sc };
  }
  function mmPan(ev) {
    var box = $('minimap'), mm = box._mm; if (!mm) return;
    var r = box.getBoundingClientRect(), v = NG.getView(), sr = $('svg').getBoundingClientRect();
    var wx = (ev.clientX - r.left - mm.ox) / mm.sc, wy = (ev.clientY - r.top - mm.oy) / mm.sc;
    NG.setView(sr.width / 2 - wx * v.k, sr.height / 2 - wy * v.k, v.k);
  }
  $('minimap').addEventListener('pointerdown', function (ev) {
    ev.stopPropagation(); mmPan(ev);
    var box = $('minimap'); box.setPointerCapture(ev.pointerId);
    function mv(e) { mmPan(e); }
    function up() { box.removeEventListener('pointermove', mv); box.removeEventListener('pointerup', up); }
    box.addEventListener('pointermove', mv); box.addEventListener('pointerup', up);
  });
  $('mapbtn').onclick = function () { MM_ON = !MM_ON; $('mapbtn').setAttribute('aria-pressed', MM_ON ? 'true' : 'false'); drawMinimap(); };
  NG.onViewChange(drawMinimap);

  // ---- In-graph Find (Ctrl+F)
  var GF = { hits: [], idx: -1 };
  function runGFind(jumpFirst) {
    var q = $('gfq').value.trim().toLowerCase(), svg = $('svg');
    svg.querySelectorAll('.ng-search-hit').forEach(function (e) { e.classList.remove('ng-search-hit'); });
    GF.hits = []; GF.idx = -1;
    if (!q || !REC) { $('gfcnt').textContent = ''; return; }
    (REC.nodes || []).forEach(function (n) {
      var hay = [n.id, n.cls, n.short || '', n.title || '', JSON.stringify(n.params || {}), JSON.stringify(n.actor || {})].join(' ').toLowerCase();
      if (hay.indexOf(q) >= 0) GF.hits.push(n.id);
    });
    GF.hits.forEach(function (id) { var g = svg.querySelector('g.ng-node[data-id="' + id.replace(/["\\]/g, '') + '"]'); if (g) g.classList.add('ng-search-hit'); });
    if (!GF.hits.length) { $('gfcnt').textContent = '0 / 0'; return; }
    if (jumpFirst) stepGFind(1); else $('gfcnt').textContent = GF.hits.length + ' hits';
  }
  function stepGFind(dir) {
    if (!GF.hits.length) return;
    GF.idx = (GF.idx + dir + GF.hits.length) % GF.hits.length;
    var id = GF.hits[GF.idx];
    $('gfcnt').textContent = (GF.idx + 1) + ' / ' + GF.hits.length;
    NG.select(id); NG.focusNode(id);
    S.n = id; selWire = null; side(true);
  }
  function openGFind() { $('gfind').hidden = false; $('gfq').focus(); $('gfq').select(); runGFind(false); }
  function closeGFind() { $('gfind').hidden = true; $('svg').querySelectorAll('.ng-search-hit').forEach(function (e) { e.classList.remove('ng-search-hit'); }); GF = { hits: [], idx: -1 }; }
  $('findbtn').onclick = function () { if ($('gfind').hidden) openGFind(); else closeGFind(); };
  $('gfq').addEventListener('input', function () { runGFind(false); });
  $('gfq').addEventListener('keydown', function (e) { if (e.key === 'Enter') { e.preventDefault(); stepGFind(e.shiftKey ? -1 : 1); } else if (e.key === 'Escape') { e.preventDefault(); closeGFind(); } });
  $('gfprev').onclick = function () { stepGFind(-1); };
  $('gfnext').onclick = function () { stepGFind(1); };
  $('gfclose').onclick = closeGFind;
  document.addEventListener('keydown', function (e) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f' && REC) { e.preventDefault(); openGFind(); }
  });

  // ---- Mod Design Spec / Annotate mode
  var SPECKEY = 'logic-graphs.spec';
  var SPEC = {};
  try { SPEC = JSON.parse(localStorage.getItem(SPECKEY) || '{}') || {}; } catch (e) { SPEC = {}; }
  function saveSpec() { try { localStorage.setItem(SPECKEY, JSON.stringify(SPEC)); } catch (e) { /* none */ } updateSpecBtn(); applySpecClasses(); }
  function specId(gk, nid) { return gk + '::' + nid; }
  function specCount() { return Object.keys(SPEC).length; }
  function updateSpecBtn() { var n = specCount(); $('specbtn').textContent = n ? 'spec (' + n + ')' : 'spec'; }
  function applySpecClasses() {
    var svg = $('svg'), gk = viewKey();
    svg.querySelectorAll('.ng-annotated').forEach(function (e) { e.classList.remove('ng-annotated'); });
    if (!gk) return;
    svg.querySelectorAll('g.ng-node').forEach(function (g) {
      if (SPEC[specId(gk, g.getAttribute('data-id'))]) g.classList.add('ng-annotated');
    });
  }
  function renderAnnotationBox(s, n) {
    var gk = viewKey(); if (!gk) return;
    var id = specId(gk, n.id), cur = SPEC[id] || { intent: 'change', note: '' };
    s.appendChild(h('div', { class: 'sec', text: 'Mod design note' }));
    var box = h('div', { class: 'note-box' });
    var sel = h('select', { 'aria-label': 'mod intent' });
    ['change', 'remove', 'add', 'keep', 'question'].forEach(function (v) { var o = h('option', { value: v, text: v }); if (cur.intent === v) o.selected = true; sel.appendChild(o); });
    var ta = h('textarea', { placeholder: 'Describe desired mod change for this node...' }); ta.value = cur.note || '';
    var sv = h('button', { text: 'save note' }), rm = h('button', { text: 'clear' });
    sv.onclick = function () {
      var txt = ta.value.trim();
      if (!txt) { delete SPEC[id]; } else { SPEC[id] = { graph: gk, node: n.id, cls: n.cls, intent: sel.value, note: txt, params: n.params || {} }; }
      saveSpec(); note(txt ? 'Saved mod design note.' : 'Cleared note.');
    };
    rm.onclick = function () { delete SPEC[id]; ta.value = ''; saveSpec(); note('Cleared note.'); };
    box.appendChild(h('div', { class: 'note-row' }, h('span', { class: 'lab', text: 'intent' }), sel, sv, rm));
    box.appendChild(ta);
    s.appendChild(box);
  }
  function specMarkdown() {
    var keys = Object.keys(SPEC);
    if (!keys.length) return '# Mod Design Spec\n\nNo annotations yet. Select any node and add a "Mod design note" in the details panel.';
    var byG = {};
    keys.forEach(function (k) { var it = SPEC[k]; (byG[it.graph] = byG[it.graph] || []).push(it); });
    var lines = ['# Mod Design Spec', ''];
    Object.keys(byG).sort().forEach(function (gk) {
      lines.push('## ' + gk);
      byG[gk].forEach(function (it) {
        lines.push('- **[' + it.intent.toUpperCase() + ']** `' + it.cls + '` (node `#' + it.node + '`): ' + it.note);
      });
      lines.push('');
    });
    return lines.join('\n');
  }
  function renderSpecPop() {
    var b = $('specbody'); b.replaceChildren();
    b.appendChild(h('pre', { text: specMarkdown() }));
  }
  $('specbtn').onclick = function () { var p = $('specpop'); p.hidden = !p.hidden; if (!p.hidden) renderSpecPop(); };
  $('specclose').onclick = function () { $('specpop').hidden = true; };
  $('specclear').onclick = function () { SPEC = {}; saveSpec(); renderSpecPop(); side(); };
  $('speccopy').onclick = function () {
    var md = specMarkdown();
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(md).then(function () { note('Copied spec markdown to clipboard.'); }, function () { note('Copy failed; select text in the box.'); });
    else note('Clipboard unavailable; select text in the box.');
  };
  function refreshOverlays() { applyDiffClasses(); applySpecClasses(); drawMinimap(); updateSpecBtn(); }
  if (typeof ResizeObserver !== 'undefined') {
    var roT = null;
    new ResizeObserver(function () {
      clearTimeout(roT);
      roT = setTimeout(function () { drawMinimap(); }, 60);
    }).observe($('stage'));
  }

  function knownKey(k) { return (!!BYKEY[k] && BYKEY[k].type !== 'gate' && BYKEY[k].type !== 'gatemap') || (PV.isKey(k) && !!BYKEY[PV.kindOf(k)] && BYKEY[PV.kindOf(k)].type === 'kind') || !!ensureAiEntry(k) || !!ensureEvFlowEntry(k); }
  function routeGate() {   // gate=<id, module or tail> names the group that holds the gate: g and m follow it; an unknown gate is dropped with a note
    if (!S.gate) return;
    var id = resolveGate(S.gate);
    if (id) { S.gate = id; S.g = GATEOF[id]; S.m = BYKEY[S.g] ? (BYKEY[S.g].map || '') : ''; S.n = S.gv === '1' ? S.n : ''; S.gm = ''; } else { note('No gate matches "' + S.gate + '".'); S.gate = ''; }
    if (!S.gate || S.gv !== '1') S.gv = '';   // gv=1 only with a gate
  }
  function routeGm() {   // gm=<map>: the whole map is drawn (gates.json maps.<map>); an unknown map is dropped with a note
    if (!S.gm) return;
    if (!BYKEY['gatemap:' + S.gm]) { note('No whole map ' + S.gm + ' (it has no gate).'); S.gm = ''; return; }
    S.g = ''; S.gate = ''; S.gv = ''; S.m = S.gm;
  }
  function applyState(next) {   // from the hash (back/forward) or the manager
    var old = viewKey();
    S = next; routeGate(); routeGm();
    var gchg = viewKey() !== old;
    syncControls(); applyFilters();
    if (typeof Palette !== 'undefined' && IDX) { if (S.q.trim() && !viewKey()) Palette.open(S.q); else Palette.close(); }
    if (S.q.trim().length >= 2) deepSearch();
    if (S.g && !knownKey(S.g)) { S.g = ''; S.n = ''; }
    if (gchg || (!REC && viewKey())) return openGroup(viewKey(), !!S.gate);
    if (REC && GVIEW) { if (GVIEW.drawn !== S.h) { drawGate(); } drawRoleBar(); drawHead(); side(!!S.gate); return; }
    if (REC && PV.active()) { PV.sync(); drawHead(); side(); return; }
    if (REC) { NG.setGameData(S.gd !== '0'); applyNb(); drawHead(); drawChips(); side(!!S.gate); }
  }
  if (!framed) {
    window.addEventListener('hashchange', function () { var s = location.hash.replace(/^#/, ''); if (s !== ser()) { applyState(parse(s)); lastSent = ser(); } });
  }
  window.addEventListener('message', function (ev) {
    if (!framed || ev.source !== window.parent) return; var m = ev.data;
    if (!m || typeof m !== 'object' || m.t !== 'ootrr-parent' || m.v !== 1) return;
    if (m.op === 'init' || m.op === 'link') { if (typeof m.s === 'string' && (m.s || m.op === 'link')) { applyState(parse(m.s)); lastSent = ser(); } inited = true; flush(); }
  });

  // ---- start
  function status() {
    return fetch('/api/status', { cache: 'no-store' }).then(function (r) { return r.json(); }).then(function (st) {
      var found = null;
      ((st && st.services) || []).forEach(function (s) { (s.ui || []).forEach(function (u) { if (found === null && u && u.kind === 'link' && u.title === 'Map' && typeof u.href === 'string') found = u.href; }); });
      return found;
    }).catch(function () { return null; });
  }
  $('cnt').textContent = 'connecting...';
  Promise.all([getJson(BASE + 'index.json'), status()]).then(function (res) {
    IDX = res[0]; MAPBASE = res[1];
    if (!IDX || !Array.isArray(IDX.groups) || !IDX.maps) throw new Error('index.json has no groups and maps: ootrr-devtools could not read the game (check its romfs argument and its log).');
    // gate entries also give GINFO (room, module and own map of a gate for the drawer's rows); gate and gatemap entries are in GROUPS too (the palette's Gates and Whole maps, the routes), the drawer's lists read map, kind and ai ones
    IDX.groups.forEach(function (g) {
      if (g.type !== 'gate' || !/^gate:/.test(g.key || '')) return;
      if (g.room !== undefined && g.room !== null && g.module) { GINFO[g.key.slice(5)] = { room: String(g.room), module: String(g.module), map: g.map || '' }; return; }   // the exporter's own fields
      var m = /^(\S+) room (\S+) - ([\s\S]*)$/.exec(g.title || '');   // fallback for an older index: the human title
      if (m) GINFO[g.key.slice(5)] = { room: m[2] === '?' ? '?' : m[2], module: m[3], map: g.map || m[1] };
    });
    GROUPS = IDX.groups.filter(function (g) { var t = g.type || 'map'; return t === 'map' || t === 'kind' || t === 'ai' || t === 'seq' || t === 'evflow' || t === 'gate' || t === 'gatemap'; }).sort(function (a, b) { var x = a.logic || a.file || a.key, y = b.logic || b.file || b.key; return a.map < b.map ? -1 : a.map > b.map ? 1 : x < y ? -1 : x > y ? 1 : (a.key < b.key ? -1 : 1); });
    var ks = {}; GROUPS.forEach(function (g) { BYKEY[g.key] = g; gateIds(g).forEach(function (id) { GATEOF[id] = g.key; }); Object.keys(g.enemies || {}).forEach(function (k) { ks[k] = 1; }); });
    MAPS = Object.keys(IDX.maps).sort(); KINDS = Object.keys(ks).sort();
    GROUPS.forEach(function (g) {
      var fs = {};
      Object.keys(g.classes || {}).forEach(function (c) { CLSCOUNT[c] = (CLSCOUNT[c] || 0) + 1; fs[famOf(c)] = 1; });
      Object.keys(fs).forEach(function (f) { FAMCOUNT[f] = (FAMCOUNT[f] || 0) + 1; });
    });
    CLASSES = Object.keys(CLSCOUNT).sort();
    if (!framed) S = parse(location.hash.replace(/^#/, ''));
    routeGate(); routeGm();
    if (S.g && !knownKey(S.g)) { S.g = ''; S.n = ''; S.gate = ''; S.gv = ''; }
    if (S.m && !IDX.maps[S.m]) S.m = '';
    if (S.g) S.m = BYKEY[S.g] ? (BYKEY[S.g].map || '') : '';
    if (S.gm) S.m = S.gm;
    lastSent = ser();
    fillSelects(); syncControls(); applyFilters(); drawChips(); drawHead(); side(); updateSpecBtn();
    startPalette(); watchGate(); loadMade();
    if (S.q.trim().length >= 2) deepSearch();
    if (viewKey()) openGroup(viewKey(), !!S.gate || !!S.gm); else if (S.q.trim()) Palette.open(S.q);   // a #q= link with no graph opens the palette on that query
    if (framed) { post({ op: 'ready' }); setTimeout(function () { inited = true; flush(); }, 2500); }
    window.GraphBridge = {
      openGroup: function (key, opts) {
        opts = opts || {};
        var target = key;
        if (!BYKEY[target] && opts.hash) {
          var tail = '#' + String(opts.hash);
          var hit = GROUPS.find(function (x) { return x.type === 'map' && String(x.key).slice(-tail.length) === tail; });
          if (hit) target = hit.key;
        }
        if (!BYKEY[target] && opts.logic) {
          var hit2 = GROUPS.find(function (x) { return x.type === 'map' && String(x.logic || '').indexOf(opts.logic) >= 0 && (!opts.map || x.map === opts.map || x.scene === opts.map); });
          if (hit2) target = hit2.key;
        }
        if (!BYKEY[target]) { note('No logic graph found for ' + (key || opts.logic || opts.hash)); return; }
        pickGroup(target);
        if (opts.actorHash) {
          var want = String(opts.actorHash);
          setTimeout(function () {
            if (!REC || !REC.nodes) return;
            var nd = REC.nodes.find(function (n) { return n.actor && (n.actor.dec_hash === want || n.actor.hash === want); });
            if (nd) jump(nd.id);
          }, 260);
        }
      },
      openKind: function (kind) { if (BYKEY[kind]) pickKind(kind); else note('No actor pack ' + kind); },
      openEventFlow: function (name) { openEventFlow(name); }
    };
    if (window._pendingBridge) { var fn = window._pendingBridge; window._pendingBridge = null; fn(window.GraphBridge); }
  }).catch(function (e) { fail(String(e && e.message || e)); });
})();
