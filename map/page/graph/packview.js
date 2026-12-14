// packview.js: the pack view of one enemy kind on the Logic Graphs page. The files of the kind's actor pack and which file names which,
// drawn by the same viewer (node-graph.js) as a record: kind box -> pack box -> one group box per shown file type -> file boxes, file-names-file wires,
// and the boxes outside the pack. Data: /data/logic-graphs/kinds.json ({mod, kinds}), read once, on the first kind opened.
// PackView.build() is pure (no page needed); PackView.attach(env) wires it to the page (logic-graphs.js passes env). No innerHTML, no eval: data only becomes text.
var PackView = (function () {
  'use strict';
  // the file types (the old Kind graphs page's list): chips show every type but the first three; `hidden` ones start switched off
  var TYPES = [
    { key: 'kind', label: 'Kind', what: 'the enemy kind itself', color: '#2b3445' },
    { key: 'pack', label: 'Actor pack', what: 'the .pack.zs the game loads for the kind', color: '#4a5568' },
    { key: 'group', label: 'Type of file', what: 'a heading that gathers the files of one type', color: '#6b7686' },
    { key: 'brain', label: 'Brain', what: 'AI graphs named .brain.: pick what the enemy does next', color: '#cc3b30' },
    { key: 'actionseq', label: 'Action sequences', what: 'AI graphs named .actionseq. or .interruptseq.: the fight and interrupt sequences', color: '#d9822b' },
    { key: 'action', label: 'Actions', what: 'the other AI graphs of the pack (the action root)', color: '#b0568a' },
    { key: 'module', label: 'Modules', what: 'AI graphs named .module.: reusable pieces an action or the brain calls', color: '#8450c4' },
    { key: 'bsa', label: 'Behaviour settings', what: 'BSA parameter files: how the sequences are tuned (Game/BSA, BSA)', color: '#3d7cc4' },
    { key: 'perception', label: 'Perception', what: 'what the enemy sees and hears, what it draws attention to', color: '#1f9a9a' },
    { key: 'params', label: 'Parameters', what: 'Component, GameParameter, GameBalance, Life, Drop and other parameter files', color: '#2f9462' },
    { key: 'actor', label: 'Actor parameter', what: "the actor's own parameter file, which names the components", color: '#a8860f' },
    { key: 'physics', label: 'Physics', what: 'Phive and Chemical: bodies, shapes, ragdoll, character controller', color: '#7a8190', hidden: true },
    { key: 'model', label: 'Model, animation, effects', what: 'model, animation, sound and effect references', color: '#9b6b4a', hidden: true },
    { key: 'other', label: 'Other', what: 'anything else in the pack', color: '#5f6672', hidden: true },
    { key: 'external', label: 'AI graphs outside the pack', what: 'an AI graph or module the pack calls but does not hold (a shared pack)', color: '#8b5fbf' },
    { key: 'extfile', label: 'Other files outside the pack', what: 'a parameter, model or other file the pack names but does not hold (a shared pack or the work folder)', color: '#8b95a5', hidden: true }
  ];
  var TBY = {}; TYPES.forEach(function (t) { TBY[t.key] = t; });
  var CHIPS = TYPES.filter(function (t) { return ['kind', 'pack', 'group'].indexOf(t.key) < 0; });
  var DIFFERS = ['changed', 'added', 'removed'];
  var SHORT = 30;

  function cut(s, n) { s = String(s); return s.length > n ? s.slice(0, n - 1) + '…' : s; }
  function fileLabel(p) {   // [first line, second line] of a file box
    p = String(p); var nm = p.split('/').pop(), dir = p.split('/').slice(0, -1).join('/');
    if (/\.ainb$/.test(nm)) return [nm.replace(/\.ainb$/, ''), 'AI graph'];
    return [nm.split('.')[0], dir || '(top)'];
  }
  function defaultHidden() { var o = {}; TYPES.forEach(function (t) { if (t.hidden) o[t.key] = true; }); return o; }
  function parseHidden(s) {   // the address key h: '' = the defaults, 'none' = nothing hidden, else a comma list of type keys
    if (!s) return defaultHidden();
    var o = {}; if (s === 'none') return o;
    String(s).split(',').forEach(function (k) { if (TBY[k]) o[k] = true; });
    return o;
  }
  function serHidden(hid) {   // '' when it is the default set, 'none' when nothing is hidden
    var a = TYPES.filter(function (t) { return hid[t.key]; }).map(function (t) { return t.key; }), d = TYPES.filter(function (t) { return t.hidden; }).map(function (t) { return t.key; });
    if (a.join(',') === d.join(',')) return '';
    return a.length ? a.join(',') : 'none';
  }
  function counts(rec) {   // files of the pack by type, and the outside files by type (for the chips and the card)
    var c = {};
    (rec.members || []).forEach(function (m) { c[m.type] = (c[m.type] || 0) + 1; });
    (rec.external || []).forEach(function (e) { c[e.type] = (c[e.type] || 0) + 1; });
    return c;
  }
  function differOf(m) { return DIFFERS.indexOf(m.differ) >= 0 ? m.differ : ''; }

  // build(rec, {hidden:{type:true}, only:bool}) -> {record, meta{id: facts}, wires, byPath, shown, only}
  // the record is the viewer's shape: nodes with a short (big title) and cls (small line), wires {from:[id,pin], to:[id,pin], kind, name}
  function build(rec, o) {
    o = o || {}; var hid = o.hidden || {}, only = !!(o.only && rec.differs);
    var nodes = [], wires = [], meta = {}, byPath = {}, shown = 0, drawn = 0;
    function box(id, short, cls, m) { nodes.push({ id: id, short: cut(short, SHORT), cls: cut(cls, 44), ins: [], outs: [] }); m.id = id; meta[id] = m; }
    function wire(a, b, kind, means, quiet) { wires.push({ from: [a, 'out'], to: [b, 'in'], kind: kind, name: quiet ? '' : means, means: means, quiet: !!quiet }); }
    box('k', rec.title || rec.kind, rec.kind + (rec.custom ? ' (our copy)' : ''), { role: 'kind', type: 'kind', label: rec.title || rec.kind, what: TBY.kind.what, tip: (rec.title || rec.kind) + '\n' + rec.kind });
    if (!rec.in_build) return { record: { nodes: nodes, wires: wires, frames: [] }, meta: meta, wires: wires, byPath: byPath, shown: 0, only: false };
    var members = rec.members || [], pk = rec.kind + '.pack.zs', vis = {}, perType = {}, idx = {};
    members.forEach(function (m, i) { idx[m.name] = i; });
    box('p', pk, members.length + ' files', { role: 'pack', type: 'pack', label: pk, what: TBY.pack.what, tip: pk + '\n' + TBY.pack.what });
    wire('k', 'p', 'signal', 'loads', false);
    members.forEach(function (m, i) {
      if (only && !differOf(m)) return;
      shown++;   // the files that stay after "only what differs" (hidden types are counted: the chips show them again)
      if (hid[m.type]) return;
      vis[i] = true; drawn++; perType[m.type] = (perType[m.type] || 0) + 1;
    });
    var order = TYPES.filter(function (t) { return perType[t.key]; });
    order.forEach(function (t) {
      box('g:' + t.key, t.label + ' (' + perType[t.key] + ')', t.what, { role: 'group', type: t.key, label: t.label, n: perType[t.key], what: t.what, tip: t.label + ' (' + perType[t.key] + ')\n' + t.what });
      wire('p', 'g:' + t.key, 'signal', 'holds ' + perType[t.key], false);
    });
    members.forEach(function (m, i) {
      if (!vis[i]) return;
      var l = fileLabel(m.name), d = differOf(m), id = 'f' + i;
      box(id, l[0], l[1] + (d ? ' · ' + d : ''), { role: 'file', type: m.type, i: i, label: l[0], path: m.name, bytes: m.size, hash: m.hash, differ: d, diff: m.diff || null, fields: m.fields || null, field_diff: m.field_diff || null, paired_with: m.paired_with || '', graph: m.graph || '', what: (TBY[m.type] || {}).what || '',
        tip: l[0] + '\n' + m.name + (d ? '\n' + d + ' from the original' : '') + (m.graph ? '\ndouble-click: open its nodes' : '') });
      byPath[m.name] = id;
      wire('g:' + m.type, id, 'link', 'in this type', true);
    });
    var seen = {};
    (rec.refs || []).forEach(function (r) {
      var a = idx[r.from], b = idx[r.to], k = r.from + '\u0000' + r.to;
      if (a === undefined || b === undefined || !vis[a] || !vis[b] || seen[k]) return;
      seen[k] = true; wire('f' + a, 'f' + b, 'signal', 'names', true);
    });
    if (!only) {
      (rec.external || []).forEach(function (e, x) {
        if (hid[e.type]) return;
        var from = (e.from || []).filter(function (n) { return idx[n] !== undefined && vis[idx[n]]; });
        if (!from.length) return;   // a box nothing visible names would float alone
        var l = fileLabel(e.name), id = 'x' + x;
        box(id, l[0], 'outside the pack · ' + l[1], { role: 'ext', type: e.type, label: l[0], path: e.name, what: 'named by a file of this pack, held elsewhere', tip: l[0] + '\n' + e.name + '\nnamed by a file of this pack, held elsewhere' });
        byPath[e.name] = id;
        from.forEach(function (n) { wire('f' + idx[n], id, 'signal', 'names', true); });
      });
    }
    return { record: { nodes: nodes, wires: wires, frames: [] }, meta: meta, wires: wires, byPath: byPath, shown: shown, drawn: drawn, only: only };
  }

  function modName(path) {   // the built mod's folder name from its romfs path (no machine path is shown)
    var p = String(path || '').replace(/\\/g, '/').replace(/\/+$/, '').split('/').filter(Boolean);
    if (!p.length) return '';
    var i = p.lastIndexOf('mods');
    if (i >= 0 && p[i + 1]) return p[i + 1];
    return p[p.length - 1] === 'romfs' && p.length > 1 ? p[p.length - 2] : p[p.length - 1];
  }

  // ---- pure texts of the details card (tested in node)
  function bytesStr(n) { return (typeof n === 'number' ? String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ',') : '?') + ' bytes'; }
  function packText(rec, mod) {   // "<path>, <bytes>, read from the game | the built mod: <folder>"; rec.pack is null when the kind is not in the build
    var p = rec.pack; if (!p) return '';
    return (p.path || rec.kind + '.pack.zs') + ', ' + bytesStr(p.bytes) + ', read from ' + (p.source === 'mod' ? 'the built mod' + (mod ? ': ' + mod : '') : 'the game');
  }
  function goalText(rec) {   // "yes: <tag>" / "no: <tag>"; '' when the data has no goal field
    if (typeof rec.goal !== 'boolean') return '';
    return (rec.goal ? 'yes' : 'no') + (rec.goal_tag ? ': ' + rec.goal_tag : '');
  }
  function badgeOf(rec, kinds) {   // [css class, text]: custom copy, original (not a goal kind and some copy's made_from), goal kind
    if (rec.custom) return ['custom', 'custom copy'];
    var copyOf = false; Object.keys(kinds || {}).forEach(function (k) { if (kinds[k].made_from === rec.kind) copyOf = true; });
    if (rec.goal === false && copyOf) return ['orig', 'original'];
    if (typeof rec.goal !== 'boolean' && copyOf) return ['orig', 'original'];
    return ['goal', 'goal kind'];
  }
  function diffLists(diff) {   // [{cls, title, items, total, more}] for the names added (add) and removed (rem), "more" = names not listed
    if (!diff) return [];
    var out = [];
    [['add', 'Names the copy has and the original has not'], ['rem', 'Names the original has and the copy has not']].forEach(function (p) {
      var a = diff[p[0]] || [], tot = typeof diff[p[0] + '_total'] === 'number' ? diff[p[0] + '_total'] : a.length;
      if (a.length) out.push({ cls: p[0], title: p[1], items: a, total: tot, more: Math.max(0, tot - a.length) });
    });
    return out;
  }
  function diffNotes(diff, status, sizeSame) {   // the notes under the lists: the data's own note, the $parent note, the values-only note
    if (!diff) return [];
    var n = [], add = diff.add || [], rem = diff.rem || [];
    if (diff.note) n.push(String(diff.note));
    if (add.indexOf('$parent') >= 0 && !diff.note) n.push('This copy’s actor file only names its parent: everything it lacks here is inherited from the original through $parent.');
    if (status === 'changed' && !add.length && !rem.length && !diff.add_total && !diff.rem_total) n.push('The names inside are the same: only values (numbers, offsets) differ.');
    return n;
  }

  var KINDS_PAGE = '../enemy-kinds-enemy-kinds/kinds.html';   // the Enemy kinds page's static URL (services.json: "Enemy kinds"), beside this page's own folder

  function attach(env) {
    var h = env.h, $ = env.$;
    var DATA = { mod: '', kinds: {} }, askedOne = {};
    var C = { kind: '', rec: null, built: null, hid: {}, only: false, sel: '', wire: null };
    var mem = { kind: '', h: '', d: '', n: '' };
    function S() { return env.S(); }
    function isKey(g) { return typeof g === 'string' && g.indexOf('kind:') === 0 && g.length > 5; }
    function kindOf(g) { return isKey(g) ? g.slice(5) : ''; }
    function active() { return isKey(S().g); }
    function loadOne(kid) {
      if (DATA.kinds[kid]) return Promise.resolve(DATA.kinds[kid]);
      if (!askedOne[kid]) {
        askedOne[kid] = env.getJson('/api/graph/pack?kind=' + encodeURIComponent(kid)).then(function (d) {
          if (!d || typeof d !== 'object' || !d.kind) throw new Error('No actor pack record for ' + kid);
          if (d.mod) DATA.mod = d.mod;
          DATA.kinds[kid] = d.kind;
          return d.kind;
        }).catch(function (e) { delete askedOne[kid]; throw e; });
      }
      return askedOne[kid];
    }
    function row(k, v) { return h('div', { class: 'row' }, h('span', { class: 'k', text: k + ': ' }), typeof v === 'string' ? document.createTextNode(v) : v); }
    function kv(k, v) { return h('tr', {}, h('td', { text: k }), h('td', {}, typeof v === 'string' ? document.createTextNode(v) : v)); }
    function sec(text) { return h('div', { class: 'sec', text: text }); }
    function typeLabel(t) { return (TBY[t] || { label: t }).label; }
    function modText() { var n = modName(DATA && DATA.mod); return n || ''; }

    // ---- the viewer: page-side marks after each draw (classes, hover texts, arrow labels); the viewer itself is not edited
    function mark() {
      var b = C.built, svg = $('svg'); if (!b || !active()) return;
      var gs = svg.querySelectorAll('g.ng-node:not([data-pv])');
      for (var i = 0; i < gs.length; i++) {
        var g = gs[i], m = b.meta[g.getAttribute('data-id')]; if (!m) continue;
        g.setAttribute('data-pv', '1'); g.classList.add('pv-t-' + (m.role === 'file' || m.role === 'ext' || m.role === 'group' ? m.type : m.role));
        g.classList.add('pv-' + m.role); if (m.differ) g.classList.add('pv-' + m.differ);
        var t = g.querySelector('title'); if (t) t.textContent = m.tip;
        if (m.graph) g.classList.add('pv-graph');
      }
      if (!gs.length) return;
      var ws = svg.querySelectorAll('g.ng-wires > g.ng-wire');
      if (ws.length !== b.wires.length) return;
      for (var j = 0; j < ws.length; j++) {
        var w = b.wires[j], hit = ws[j].querySelector('.ng-hit title'), line = ws[j].querySelector('.ng-line');
        if (hit) hit.textContent = w.quiet ? 'a name stored inside the first file that is the second file’s name' : w.means;
        if (!w.quiet && line && line.getTotalLength) {
          try {
            var len = line.getTotalLength(), p = line.getPointAtLength(len / 2), tx = document.createElementNS('http://www.w3.org/2000/svg', 'text');
            tx.setAttribute('class', 'pv-wl'); tx.setAttribute('x', p.x); tx.setAttribute('y', p.y - 4); tx.setAttribute('text-anchor', 'middle'); tx.textContent = w.means;
            ws[j].appendChild(tx);
          } catch (e) { /* no label */ }
        }
      }
    }
    var obs = null;
    function watch() {   // the viewer redraws on re-layout and fold: mark the fresh boxes
      if (obs || typeof MutationObserver === 'undefined') return;
      obs = new MutationObserver(function () { if (active() && C.built) mark(); });
      obs.observe($('svg'), { childList: true, subtree: true });
    }
    function centreOn(id) {
      if (env.NG && typeof env.NG.focusNode === 'function' && env.NG.focusNode(id)) return;
      var g = $('svg').querySelector('g.ng-node[data-id="' + id + '"]'), svg = $('svg'); if (!g) return;
      var r = svg.getBoundingClientRect(), b = g.getBoundingClientRect(), dx = r.left + r.width / 2 - (b.left + b.width / 2), dy = r.top + r.height / 2 - (b.top + b.height / 2);
      var vp = svg.querySelector('.ng-viewport'), m = /scale\(([-\d.e]+)\)/.exec(vp ? vp.getAttribute('transform') || '' : ''), k = m ? parseFloat(m[1]) : 1;
      var n = 3, F = Math.pow(1.15, n), up = k * F <= 4, mult = up ? F : 1 / F;
      var f = 1 - 1 / mult, p1 = { x: r.left + 10, y: r.top + 10 }, p2 = { x: p1.x + dx / f, y: p1.y + dy / f };
      function wheel(at, dir) { for (var i = 0; i < n; i++) svg.dispatchEvent(new WheelEvent('wheel', { deltaY: dir * 100, clientX: at.x, clientY: at.y, bubbles: true, cancelable: true })); }
      wheel(p1, up ? -1 : 1); wheel(p2, up ? 1 : -1);
    }

    // ---- the bar: type chips and "only what differs"
    function drawBar() {
      var bar = $('pvbar'), rec = C.rec; bar.replaceChildren(); bar.hidden = !rec;
      if (!rec) return;
      var cnt = counts(rec);
      if (!rec.in_build) { bar.appendChild(h('span', { class: 'lab', text: 'No pack to draw: ' + noPack(rec) })); return; }
      CHIPS.forEach(function (t) {
        if (!cnt[t.key]) return;
        var off = !!C.hid[t.key], c = h('span', { class: 'chip pv-chip' + (off ? ' off' : ''), role: 'button', tabindex: '0', 'aria-pressed': off ? 'false' : 'true', text: t.label + ' ' + cnt[t.key], title: t.what + (off ? ' (hidden: click to show)' : ' (click to hide)') });
        c.style.background = t.color;
        function flip() { if (C.hid[t.key]) delete C.hid[t.key]; else C.hid[t.key] = true; S().h = serHidden(C.hid); remember(); draw(); env.side(false); env.save(); }
        c.onclick = flip; c.onkeydown = function (e) { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); flip(); } };
        bar.appendChild(c);
      });
      if (rec.differs) {
        var cb = h('input', { type: 'checkbox', id: 'pvonly' }); cb.checked = C.only;
        cb.onchange = function () { S().d = cb.checked ? '1' : ''; C.only = cb.checked; remember(); draw(); if (C.only && !C.built.shown) env.note('No file differs.'); env.side(false); env.save(); };
        bar.appendChild(h('label', { class: 'pvonly', title: 'hide the files that are the same as in ' + (rec.made_from || 'the original') + ' and the files outside the pack' }, cb, 'only what differs from the original'));
      }
    }
    function noPack(rec) {
      if (rec.in_build) return '';
      var mn = modText();
      return 'this kind’s pack is not in ' + (mn ? 'the built mod read (' + mn + ')' : 'a built mod: none was read when the data was made');
    }
    function remember() { var s = S(); mem = { kind: C.kind, h: s.h, d: s.d, n: s.n }; }

    // ---- drawing
    function draw() {
      var s = S(), rec = C.rec;
      C.only = !!(s.d === '1' && rec.differs);
      C.built = build(rec, { hidden: C.hid, only: C.only });
      C.wire = null;
      env.NG.show(C.built.record, {});
      mark(); drawBar();
      env.hint('drag the background to pan, the wheel to zoom, a box to move it, click a box or an arrow for its details' + (rec.in_build ? '; double-click an AI graph file to open its nodes' : ''));
      var id = s.n ? C.built.byPath[s.n] : '';
      if (s.n && !id) s.n = '';
      C.sel = id || '';
      if (id) env.NG.select(id);
    }
    function open(kid, alive) {
      env.NG.show(null, {});
      document.body.classList.add('pack');
      env.hint('loading actor pack ' + kid + '...');
      return loadOne(kid).then(function (rec) {
        if (!alive()) return null;
        if (!rec) throw new Error('No actor pack record for ' + kid);
        C.kind = kid; C.rec = rec; C.hid = parseHidden(S().h);
        draw(); remember();
        return C.built.record;
      });
    }
    function leave() { document.body.classList.remove('pack'); $('pvbar').hidden = true; $('pvbar').replaceChildren(); C.rec = null; C.built = null; C.sel = ''; C.wire = null; }
    function sync() {   // the address changed under us (back/forward, a link): hidden types, only-differs and the selected file come from it
      if (!C.rec) return;
      C.hid = parseHidden(S().h); draw(); remember();
    }
    function recall(kid) { return mem.kind === kid ? { h: mem.h, d: mem.d, n: '' } : { h: '', d: '', n: '' }; }
    function select(sel) {   // the viewer's onSelect
      var s = S(); C.wire = null;
      if (!sel) { C.sel = ''; s.n = ''; return; }
      if (sel.type === 'node') { C.sel = sel.item.id; var m = C.built && C.built.meta[C.sel]; s.n = m && m.path ? m.path : ''; remember(); return; }
      C.sel = ''; s.n = ''; C.wire = sel.item;
    }
    function showFile(i) {   // from a list: unhide its type, leave "only what differs" if the file is the same, draw, select, centre
      var m = C.rec.members[i], s = S();
      if (C.hid[m.type]) { delete C.hid[m.type]; s.h = serHidden(C.hid); }
      if (s.d === '1' && !differOf(m)) s.d = '';
      s.n = m.name; draw(); remember(); env.side(true); env.save(true); centreOn('f' + i);
    }
    function jumpTo(id) {
      var m = C.built && C.built.meta[id]; if (!m) return;
      C.wire = null; C.sel = id; S().n = m.path || ''; remember();
      env.NG.select(id); centreOn(id); env.side(true); env.save(true);
    }

    // ---- links
    function tableState(id) { return 'f.id=' + encodeURIComponent(id) + '&f.copy=@&row=' + encodeURIComponent(id); }
    function kindsLink(id) {
      var dt = null; try { dt = window.parent && window.parent.DevTools; } catch (e) { dt = null; }
      if (dt && typeof dt.openData === 'function') {
        var b = h('button', { text: 'Show in Data (Enemy Kinds)' });
        b.onclick = function () { dt.openData('kinds', id); };
        return b;
      }
      var a = h('a', { text: 'its row in the Enemy kinds table', href: KINDS_PAGE + '#' + tableState(id), title: 'opens the Enemy kinds table at this kind' });
      a.onclick = function (ev) { if (env.framed()) { ev.preventDefault(); env.post({ op: 'tab', tab: 'enemy-kinds', s: tableState(id) }); } };
      return a;
    }
    function kindLink(id) {
      if (!env.hasKind(id)) return h('span', { text: id });
      var a = h('span', { class: 'lnk', text: id }); a.onclick = function () { env.pickKind(id); }; return a;
    }

    // ---- the details card
    var bytesText = bytesStr;
    function badge(rec) { return badgeOf(rec, DATA.kinds); }
    function statusSpan(d) { return h('span', { class: 'dif ' + d, text: d }); }
    function kindCard(b) {
      var rec = C.rec, bd = badge(rec), mem2 = rec.members || [];
      b.appendChild(h('h3', {}, h('span', { class: 'badge ' + bd[0], text: bd[1] }), ' ' + (rec.title || '') + ' · ' + rec.kind));
      var f = h('div', { class: 'facts' });
      f.appendChild(row('kind row', kindsLink(rec.kind)));
      f.appendChild(row('in the goal', goalText(rec) || 'not recorded in kinds.json (the Enemy kinds table has it)'));
      if (!rec.in_build || !rec.pack) { f.appendChild(row('pack', 'none: ' + noPack(rec))); }
      else {
        f.appendChild(row('pack', packText(rec, modText())));
        var cnt = counts(rec), parts = [];
        TYPES.forEach(function (t) { if (cnt[t.key] && ['external', 'extfile'].indexOf(t.key) < 0) parts.push(cnt[t.key] + ' ' + t.label.toLowerCase()); });
        f.appendChild(row('files', mem2.length + ' (' + parts.join(', ') + '); ' + (rec.refs || []).length + ' names of other files, ' + (rec.external || []).length + ' outside the pack'));
      }
      if (rec.made_from) f.appendChild(row('made from', kindLink(rec.made_from)));
      if (rec.differs) {
        var c = rec.differs;
        f.appendChild(row('differs', h('span', {}, h('span', { class: 'dif changed', text: c.changed + ' changed' }), h('span', { class: 'dif added', text: c.added + ' added' }), h('span', { class: 'dif removed', text: c.removed + ' removed' }), c.same + ' same')));
        var l = h('div', { class: 'dlist' });
        mem2.forEach(function (m, i) {
          var d = differOf(m); if (!d) return;
          var a = h('div', { class: 'e dl' }, h('span', { class: 'dif ' + d, text: d[0], title: d }), h('span', { class: 'lnk', text: m.name.split('/').pop(), title: m.name + ' (' + d + ')' }));
          a.onclick = function () { showFile(i); }; l.appendChild(a);
        });
        f.appendChild(row('files that differ', l.childNodes.length ? l : 'none'));
      } else if (rec.custom) {
        f.appendChild(row('compared with the original', 'not compared: ' + (!rec.in_build ? 'this copy has no pack in the build' : !rec.made_from ? 'no original named' : rec.made_from + ' has no pack to compare with')));
      }
      f.appendChild(row('data', 'kinds.json, mod: ' + (modText() || 'none read') + ', served by ootrr-devtools'));
      b.appendChild(f);
      if (rec.in_build) {
        var ct = h('table'), cnt2 = counts(rec);
        TYPES.forEach(function (t) { if (cnt2[t.key]) ct.appendChild(kv(t.label, String(cnt2[t.key]))); });
        b.appendChild(sec('Files by type')); b.appendChild(ct);
      }
    }
    function listOf(b, title, wires, side) {
      b.appendChild(sec(title + ' (' + wires.length + ')'));
      wires.slice(0, 200).forEach(function (w) {
        var oid = w[side][0], o = C.built.meta[oid]; if (!o) return;
        var r = h('div', { class: 'e', text: o.label + '  —  ' + (o.path || o.what || '') }); r.onclick = function () { jumpTo(oid); }; b.appendChild(r);
      });
    }
    function originalOf(m) {
      var base = C.rec.made_from && DATA.kinds[C.rec.made_from]; if (!base) return null;
      var hit = (base.members || []).filter(function (x) { return x.name === m.path; })[0];
      return hit || null;
    }
    function boxCard(b, m) {
      var rec = C.rec;
      b.appendChild(h('h3', { text: m.label }));
      var t = h('table'), ty = m.role === 'group' || m.role === 'file' || m.role === 'ext' ? typeLabel(m.type) : typeLabel(m.role);
      [['type', ty], ['what', m.what], ['path', m.path], ['bytes', m.bytes == null ? '' : bytesText(m.bytes)], ['hash', m.hash], ['from the original', m.differ || (rec.differs && m.role === 'file' ? 'same' : '')]].forEach(function (p) { if (p[1]) t.appendChild(kv(p[0], String(p[1]))); });
      if (m.role === 'group') t.appendChild(kv('files shown', String(m.n)));
      b.appendChild(t);
      if (m.graph) { var ob = h('button', { text: 'open this AI graph’s nodes', title: 'the same as a double-click on the box' }); ob.onclick = function () { env.openGraph(m.graph); }; b.appendChild(h('div', { class: 'pad' }, ob)); }
      if (m.role === 'file' && m.differ) {
        b.appendChild(sec('What differs from ' + rec.made_from));
        var o = originalOf(m), line = h('div', { class: 'pad' }, statusSpan(m.differ), o ? ' original ' + bytesText(o.size) : '', m.differ !== 'removed' ? '  copy ' + bytesText(m.bytes) : '');
        b.appendChild(line);
        if (m.differ === 'changed' && o && o.size === m.bytes) b.appendChild(h('div', { class: 'pad', text: 'The size is the same: only values differ.' }));
        diffLists(m.diff).forEach(function (d) {
          b.appendChild(h('details', { open: 'open' }, h('summary', { text: d.title + ' (' + d.total + ')' }),
            h('pre', { class: d.cls, text: d.items.join('\n') + (d.more ? '\n... and ' + d.more + ' more' : '') })));
        });
        diffNotes(m.diff, m.differ).forEach(function (t) { b.appendChild(h('div', { class: 'pad', text: t })); });
        if (Array.isArray(m.field_diff) && m.field_diff.length) {
          b.appendChild(sec('Parameter diff' + (m.paired_with ? ' (vs ' + m.paired_with.split('/').pop() + ')' : '') + ' (' + m.field_diff.length + ')'));
          var dt = h('table');
          m.field_diff.forEach(function (fd) {
            var cell = h('span');
            if (fd.op === 'changed') { cell.appendChild(h('span', { class: 'diff-old', text: JSON.stringify(fd.old) })); cell.appendChild(h('span', { class: 'diff-new', text: '→ ' + JSON.stringify(fd.new) })); }
            else if (fd.op === 'added') cell.appendChild(h('span', { class: 'diff-new', text: '+ ' + JSON.stringify(fd.new) }));
            else cell.appendChild(h('span', { class: 'diff-old', text: '- ' + JSON.stringify(fd.old) }));
            dt.appendChild(kv(fd.key, cell));
          });
          b.appendChild(dt);
        }
        if (m.fields && Object.keys(m.fields).length) {
          var fk = Object.keys(m.fields), ft = h('table');
          fk.forEach(function (k) { ft.appendChild(kv(k, typeof m.fields[k] === 'string' ? m.fields[k] : JSON.stringify(m.fields[k]))); });
          b.appendChild(h('details', { class: 'gfold', open: m.differ === 'added' ? 'open' : null }, h('summary', { text: 'BGYML parameters (' + fk.length + ')' }), ft));
        }
        if (!m.diff && !(m.field_diff && m.field_diff.length) && !(m.fields && Object.keys(m.fields).length)) b.appendChild(h('div', { class: 'pad', text: 'The names that were added or removed inside the file are not in this data.' }));
      }
      var ins = C.built.wires.filter(function (w) { return w.to[0] === m.id && w.from[0] !== 'k'; }), outs = C.built.wires.filter(function (w) { return w.from[0] === m.id; });
      listOf(b, 'Held by / named by', ins, 'from'); listOf(b, 'Holds / names', outs, 'to');
    }
    function wireCard(b, w) {
      var A = C.built.meta[w.from[0]], B = C.built.meta[w.to[0]];
      if (!A || !B) { b.appendChild(h('div', { class: 'pad', text: 'That arrow is not in this view.' })); return; }
      b.appendChild(h('h3', { text: A.label + '  →  ' + B.label }));
      [['from', A], ['to', B]].forEach(function (p) { var r = h('div', { class: 'e', text: p[0] + ': ' + p[1].label + '  —  ' + (p[1].path || p[1].what || '') }); r.onclick = function () { jumpTo(p[1].id); }; b.appendChild(r); });
      b.appendChild(h('div', { class: 'pad', text: w.quiet ? 'A name stored inside the first file that is the second file’s name.' : (w.means === 'loads' ? 'The game loads this pack for the kind.' : 'The pack holds these files, gathered by type.') }));
    }
    function card(b) {   // the body of the details card for the current selection
      if (!C.rec || !DATA) { b.appendChild(h('div', { class: 'pad', text: 'connecting...' })); return; }
      var m = C.sel && C.built ? C.built.meta[C.sel] : null, wi = C.wire && C.built ? C.built.wires.filter(function (w) { return w.from[0] === C.wire.from[0] && w.to[0] === C.wire.to[0]; })[0] : null;
      if (wi) wireCard(b, wi);
      else if (m && m.role !== 'kind') boxCard(b, m);
      else kindCard(b);
    }
    $('svg').addEventListener('dblclick', function (ev) {
      if (!active() || !C.built) return;
      var g = ev.target && ev.target.closest ? ev.target.closest('g.ng-node') : null, m = g ? C.built.meta[g.getAttribute('data-id')] : null;
      if (m && m.graph) env.openGraph(m.graph);
    });
    watch();
    return {
      isKey: isKey, kindOf: kindOf, active: active, open: open, leave: leave, sync: sync, recall: recall, select: select, card: card,
      state: function () { return { kind: C.kind, shown: C.built ? C.built.shown : 0, drawn: C.built ? C.built.drawn : 0, total: C.rec ? (C.rec.members || []).length : 0 }; }
    };
  }

  var API = { TYPES: TYPES, build: build, attach: attach, fileLabel: fileLabel, parseHidden: parseHidden, serHidden: serHidden, counts: counts, modName: modName, packText: packText, goalText: goalText, badgeOf: badgeOf, diffLists: diffLists, diffNotes: diffNotes };
  if (typeof module !== 'undefined' && module.exports) module.exports = API;
  return API;
})();
