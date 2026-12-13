var NodeGraph = (function () {
  'use strict';
  var NS = "http://www.w3.org/2000/svg";
  var ROW = 18, PAD = 8, TITLE_H = 22, SMALL_H = 15, BIG_H = 30, COL_GAP = 90, ROW_GAP = 28, MAXV = 60;
  var ROUTE_BOX_CLEARANCE = 12;
  var TOP_LEVEL_KEY = '';
  var BEND_LEFT = -1, BEND_RIGHT = 1, BEND_SAME_COLUMN = 2;

  function el(parent, name, attrs, text) {
    var e = document.createElementNS(NS, name);
    if (attrs) for (var k in attrs) e.setAttribute(k, attrs[k]);
    if (text !== undefined) e.textContent = text;
    if (parent) parent.appendChild(e);
    return e;
  }

  var CONTROL_CLS = {
    S32Selector: 1, F32Selector: 1, StringSelector: 1, RandomSelector: 1, BoolSelector: 1,
    Sequential: 1, Simultaneous: 1, Fork: 1, Join: 1, Alert: 1, Expression: 1, SplitTiming: 1,
    ModuleIF_Child: 1, StateEnd: 1
  };

  function family(cls) {
    cls = cls || '';
    if (cls.indexOf('ActorLogic') === 0) return 'actor';
    if (cls.indexOf('HoldGameData') === 0 || cls.indexOf('TriggerGameData') === 0) return 'gamedata';
    if (cls.indexOf('Operate') === 0) return 'operate';
    if (cls.indexOf('Hold') === 0 || cls.indexOf('Trigger') === 0) return 'holdtrig';
    if (CONTROL_CLS[cls] || cls.indexOf('ModuleIF_') === 0 || cls.indexOf('Selector') >= 0) return 'control';
    return 'neutral';
  }

  function isOurs(node) { return !!node && node.cls === 'EventFlow'; }
  function isOurPin(name) { return name === 'Links'; }
  function isExecPin(name) { return name === 'Exec' || name === 'Enter' || name === 'Update' || name === 'Leave' || /^Child \d+$/.test(name || ''); }
  function pinLabel(name) { return isOurPin(name) ? name + ' (ours)' : name; }

  function valueText(v) {
    var s = (typeof v === 'string') ? v : JSON.stringify(v);
    return s.length > MAXV ? s.slice(0, MAXV - 1) + '…' : s;
  }

  function levelKey(id) { return (id === null || id === undefined) ? TOP_LEVEL_KEY : String(id); }

  function create(svg) {
    var vp, frameLayer, gdLayer, wireLayer, nodeLayer, measureText;
    var record = null, boxes = {}, nodeById = {}, frames = {}, wires = [], selectFn = null, foldFn = null, viewFn = null, selected = null;
    var folded = {}, gdOn = true, nb = null, nbSet = null, hl = null;
    var childNodes = {}, childFrames = {}, levelWires = {}, levelItems = {}, drawnNodes = [], drawnFrames = [];
    var view = { x: 0, y: 0, k: 1 };

    svg.classList.add('ng-svg');
    while (svg.firstChild) svg.removeChild(svg.firstChild);
    vp = el(svg, 'g', { 'class': 'ng-viewport' });
    frameLayer = el(vp, 'g', { 'class': 'ng-frames' });
    gdLayer = el(vp, 'g', { 'class': 'ng-gamedata' });
    wireLayer = el(vp, 'g', { 'class': 'ng-wires' });
    nodeLayer = el(vp, 'g', { 'class': 'ng-nodes' });
    measureText = el(svg, 'text', { 'class': 'ng-field', x: -9999, y: -9999, visibility: 'hidden' }, '');

    function textW(s, cls) {
      measureText.setAttribute('class', cls);
      measureText.textContent = s;
      var w = 0;
      try { w = measureText.getComputedTextLength(); } catch (e) { w = 0; }
      return w || s.length * 7;
    }

    function applyView() {
      vp.setAttribute('transform', 'translate(' + view.x + ',' + view.y + ') scale(' + view.k + ')');
      if (viewFn) viewFn();
    }

    function svgPoint(ev) {
      var r = svg.getBoundingClientRect();
      return { x: ev.clientX - r.left, y: ev.clientY - r.top };
    }

    function measureNode(n, wired) {
      var logic = !!n.short, b = { n: n, logic: logic, fam: family(n.cls) };
      var paramNames = Object.keys(n.params || {});
      function wanted(pin, side) {
        return wired[n.id + '\u0000' + side + '\u0000' + pin.name] || (side === 'in' && paramNames.indexOf(pin.name) >= 0);
      }
      b.ins = (n.ins || []).filter(function (p) { return wanted(p, 'in'); });
      b.outs = (n.outs || []).filter(function (p) { return wanted(p, 'out'); });
      b.fields = [];
      if (!logic) {
        b.fields.push({ text: isOurs(n) ? n.cls + ' (ours)' : 'Node: ' + n.cls, cls: 'ng-head' });
        if (n.actor && n.actor.gyaml) b.fields.push({ text: 'Actor: ' + n.actor.gyaml, cls: 'ng-field' });
      }
      paramNames.forEach(function (k) { b.fields.push({ text: k + ': ' + valueText(n.params[k]), cls: 'ng-field', full: k + ': ' + JSON.stringify(n.params[k]) }); });
      var dyn = n.actor && n.actor.dynamic;
      if (dyn) Object.keys(dyn).forEach(function (k) { b.fields.push({ text: k + ': ' + valueText(dyn[k]), cls: 'ng-field', full: k + ': ' + JSON.stringify(dyn[k]) }); });
      if (logic && n.actor && n.actor.gyaml) b.fields.unshift({ text: 'Actor: ' + n.actor.gyaml, cls: 'ng-field' });
      b.titleH = logic ? BIG_H + SMALL_H : 0;
      var pinRows = Math.max(b.ins.length, b.outs.length);
      b.pinTop = logic ? b.titleH + 4 : 0;
      b.pinRows = pinRows;
      if (!logic) {
        var nHead = n.actor && n.actor.gyaml ? 2 : 1;
        b.nHead = nHead;
        b.pinTop = PAD / 2 + nHead * ROW + 2;
        b.paramTop = b.pinTop + pinRows * ROW + 4;
        b.h = b.paramTop + (b.fields.length - nHead) * ROW + PAD / 2;
      } else {
        b.nHead = 0;
        b.paramTop = b.pinTop + pinRows * ROW + 4;
        b.h = b.paramTop + b.fields.length * ROW + PAD / 2;
      }
      var w = logic ? Math.max(textW(n.short, 'ng-big') + 2 * PAD, textW(n.cls, 'ng-small') + 2 * PAD) : 90;
      b.fields.forEach(function (f) { w = Math.max(w, textW(f.text, f.cls) + 2 * PAD); });
      var pw = 0;
      for (var i = 0; i < pinRows; i++) {
        var a = b.ins[i] ? textW(pinLabel(b.ins[i].name), 'ng-pin') + 16 : 0;
        var o = b.outs[i] ? textW(pinLabel(b.outs[i].name), 'ng-pin') + 16 : 0;
        pw = Math.max(pw, a + o + 14);
      }
      b.w = Math.ceil(Math.max(w, pw, 80));
      return b;
    }

    function measureFrame(F) {
      F.insL = F.f.ins || [];
      F.outsL = F.f.outs || [];
      F.pinRows = Math.max(F.insL.length, F.outsL.length);
      F.titleW = textW('▾ ' + F.f.file, 'ng-ftitle') + 2 * PAD;
      var inW = 0, outW = 0, rowW = 0, i;
      for (i = 0; i < F.pinRows; i++) {
        var a = F.insL[i] ? textW(F.insL[i].name, 'ng-pin') + 16 : 0;
        var o = F.outsL[i] ? textW(F.outsL[i].name, 'ng-pin') + 16 : 0;
        inW = Math.max(inW, a);
        outW = Math.max(outW, o);
        rowW = Math.max(rowW, a + o + 14);
      }
      F.cl = (inW ? inW : 0) + 18;
      F.cr = (outW ? outW : 0) + 18;
      F.ct = TITLE_H + 10;
      F.cb = 12;
      F.pinsH = TITLE_H + 6 + F.pinRows * ROW + 8;
      F.foldW = Math.ceil(Math.max(F.titleW, rowW, 90));
      F.foldH = F.pinsH;
    }

    function pinY(b, side, name) {
      var list = side === 'in' ? b.ins : b.outs;
      for (var i = 0; i < list.length; i++) if (list[i].name === name) return b.y + b.pinTop + i * ROW + ROW / 2;
      return b.y + b.h / 2;
    }

    function wireEndpointPoint(e) {
      if (e.type === 'n') {
        var b = boxes[e.id];
        if (!b.drawn) {
          var ch = ancestorFrameChain(nodeById[e.id].module), i2;
          for (i2 = 0; i2 < ch.length; i2++) {
            if (frames[ch[i2]].isFolded && frames[ch[i2]].drawn) {
              var FF = frames[ch[i2]];
              return { x: e.side === 'out' ? FF.x + FF.w : FF.x, y: FF.y + FF.h / 2, l: FF.x, r: FF.x + FF.w };
            }
          }
        }
        return { x: e.side === 'out' ? b.x + b.w : b.x, y: pinY(b, e.side, e.pin), l: b.x, r: b.x + b.w };
      }
      var F = frames[e.id], list = e.side === 'in' ? F.insL : F.outsL, y = F.y + TITLE_H + 6 + ROW / 2;
      for (var i = 0; i < list.length; i++) if (list[i].name === e.pin) { y = F.y + TITLE_H + 6 + i * ROW + ROW / 2; break; }
      return { x: e.side === 'in' ? F.x : F.x + F.w, y: y, l: F.x, r: F.x + F.w };
    }

    var chainMemo = {};
    function ancestorFrameChain(c) {
      if (c === null || c === undefined || !frames[c]) return [];
      if (!chainMemo[c]) chainMemo[c] = ancestorFrameChain(frames[c].parent).concat([c]);
      return chainMemo[c];
    }

    function isDescendantOfFrame(o, F) {
      if (o.type === 'n') return ancestorFrameChain(nodeById[o.id].module).indexOf(F) >= 0;
      return o.id !== F && ancestorFrameChain(o.id).indexOf(F) >= 0;
    }

    function climbFrameToLevelChild(g, L) {
      var n = 0;
      while (g !== null && g !== undefined && frames[g] && levelKey(frames[g].parent) !== levelKey(L) && n++ < 1000) g = frames[g].parent;
      return 'f:' + g;
    }

    function itemKeyAtLevel(e, L) {
      if (e.type === 'n') {
        var m = nodeById[e.id].module;
        if (levelKey(m) === levelKey(L)) return 'n:' + e.id;
        return climbFrameToLevelChild(m, L);
      }
      if (e.inside && levelKey(e.id) === levelKey(L)) return null;
      return climbFrameToLevelChild(e.id, L);
    }

    function vertexKey(e) { return e.type === 'n' ? 'n' + e.id : 'f' + e.id + '\u0000' + e.side + '\u0000' + e.pin; }

    function resolveWires(rec) {
      var out = [];
      (rec.wires || []).forEach(function (w) {
        var a = { id: w.from[0], pin: w.from[1] }, b = { id: w.to[0], pin: w.to[1] };
        [a, b].forEach(function (e) { e.type = nodeById[e.id] ? 'n' : (frames[e.id] ? 'f' : null); });
        if (!a.type || !b.type) return;
        [[a, b, 'from'], [b, a, 'to']].forEach(function (p) {
          var e = p[0], o = p[1];
          if (e.type === 'n') { e.side = p[2] === 'from' ? 'out' : 'in'; return; }
          e.inside = (o.type === 'f' && o.id === e.id) || isDescendantOfFrame(o, e.id);
          e.side = p[2] === 'from' ? (e.inside ? 'in' : 'out') : (e.inside ? 'out' : 'in');
        });
        function containerFrame(e) { return e.type === 'n' ? nodeById[e.id].module : (e.inside ? e.id : frames[e.id].parent); }
        var ca = ancestorFrameChain(containerFrame(a)), cb = ancestorFrameChain(containerFrame(b)), i = 0;
        while (i < ca.length && i < cb.length && ca[i] === cb[i]) i++;
        var L = i ? ca[i - 1] : null;
        out.push({ a: a, b: b, kind: w.kind, name: w.name, src: w, level: L, ka: itemKeyAtLevel(a, L), kb: itemKeyAtLevel(b, L), va: vertexKey(a), vb: vertexKey(b), draw: false });
      });
      return out;
    }

    function computeNeighbourhood() {
      nbSet = null;
      if (!nb || !nodeById[nb.id]) return;
      var adj = {};
      wires.forEach(function (w) {
        (adj[w.va] = adj[w.va] || []).push(w.vb);
        (adj[w.vb] = adj[w.vb] || []).push(w.va);
      });
      var start = 'n' + nb.id, dist = {}, q = [start], qi = 0;
      dist[start] = 0;
      while (qi < q.length) {
        var v = q[qi++];
        if (dist[v] >= nb.n) continue;
        (adj[v] || []).forEach(function (u) { if (dist[u] === undefined) { dist[u] = dist[v] + 1; q.push(u); } });
      }
      nbSet = dist;
    }

    function nodeVisible(id) { return !nbSet || nbSet['n' + id] !== undefined; }
    var frameVisMemo = null;
    function frameVisible(id) {
      if (!nbSet) return true;
      if (frameVisMemo[id] !== undefined) return frameVisMemo[id];
      var vis = false, k;
      for (k in nbSet) if (k.charAt(0) === 'f' && k.slice(1, k.indexOf('\u0000')) === id) { vis = true; break; }
      if (!vis) (childNodes[levelKey(id)] || []).forEach(function (nid) { if (nodeVisible(nid)) vis = true; });
      if (!vis) (childFrames[levelKey(id)] || []).forEach(function (fid) { if (frameVisible(fid)) vis = true; });
      frameVisMemo[id] = vis;
      return vis;
    }

    function assignFlowLayers(flowEdges, maxLayer, layer) {
      for (var pass = 0; pass < maxLayer + 1; pass++) {
        var changed = false;
        flowEdges.forEach(function (w) {
          var l = layer[w.f] + 1;
          if (l > layer[w.t] && l <= maxLayer) { layer[w.t] = l; changed = true; }
        });
        if (!changed) break;
      }
    }

    function assignLinkFallbackLayers(edges, hasFlow, maxLayer, layer) {
      for (var pass = 0; pass < maxLayer + 1; pass++) {
        var changed = false;
        edges.forEach(function (w) {
          if (w.kind !== 'link' || hasFlow[w.t]) return;
          var l = layer[w.f] + 1;
          if (l > layer[w.t] && l <= maxLayer) { layer[w.t] = l; changed = true; }
        });
        if (!changed) break;
      }
    }

    function sweepColumnOrdering(cols, edges, order) {
      function barycentre(id, dir) {
        var sum = 0, count = 0;
        edges.forEach(function (w) {
          var other = dir === 'pred' ? (w.t === id ? w.f : null) : (w.f === id ? w.t : null);
          if (other !== null && order[other] !== undefined) { sum += order[other]; count++; }
        });
        return count ? sum / count : order[id];
      }
      for (var pass = 0; pass < 4; pass++) {
        var fwd = pass % 2 === 0;
        var seq = fwd ? cols.slice() : cols.slice().reverse();
        seq.forEach(function (c) {
          var keys = {};
          c.forEach(function (id) { keys[id] = barycentre(id, fwd ? 'pred' : 'succ'); });
          c.sort(function (a, b) { return keys[a] - keys[b] || (a < b ? -1 : 1); });
          c.forEach(function (id, k) { order[id] = k; });
        });
      }
    }

    function layoutLevel(L) {
      var key = levelKey(L), items = [], byKey = {};
      (childNodes[key] || []).forEach(function (id) {
        if (!nodeVisible(id)) return;
        var b = boxes[id], it = { key: 'n:' + id, obj: b, w: b.w, h: b.h, rx: 0, ry: 0, isFrame: false };
        items.push(it);
        byKey[it.key] = it;
        drawnNodes.push(b);
        b.drawn = true;
      });
      (childFrames[key] || []).forEach(function (id) {
        if (!frameVisible(id)) return;
        var F = frames[id], it = { key: 'f:' + id, obj: F, rx: 0, ry: 0, isFrame: true };
        F.isFolded = !!folded[id];
        if (F.isFolded) {
          F.w = F.foldW;
          F.h = F.foldH;
        } else {
          var sz = layoutLevel(id);
          F.w = Math.ceil(Math.max(F.cl + sz.w + F.cr, F.titleW + 20));
          F.h = Math.ceil(Math.max(F.ct + sz.h + F.cb, F.pinsH));
        }
        it.w = F.w;
        it.h = F.h;
        items.push(it);
        byKey[it.key] = it;
        drawnFrames.push(F);
        F.drawn = true;
      });
      levelItems[key] = items;
      var ids = items.map(function (it) { return it.key; }), layer = {};
      ids.forEach(function (id) { layer[id] = 0; });
      var edges = [];
      (levelWires[key] || []).forEach(function (w) {
        if (w.ka && w.kb && w.ka !== w.kb && byKey[w.ka] && byKey[w.kb]) edges.push({ f: w.ka, t: w.kb, kind: w.kind });
        if ((w.ka === null || byKey[w.ka]) && (w.kb === null || byKey[w.kb]) && (w.ka !== null || L !== null) && (w.kb !== null || L !== null)) w.draw = true;
      });
      var flow = edges.filter(function (w) { return w.kind !== 'link'; }), hasFlow = {};
      flow.forEach(function (w) { hasFlow[w.f] = hasFlow[w.t] = true; });
      assignFlowLayers(flow, ids.length, layer);
      assignLinkFallbackLayers(edges, hasFlow, ids.length, layer);
      var cols = [];
      ids.forEach(function (id) { (cols[layer[id]] = cols[layer[id]] || []).push(id); });
      cols = cols.filter(function (c) { return c; });
      var colOf = {};
      cols.forEach(function (c, ci) { c.forEach(function (id) { colOf[id] = ci; }); });
      (levelWires[key] || []).forEach(function (w) {
        w.route = null;
        if (!w.draw || w.kind === 'link' || !w.ka || !w.kb || colOf[w.ka] === undefined || colOf[w.kb] === undefined) return;
        if (colOf[w.kb] - colOf[w.ka] < 2) return;
        w.route = cols.slice(colOf[w.ka] + 1, colOf[w.kb]).map(function (c) { return c.map(function (id) { return byKey[id].obj; }); });
      });
      var order = {};
      cols.forEach(function (c) { c.forEach(function (id, k) { order[id] = k; }); });
      sweepColumnOrdering(cols, edges, order);
      var x = 0;
      cols.forEach(function (c) {
        var w = 0, y = 0;
        c.forEach(function (id) { w = Math.max(w, byKey[id].w); });
        c.forEach(function (id) { var it = byKey[id]; it.rx = x; it.ry = y; y += it.h + ROW_GAP; });
        x += w + COL_GAP;
      });
      var heights = cols.map(function (c) { var t = 0; c.forEach(function (id) { t += byKey[id].h + ROW_GAP; }); return t - ROW_GAP; });
      var maxH = Math.max.apply(null, heights.concat([0]));
      cols.forEach(function (c, k) { var off = (maxH - heights[k]) / 2; c.forEach(function (id) { byKey[id].ry += off; }); });
      return { w: cols.length ? x - COL_GAP : 0, h: maxH };
    }

    function placeLevelItems(L, ox, oy) {
      (levelItems[levelKey(L)] || []).forEach(function (it) {
        var o = it.obj;
        o.x = ox + it.rx;
        o.y = oy + it.ry;
        if (it.isFrame && !o.isFolded) placeLevelItems(o.id, o.x + o.cl, o.y + o.ct);
      });
    }

    function doLayout() {
      levelItems = {};
      drawnNodes = [];
      drawnFrames = [];
      frameVisMemo = {};
      computeNeighbourhood();
      wires.forEach(function (w) { w.draw = false; w.route = null; });
      Object.keys(boxes).forEach(function (id) { boxes[id].drawn = false; });
      Object.keys(frames).forEach(function (id) { frames[id].drawn = false; });
      layoutLevel(null);
      placeLevelItems(null, 0, 0);
    }

    function routeWaypoints(w, a, b) {
      var pts = [a], span = b.x - a.x;
      (w.route || []).forEach(function (col) {
        var objs = col.filter(function (o) { return o.drawn; });
        if (!objs.length || span <= 0) return;
        var x0 = 1e9, x1 = -1e9, ranges = [];
        objs.forEach(function (o) {
          x0 = Math.min(x0, o.x);
          x1 = Math.max(x1, o.x + o.w);
          ranges.push([o.y - ROUTE_BOX_CLEARANCE, o.y + o.h + ROUTE_BOX_CLEARANCE]);
        });
        var yl = a.y + (b.y - a.y) * (x0 - a.x) / span, yr = a.y + (b.y - a.y) * (x1 - a.x) / span;
        var lo = Math.min(yl, yr), hi = Math.max(yl, yr);
        if (!ranges.some(function (r) { return r[1] >= lo && r[0] <= hi; })) return;
        ranges.sort(function (p, q) { return p[0] - q[0]; });
        var merged = [];
        ranges.forEach(function (r) {
          if (merged.length && r[0] <= merged[merged.length - 1][1]) merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], r[1]);
          else merged.push([r[0], r[1]]);
        });
        var candidates = [merged[0][0] - ROUTE_BOX_CLEARANCE / 2, merged[merged.length - 1][1] + ROUTE_BOX_CLEARANCE / 2];
        for (var i = 0; i + 1 < merged.length; i++) candidates.push((merged[i][1] + merged[i + 1][0]) / 2);
        var want = (yl + yr) / 2, y = candidates[0];
        candidates.forEach(function (c) { if (Math.abs(c - want) < Math.abs(y - want)) y = c; });
        pts.push({ x: Math.max(pts[pts.length - 1].x + 10, x0 - 16), y: y }, { x: x1 + 16, y: y });
      });
      pts.push(b);
      return pts;
    }

    function wirePath(w) {
      var a = wireEndpointPoint(w.a), b = wireEndpointPoint(w.b), d;
      if (w.kind === 'link' && w.a.type === 'n' && w.b.type === 'n') {
        var ax, bx, bend;
        if (b.l >= a.r) { ax = a.r; bx = b.l; bend = BEND_RIGHT; }
        else if (b.r <= a.l) { ax = a.l; bx = b.r; bend = BEND_LEFT; }
        else { ax = a.r; bx = b.r; bend = BEND_SAME_COLUMN; }
        if (bend === BEND_SAME_COLUMN) {
          d = Math.max(a.r, b.r) + 50 - ax;
          return 'M' + ax + ',' + a.y + ' C' + (ax + d) + ',' + a.y + ' ' + (bx + (Math.max(a.r, b.r) + 50 - bx)) + ',' + b.y + ' ' + bx + ',' + b.y;
        }
        d = Math.max(40, Math.abs(bx - ax) / 2) * bend;
        return 'M' + ax + ',' + a.y + ' C' + (ax + d) + ',' + a.y + ' ' + (bx - d) + ',' + b.y + ' ' + bx + ',' + b.y;
      }
      if (w.route && w.route.length) {
        var pts = routeWaypoints(w, a, b);
        if (pts.length > 2) {
          var s = 'M' + pts[0].x + ',' + pts[0].y;
          for (var i = 1; i < pts.length; i++) {
            var p = pts[i - 1], q = pts[i], h = Math.abs(q.x - p.x) / 2;
            s += ' C' + (p.x + h) + ',' + p.y + ' ' + (q.x - h) + ',' + q.y + ' ' + q.x + ',' + q.y;
          }
          return s;
        }
      }
      d = Math.max(40, Math.abs(b.x - a.x) / 2);
      return 'M' + a.x + ',' + a.y + ' C' + (a.x + d) + ',' + a.y + ' ' + (b.x - d) + ',' + b.y + ' ' + b.x + ',' + b.y;
    }

    function toggleFold(id) {
      if (folded[id]) delete folded[id]; else folded[id] = true;
      redrawPreservingView();
      if (foldFn) foldFn(getFolded());
    }
    function getFolded() { return Object.keys(folded).filter(function (k) { return folded[k]; }); }

    function bindFrameTitleHandlers(g, id) {
      g.addEventListener('pointerdown', function (ev) { ev.stopPropagation(); });
      g.addEventListener('click', function (ev) { ev.stopPropagation(); toggleFold(id); });
    }

    function drawFrame(F) {
      var f = F.f;
      if (F.isFolded) {
        var g = el(nodeLayer, 'g', { 'class': 'ng-node ng-frame-folded', 'data-frame': F.id });
        F.g = g;
        el(g, 'rect', { 'class': 'ng-body', x: 0, y: 0, width: F.w, height: F.h, rx: 5 });
        el(g, 'title', null, f.file + ' (module call ' + F.id + ', folded; click to unfold)');
        el(g, 'text', { 'class': 'ng-ftitle', x: PAD, y: 15 }, '▸ ' + f.file);
        el(g, 'line', { 'class': 'ng-sep', x1: 0, x2: F.w, y1: TITLE_H, y2: TITLE_H });
        F.insL.forEach(function (p, i) {
          var y = TITLE_H + 6 + i * ROW + ROW / 2;
          el(g, 'circle', { 'class': 'ng-pindot', cx: 0, cy: y, r: 4 });
          el(g, 'text', { 'class': 'ng-pin', x: 9, y: y + 4 }, p.name);
        });
        F.outsL.forEach(function (p, i) {
          var y = TITLE_H + 6 + i * ROW + ROW / 2;
          el(g, 'circle', { 'class': 'ng-pindot', cx: F.w, cy: y, r: 4 });
          el(g, 'text', { 'class': 'ng-pin', x: F.w - 9, y: y + 4, 'text-anchor': 'end' }, p.name);
        });
        g.setAttribute('transform', 'translate(' + F.x + ',' + F.y + ')');
        bindFrameTitleHandlers(g, F.id);
        return;
      }
      var fg = el(frameLayer, 'g', { 'class': 'ng-frame', 'data-frame': F.id });
      F.g = fg;
      el(fg, 'rect', { 'class': 'ng-fbox', x: F.x, y: F.y, width: F.w, height: F.h, rx: 8 });
      var tg = el(fg, 'g', { 'class': 'ng-ftitleg' });
      el(tg, 'rect', { 'class': 'ng-ftbar', x: F.x, y: F.y, width: F.w, height: TITLE_H, rx: 8 });
      el(tg, 'text', { 'class': 'ng-ftitle', x: F.x + PAD, y: F.y + 15 }, '▾ ' + f.file);
      el(tg, 'title', null, f.file + ' (module call ' + F.id + '; click to fold)');
      bindFrameTitleHandlers(tg, F.id);
      F.insL.forEach(function (p, i) {
        var y = F.y + TITLE_H + 6 + i * ROW + ROW / 2;
        el(fg, 'circle', { 'class': 'ng-pindot', cx: F.x, cy: y, r: 4 });
        el(fg, 'text', { 'class': 'ng-pin', x: F.x + 9, y: y + 4 }, p.name);
      });
      F.outsL.forEach(function (p, i) {
        var y = F.y + TITLE_H + 6 + i * ROW + ROW / 2;
        el(fg, 'circle', { 'class': 'ng-pindot', cx: F.x + F.w, cy: y, r: 4 });
        el(fg, 'text', { 'class': 'ng-pin', x: F.x + F.w - 9, y: y + 4, 'text-anchor': 'end' }, p.name);
      });
    }

    function drawNode(b) {
      var n = b.n, g = el(nodeLayer, 'g', { 'class': 'ng-node ng-fam-' + b.fam + (b.logic ? ' ng-logic' : '') + (isOurs(n) ? ' ng-ours' : ''), 'data-id': n.id });
      b.g = g;
      el(g, 'rect', { 'class': 'ng-body', x: 0, y: 0, width: b.w, height: b.h, rx: 5 });
      el(g, 'title', null, n.cls + (n.actor ? ' / ' + n.actor.instance : '') + ' (id ' + n.id + ')');
      if (b.logic) {
        el(g, 'text', { 'class': 'ng-big', x: b.w / 2, y: BIG_H - 6, 'text-anchor': 'middle' }, n.short);
        el(g, 'text', { 'class': 'ng-small', x: b.w / 2, y: BIG_H + SMALL_H - 4, 'text-anchor': 'middle' }, n.cls);
      }
      b.fields.forEach(function (f, k) {
        var isHead = !b.logic && k < b.nHead;
        var y = isHead ? PAD / 2 + k * ROW + 13 : b.paramTop + (k - b.nHead) * ROW + 13;
        var t = el(g, 'text', { 'class': f.cls, x: PAD, y: y }, f.text);
        if (f.full) el(t, 'title', null, f.full);
      });
      if (!b.logic) el(g, 'line', { 'class': 'ng-sep', x1: 0, x2: b.w, y1: b.pinTop - 2, y2: b.pinTop - 2 });
      b.ins.forEach(function (p, i) {
        var y = b.pinTop + i * ROW + ROW / 2, ex = isExecPin(p.name);
        el(g, 'circle', { 'class': 'ng-pindot' + (isOurPin(p.name) ? ' ng-ourpin' : ex ? ' ng-execpin' : ''), cx: 0, cy: y, r: ex ? 4.5 : 4 });
        el(g, 'text', { 'class': 'ng-pin' + (isOurPin(p.name) ? ' ng-ourpinlabel' : ex ? ' ng-execpinlabel' : ''), x: 9, y: y + 4 }, pinLabel(p.name));
      });
      b.outs.forEach(function (p, i) {
        var y = b.pinTop + i * ROW + ROW / 2, ex = isExecPin(p.name);
        el(g, 'circle', { 'class': 'ng-pindot' + (isOurPin(p.name) ? ' ng-ourpin' : ex ? ' ng-execpin' : ''), cx: b.w, cy: y, r: ex ? 4.5 : 4 });
        el(g, 'text', { 'class': 'ng-pin' + (isOurPin(p.name) ? ' ng-ourpinlabel' : ex ? ' ng-execpinlabel' : ''), x: b.w - 9, y: y + 4, 'text-anchor': 'end' }, pinLabel(p.name));
      });
      g.setAttribute('transform', 'translate(' + b.x + ',' + b.y + ')');
      bindNodeDrag(b);
    }

    function drawWire(w) {
      var g = el(wireLayer, 'g', { 'class': 'ng-wire ng-kind-' + w.kind });
      w.g = g;
      w.hit = el(g, 'path', { 'class': 'ng-hit', d: 'M0,0' });
      w.path = el(g, 'path', { 'class': 'ng-line', d: 'M0,0' });
      el(w.hit, 'title', null, w.a.pin + (w.name ? ' (' + w.name + ')' : '') + '  [' + w.kind + ']  → ' + w.b.pin);
      g.addEventListener('click', function (ev) { if (!moved) select({ type: 'wire', item: w.src }, g); ev.stopPropagation(); });
    }

    function updateWires(id) {
      wires.forEach(function (w) {
        if (!w.draw || !w.hit) return;
        if (id && !w.route && !((w.a.type === 'n' && w.a.id === id) || (w.b.type === 'n' && w.b.id === id))) return;
        var d = wirePath(w);
        w.hit.setAttribute('d', d);
        w.path.setAttribute('d', d);
      });
    }

    var gdItems = [];
    function visualRepresentative(id) {
      var b = boxes[id];
      if (b && drawnNodes.indexOf(b) >= 0) return b;
      var ch = ancestorFrameChain(nodeById[id] && nodeById[id].module);
      for (var i = 0; i < ch.length; i++) if (folded[ch[i]]) return drawnFrames.indexOf(frames[ch[i]]) >= 0 ? frames[ch[i]] : null;
      return null;
    }

    function drawGameData() {
      gdItems = [];
      if (!gdOn || !record || !record.gamedata) return;
      Object.keys(record.gamedata).forEach(function (flag) {
        var d = record.gamedata[flag], ids = (d.reads || []).concat(d.writes || []), reps = [];
        ids.forEach(function (id) { var r = visualRepresentative(id); if (r && reps.indexOf(r) < 0) reps.push(r); });
        if (reps.length < 2) return;
        var g = el(gdLayer, 'g', { 'class': 'ng-gd' });
        var lines = reps.map(function () { return el(g, 'line', { 'class': 'ng-gdline' }); });
        var label = el(g, 'text', { 'class': 'ng-gdlabel', 'text-anchor': 'middle' }, flag);
        el(label, 'title', null, 'GameData flag ' + flag + ' (our link, not a game wire). Reads: ' + (d.reads || []).join(', ') + '. Writes: ' + (d.writes || []).join(', ') + '.');
        gdItems.push({ g: g, reps: reps, lines: lines, label: label, ids: ids });
      });
      updateGameDataHubs();
    }

    function updateGameDataHubs() {
      gdItems.forEach(function (it) {
        var cx = 0, cy = 1e9, pts = it.reps.map(function (r) { return { x: r.x + r.w / 2, y: r.y + r.h / 2 }; });
        pts.forEach(function (p, i) { cx += p.x; cy = Math.min(cy, it.reps[i].y); });
        cx /= pts.length;
        cy -= 40;
        pts.forEach(function (p, i) {
          it.lines[i].setAttribute('x1', p.x);
          it.lines[i].setAttribute('y1', p.y);
          it.lines[i].setAttribute('x2', cx);
          it.lines[i].setAttribute('y2', cy);
        });
        it.label.setAttribute('x', cx);
        it.label.setAttribute('y', cy - 4);
      });
    }

    var hlDir = 'both';
    function computeTrace(id, dir) {
      var out = {}, inn = {}, V = {}, W = {};
      if (id === null || id === undefined || !nodeById[id]) return null;
      V['n' + id] = true;
      wires.forEach(function (w, i) { (out[w.va] = out[w.va] || []).push(i); (inn[w.vb] = inn[w.vb] || []).push(i); });
      var seen = {};
      if (dir !== 'back') {
        var q = ['n' + id], qi = 0;
        seen['d' + q[0]] = true;
        while (qi < q.length) {
          (out[q[qi++]] || []).forEach(function (i) {
            W[i] = true;
            var v = wires[i].vb;
            V[v] = true;
            if (!seen['d' + v]) { seen['d' + v] = true; q.push(v); }
          });
        }
      }
      if (dir !== 'fwd') {
        var q2 = ['n' + id], qi2 = 0;
        seen['u' + q2[0]] = true;
        while (qi2 < q2.length) {
          (inn[q2[qi2++]] || []).forEach(function (i) {
            W[i] = true;
            var v = wires[i].va;
            V[v] = true;
            if (!seen['u' + v]) { seen['u' + v] = true; q2.push(v); }
          });
        }
      }
      var litF = {};
      function markAncestorFrames(c) { while (c !== null && c !== undefined && frames[c]) { litF[c] = true; c = frames[c].parent; } }
      Object.keys(V).forEach(function (v) {
        if (v.charAt(0) === 'n') markAncestorFrames(nodeById[v.slice(1)].module);
        else markAncestorFrames(v.slice(1, v.indexOf('\u0000')));
      });
      return { V: V, W: W, F: litF };
    }

    function applyHighlight() {
      var lit = (hl !== null && nodeById[hl]) ? computeTrace(hl, hlDir) : null;
      drawnNodes.forEach(function (b) { b.g.classList.toggle('ng-dim', !!lit && !lit.V['n' + b.n.id]); });
      drawnFrames.forEach(function (F) { if (F.g) F.g.classList.toggle('ng-dim', !!lit && !lit.F[F.id]); });
      wires.forEach(function (w, i) { if (w.g) w.g.classList.toggle('ng-dim', !!lit && !lit.W[i]); });
      gdItems.forEach(function (it) {
        var any = false;
        it.reps.forEach(function (r, k) {
          var on = !lit || (r.n ? !!lit.V['n' + r.n.id] : !!lit.F[r.id]);
          if (on) any = true;
          it.lines[k].classList.toggle('ng-dim', !on);
        });
        it.label.classList.toggle('ng-dim', !any);
      });
      return lit;
    }

    function setHighlight(id, dir) {
      hl = (id === null || id === undefined) ? null : id;
      hlDir = dir || 'both';
      return applyHighlight();
    }

    function select(sel, g) {
      if (selected) selected.classList.remove('ng-selected');
      selected = g;
      if (g) g.classList.add('ng-selected');
      if (!sel) setHighlight(null);
      else if (sel.type === 'node') setHighlight(sel.item.id);
      if (selectFn) selectFn(sel);
    }

    var moved = false;
    function bindNodeDrag(b) {
      b.g.addEventListener('pointerdown', function (ev) {
        if (ev.button !== 0) return;
        ev.stopPropagation();
        var start = svgPoint(ev), ox = b.x, oy = b.y;
        moved = false;
        b.g.setPointerCapture(ev.pointerId);
        function mv(e) {
          var p = svgPoint(e), dx = p.x - start.x, dy = p.y - start.y;
          if (!moved && Math.abs(dx) + Math.abs(dy) < 4) return;
          moved = true;
          b.x = ox + dx / view.k;
          b.y = oy + dy / view.k;
          b.g.setAttribute('transform', 'translate(' + b.x + ',' + b.y + ')');
          updateWires(b.n.id);
          updateGameDataHubs();
        }
        function up() {
          b.g.removeEventListener('pointermove', mv);
          b.g.removeEventListener('pointerup', up);
          if (!moved) select({ type: 'node', item: b.n }, b.g);
          setTimeout(function () { moved = false; }, 0);
        }
        b.g.addEventListener('pointermove', mv);
        b.g.addEventListener('pointerup', up);
      });
    }

    svg.addEventListener('pointerdown', function (ev) {
      if (ev.button !== 0) return;
      var start = svgPoint(ev), ox = view.x, oy = view.y, did = false;
      svg.setPointerCapture(ev.pointerId);
      function mv(e) {
        var p = svgPoint(e);
        if (Math.abs(p.x - start.x) + Math.abs(p.y - start.y) > 3) did = true;
        view.x = ox + p.x - start.x;
        view.y = oy + p.y - start.y;
        applyView();
      }
      function up() {
        svg.removeEventListener('pointermove', mv);
        svg.removeEventListener('pointerup', up);
        if (!did) select(null, null);
      }
      svg.addEventListener('pointermove', mv);
      svg.addEventListener('pointerup', up);
    });

    svg.addEventListener('wheel', function (ev) {
      ev.preventDefault();
      var p = svgPoint(ev), f = ev.deltaY < 0 ? 1.15 : 1 / 1.15;
      var k = Math.min(4, Math.max(0.1, view.k * f));
      f = k / view.k;
      view.x = p.x - (p.x - view.x) * f;
      view.y = p.y - (p.y - view.y) * f;
      view.k = k;
      applyView();
    }, { passive: false });

    function redrawPreservingView() {
      [frameLayer, gdLayer, wireLayer, nodeLayer].forEach(function (l) { while (l.firstChild) l.removeChild(l.firstChild); });
      selected = null;
      if (!record) return;
      doLayout();
      drawnFrames.slice().sort(function (a, b) { return ancestorFrameChain(a.id).length - ancestorFrameChain(b.id).length; }).forEach(drawFrame);
      drawnNodes.forEach(drawNode);
      wires.forEach(function (w) { if (w.draw) drawWire(w); else w.g = null; });
      updateWires(null);
      drawGameData();
      applyHighlight();
      if (viewFn) viewFn();
    }

    function show(rec, opts) {
      record = rec || null;
      boxes = {};
      nodeById = {};
      frames = {};
      wires = [];
      chainMemo = {};
      childNodes = {};
      childFrames = {};
      levelWires = {};
      folded = {};
      nb = null;
      nbSet = null;
      hl = null;
      gdItems = [];
      ((opts && opts.folded) || []).forEach(function (id) { folded[id] = true; });
      if (record) {
        (record.nodes || []).forEach(function (n) { nodeById[n.id] = n; });
        (record.frames || []).forEach(function (f) {
          frames[f.id] = { id: f.id, f: f, parent: (f.parent === undefined ? null : f.parent) };
          measureFrame(frames[f.id]);
        });
        var wired = {};
        (record.wires || []).forEach(function (w) {
          wired[w.from[0] + '\u0000out\u0000' + w.from[1]] = true;
          wired[w.to[0] + '\u0000in\u0000' + w.to[1]] = true;
        });
        (record.nodes || []).forEach(function (n) {
          boxes[n.id] = measureNode(n, wired);
          var m = levelKey(frames[n.module] ? n.module : null);
          (childNodes[m] = childNodes[m] || []).push(n.id);
        });
        Object.keys(frames).forEach(function (id) {
          if (frames[id].parent !== null && !frames[frames[id].parent]) frames[id].parent = null;
          var m = levelKey(frames[id].parent);
          (childFrames[m] = childFrames[m] || []).push(id);
        });
        Object.keys(nodeById).forEach(function (id) {
          if (!frames[nodeById[id].module]) nodeById[id] = Object.assign({}, nodeById[id], { module: null });
        });
        wires = resolveWires(record);
        wires.forEach(function (w) {
          var k = levelKey(w.level);
          (levelWires[k] = levelWires[k] || []).push(w);
        });
      }
      redrawPreservingView();
      fit();
    }

    function relayout() { if (!record) return; redrawPreservingView(); }

    function getBounds() {
      var x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9;
      drawnNodes.concat(drawnFrames).forEach(function (b) {
        x0 = Math.min(x0, b.x);
        y0 = Math.min(y0, b.y);
        x1 = Math.max(x1, b.x + b.w);
        y1 = Math.max(y1, b.y + b.h);
      });
      return x0 > x1 ? null : { x0: x0, y0: y0, x1: x1, y1: y1, w: x1 - x0, h: y1 - y0 };
    }

    function fit() {
      var bb = getBounds();
      if (!bb) { view = { x: 0, y: 0, k: 1 }; applyView(); return; }
      var r = svg.getBoundingClientRect(), m = 30;
      var k = Math.min((r.width - 2 * m) / bb.w, (r.height - 2 * m) / bb.h, 1.5);
      if (!(k > 0)) k = 1;
      view.k = k;
      view.x = (r.width - bb.w * k) / 2 - bb.x0 * k;
      view.y = (r.height - bb.h * k) / 2 - bb.y0 * k;
      applyView();
    }

    function focusNode(id, minK) {
      var b = boxes[id];
      if (!b || drawnNodes.indexOf(b) < 0) return false;
      var r = svg.getBoundingClientRect();
      var k = Math.min(4, Math.max(view.k, minK || 0.85));
      view.k = k;
      view.x = r.width / 2 - (b.x + b.w / 2) * k;
      view.y = r.height / 2 - (b.y + b.h / 2) * k;
      applyView();
      return true;
    }

    function setGameData(on) {
      gdOn = !!on;
      if (record) {
        while (gdLayer.firstChild) gdLayer.removeChild(gdLayer.firstChild);
        drawGameData();
        applyHighlight();
      }
    }

    function setNeighbourhood(nodeId, n) {
      nb = (nodeId === null || nodeId === undefined || n === null || n === undefined) ? null : { id: String(nodeId), n: n };
      if (record) { redrawPreservingView(); fit(); }
      return drawnNodes.length;
    }

    function selectProgrammatically(id) {
      var b = boxes[id];
      if (selected) selected.classList.remove('ng-selected');
      selected = null;
      if (!b || !b.g || drawnNodes.indexOf(b) < 0) return false;
      selected = b.g;
      b.g.classList.add('ng-selected');
      setHighlight(id);
      return true;
    }

    return {
      show: show, fit: fit, relayout: relayout, setGameData: setGameData, setNeighbourhood: setNeighbourhood, getFolded: getFolded,
      focusNode: focusNode, getBounds: getBounds,
      getView: function () { return { x: view.x, y: view.y, k: view.k }; },
      setView: function (x, y, k) { view.x = x; view.y = y; if (k !== undefined) view.k = Math.min(4, Math.max(0.1, k)); applyView(); },
      getDrawn: function () { return drawnNodes.map(function (b) { return { id: b.n.id, x: b.x, y: b.y, w: b.w, h: b.h, fam: b.fam }; }); },
      highlight: function (id, dir) { setHighlight(id, dir); },
      trace: function (id, dir) {
        var lit = setHighlight(id, dir || 'both');
        if (!lit) return { nodes: [], wires: 0 };
        var ns = Object.keys(lit.V).filter(function (v) { return v.charAt(0) === 'n'; }).map(function (v) { return v.slice(1); });
        return { nodes: ns, wires: Object.keys(lit.W).length };
      },
      select: selectProgrammatically,
      onSelect: function (fn) { selectFn = fn; },
      onFold: function (fn) { foldFn = fn; },
      onViewChange: function (fn) { viewFn = fn; }
    };
  }

  return { create: create, isOurs: isOurs, isOurPin: isOurPin };
})();
