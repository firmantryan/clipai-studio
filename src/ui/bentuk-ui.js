// Shapes panel: shape menu, ready-made options, and full settings in Properties
const aspectRatio = () => { const [w, h] = P.aspect.split(':').map(Number); return h / w; };

function addShape(type, extra = {}, full = false) {
  stop(); snapshot();
  const len = total() || 3;
  const start = full ? 0 : r2(Math.min(pos, Math.max(0, len - 0.5)));
  const end = full ? r2(len) : r2(Math.min(Math.max(len, start + 3), start + 3));
  const o = Object.assign(Bentuk.make(type, start, end), structuredClone(extra));
  P.shapes ||= [];
  P.shapes.push(o);
  select('shape', P.shapes.length - 1);
  render(); save();
  seekTo(Math.max(pos, o.start + 0.4) < o.end ? Math.max(pos, o.start + 0.4) : o.start + 0.01);
}

$('shapeGrid').replaceChildren(...Bentuk.TYPES.map(([type, label]) => el('button', { title: label, onclick: () => addShape(type) }, Bentuk.icon(type, 44), el('small', { textContent: label }))));

// ready-made options (height is computed from the video ratio so it fits the screen)
const READY = [
  [_t("Dark text background"), () => ['bulat', { w: 88, h: 15, y: 64, radius: 45, in: 'fade', fill: { mode: 'solid', c1: '#000000', a1: 55 } }, true]],
  [_t("Bottom fade"), () => ['kotak', { w: 100, h: 50 * aspectRatio(), y: 75, in: 'none', out: 'none', fill: { mode: 'linear', c1: '#000000', a1: 0, c2: '#000000', a2: 85, angle: 90 } }, true]],
  [_t("Top fade"), () => ['kotak', { w: 100, h: 35 * aspectRatio(), y: 17.5, in: 'none', out: 'none', fill: { mode: 'linear', c1: '#000000', a1: 80, c2: '#000000', a2: 0, angle: 90 } }, true]],
  [_t("Frame"), () => ['kotak', { w: 94, h: 100 * aspectRatio() - 6, y: 50, in: 'none', out: 'none', fill: { mode: 'none' }, stroke: { color: '#ffffff', alpha: 100, width: 10 } }, true]],
  [_t("Title ribbon"), () => ['kapsul', { w: 72, h: 11, y: 20, fill: { mode: 'linear', c1: '#ff5a36', a1: 100, c2: '#ffd21f', a2: 100, angle: 0 }, shadow: { on: true, color: '#000000', alpha: 45, blur: 30, dy: 12 } }]],
  [_t("Spotlight"), () => ['lingkaran', { w: 80, h: 80, y: 45, lock: true, in: 'fade', fill: { mode: 'radial', c1: '#ffffff', a1: 45, c2: '#ffffff', a2: 0 } }]],
  [_t("Underline"), () => ['garis', { w: 46, h: 1.4, y: 70, in: 'lebar', fill: { mode: 'solid', c1: '#ffd21f', a1: 100 } }]],
  [_t("Chat bubble"), () => ['gelembung', { w: 66, h: 26, y: 30, radius: 35, fill: { mode: 'solid', c1: '#ffffff', a1: 100 }, shadow: { on: true, color: '#000000', alpha: 35, blur: 24, dy: 8 } }]],
  [_t("Dark glass"), () => ['bulat', { w: 80, h: 50, y: 50, radius: 12, fill: { mode: 'solid', c1: '#0b0b14', a1: 40 }, stroke: { color: '#ffffff', alpha: 25, width: 3 } }]],
];
$('shapeReady').replaceChildren(...READY.map(([label, make]) => {
  const pic = el('i');
  const cv = el('canvas', { width: 180, height: 80 });
  pic.append(cv);
  const [type, extra] = make();
  const sample = Object.assign(Bentuk.make(type, 0, 9), structuredClone(extra), { in: 'none', out: 'none' });
  const g = cv.getContext('2d');
  // the sample is drawn on a small 9:16 "video" so its relative size is visible
  g.fillStyle = '#2a2846'; g.fillRect(0, 0, 180, 80);
  const vw = 45 * 16 / 9 / aspectRatio() > 170 ? 170 : 80 / aspectRatio(), vh = 80;
  g.save(); g.translate((180 - vw) / 2, 0);
  const bg = g.createLinearGradient(0, 0, 0, vh); bg.addColorStop(0, '#6b7896'); bg.addColorStop(1, '#3a4258');
  g.fillStyle = bg; g.fillRect(0, 0, vw, vh);
  g.beginPath(); g.rect(0, 0, vw, vh); g.clip();
  Bentuk.draw(g, vw, vh, sample, 5); g.restore();
  cv.style.width = '100%'; cv.style.height = '100%';
  return el('button', { onclick: () => { const [t, x, full] = make(); addShape(t, x, full); } }, pic, el('small', { textContent: label }));
}));

// ---------- shape settings in Properties ----------
let shownShape = null;
function showShapeProps(o, quiet) {
  const box = $('propShape');
  if (quiet && shownShape === o) {
    for (const n of box.querySelectorAll('[data-k]')) {
      const v = n.dataset.k.split('.').reduce((a, k) => a?.[k], o);
      if (document.activeElement !== n && v !== undefined) n.value = typeof v === 'number' ? r2(v) : v;
      const out = n.parentElement.querySelector('b'); if (out) out.textContent = n.value;
    }
    return;
  }
  if (shownShape === o && box.contains(document.activeElement)) return showShapeProps(o, true);
  shownShape = o;
  const set = (path, v) => { const ks = path.split('.'); const last = ks.pop(); ks.reduce((a, k) => (a[k] ||= {}), o)[last] = v; };
  const get = (path) => path.split('.').reduce((a, k) => a?.[k], o);
  const changed = () => { showTime(pos); };
  const begin = () => { if (!shapeBefore) shapeBefore = state(); };
  const end = () => shapeDone();
  const num = (label, path, min, max, step = 1, unit = '') => {
    const input = el('input', { type: 'range', min, max, step, value: get(path) ?? min });
    input.dataset.k = path;
    const out = el('b', { textContent: r2(+input.value) + unit });
    input.oninput = () => { begin(); set(path, +input.value); out.textContent = r2(+input.value) + unit; if (path === 'w' && o.lock) { o.h = r2(o.h * (+input.value / (o._w || +input.value))); } changed(); };
    input.onpointerdown = () => { o._w = o.w; };
    input.onchange = () => { delete o._w; end(); };
    return el('div', { className: 'pair' }, el('span', { textContent: label }), input, out);
  };
  const color = (label, path, alphaPath) => {
    const c = el('input', { type: 'color', value: get(path) || '#ffffff' });
    c.oninput = () => { begin(); set(path, c.value); changed(); };
    c.onchange = end;
    const row = el('div', { className: 'pair' }, el('span', { textContent: label }), c, el('i'));
    if (!alphaPath) return row;
    const a = el('input', { type: 'range', min: 0, max: 100, value: get(alphaPath) ?? 100 });
    a.dataset.k = alphaPath;
    const out = el('b', { textContent: (get(alphaPath) ?? 100) + '%' });
    a.oninput = () => { begin(); set(alphaPath, +a.value); out.textContent = a.value + '%'; changed(); };
    a.onchange = end;
    return el('div', { className: 'pair', title: _t("Color and opacity (0% = fully transparent)") }, el('span', { textContent: label }), el('span', { className: 'row', style: 'margin:0;gap:6px' }, c, a), out);
  };
  const pick = (label, path, items, after) => {
    const sel2 = el('select', {}, ...items.map(([v, t]) => el('option', { value: v, textContent: t })));
    sel2.value = get(path) ?? items[0][0];
    sel2.onchange = () => { begin(); set(path, sel2.value); after?.(); end(); };
    return el('label', { className: 'slider' }, label, sel2);
  };
  const chips = (path, items) => el('div', { className: 'chips' }, ...items.map(([v, t]) => el('button', { textContent: t, className: get(path) === v ? 'on' : '', onclick: () => { begin(); set(path, v); end(); } })));
  const check = (label, path) => { const c = el('input', { type: 'checkbox', checked: !!get(path) }); c.onchange = () => { begin(); set(path, c.checked); end(); }; return el('label', { className: 'check' }, c, label); };
  const btn = (label, fn, cls = '') => el('button', { textContent: label, className: cls, onclick: fn });
  const f = o.fill || {};
  const grad = f.mode === 'linear' || f.mode === 'radial';
  const swatch = ([name, fill]) => {
    const i = el('i');
    i.style.background = fill.mode === 'radial' ? `radial-gradient(${Bentuk.rgba(fill.c1, fill.a1)}, ${Bentuk.rgba(fill.c2, fill.a2)})`
      : fill.mode === 'linear' ? `linear-gradient(${(fill.angle ?? 90) + 90}deg, ${Bentuk.rgba(fill.c1, fill.a1)}, ${Bentuk.rgba(fill.c2, fill.a2)})` : Bentuk.rgba(fill.c1, fill.a1);
    return el('span', { className: 'sw', title: name, onclick: () => { begin(); o.fill = { ...o.fill, ...structuredClone(fill) }; end(); } }, i);
  };
  const i = P.shapes.indexOf(o);
  box.replaceChildren(
    el('h3', {}, Ikon.el('bentuk', 16), ' ', Bentuk.NAMES[o.type] || _t("Shapes")),
    pick(_t("Shape type"), 'type', Bentuk.TYPES),
    el('h3', { textContent: _t("Fill") }),
    chips('fill.mode', [['none', _t("None")], ['solid', _t("Color")], ['linear', _t("Gradient")], ['radial', 'Radial']]),
    ...(f.mode !== 'none' ? [color(grad ? _t("Color 1") : _t("Color"), 'fill.c1', 'fill.a1')] : []),
    ...(grad ? [color(_t("Color 2"), 'fill.c2', 'fill.a2')] : []),
    ...(f.mode === 'linear' ? [num(_t("Angle"), 'fill.angle', 0, 360, 1, '°')] : []),
    el('div', { className: 'grads' }, ...Bentuk.GRADIENTS.map(swatch)),
    el('p', { className: 'muted small', textContent: _t("Set the percentage to 0 for a transparent color. A gradient from 0% to 85% creates a fade effect.") }),
    el('h3', { textContent: _t("Outline") }),
    color(_t("Color"), 'stroke.color', 'stroke.alpha'),
    num(_t("Thickness"), 'stroke.width', 0, 60, 1),
    ...(['bulat', 'gelembung'].includes(o.type) ? [el('h3', { textContent: _t("Corners") }), num(_t("Round"), 'radius', 0, 100, 1, '%')] : []),
    el('h3', { textContent: _t("Appearance") }),
    num(_t("Opacity"), 'opacity', 0, 100, 1, '%'),
    check(_t("Shadow"), 'shadow.on'),
    ...(o.shadow?.on ? [color(_t("Color"), 'shadow.color', 'shadow.alpha'), num('Blur', 'shadow.blur', 0, 100), num(_t("Distance"), 'shadow.dy', -60, 60)] : []),
    el('h3', { textContent: _t("Size & position") }),
    num(_t("Width"), 'w', 0.5, 150, 0.5, '%'),
    num(_t("Height"), 'h', 0.3, 250, 0.1, '%'),
    check(_t("Lock ratio"), 'lock'),
    num(_t("Play"), 'rot', -180, 180, 1, '°'),
    num('X', 'x', -20, 120, 0.5, '%'),
    num('Y', 'y', -20, 120, 0.5, '%'),
    el('div', { className: 'row' },
      btn(_t("Move to center"), () => { begin(); o.x = 50; o.y = 50; end(); }),
      btn(_t("Full screen"), () => { begin(); Object.assign(o, { x: 50, y: 50, rot: 0, w: 100, h: r2(100 * aspectRatio()) }); end(); })),
    el('h3', { textContent: _t("Animation") }),
    pick(_t("In"), 'in', Bentuk.ANIM_IN),
    pick(_t("Out"), 'out', Bentuk.ANIM_OUT),
    el('h3', { textContent: _t("Timing") }),
    (() => {
      const s = el('input', { type: 'number', step: 0.1, min: 0, value: o.start }), d = el('input', { type: 'number', step: 0.1, min: 0.2, value: r2(o.end - o.start) });
      s.onchange = () => { begin(); const len = o.end - o.start; o.start = r2(Math.max(0, +s.value)); o.end = r2(o.start + len); end(); };
      d.onchange = () => { begin(); o.end = r2(o.start + Math.max(0.2, +d.value)); end(); };
      return el('div', { className: 'row' }, el('label', { className: 'slider grow' }, _t("Start (sec)"), s), el('label', { className: 'slider grow' }, _t("Duration (sec)"), d));
    })(),
    btn(_t("Whole video"), () => { begin(); o.start = 0; o.end = r2(total()); end(); }, 'wide'),
    el('div', { className: 'row' },
      btn(_t("Duplicate"), duplicate),
      btn(_t("Bring forward"), () => { if (i < P.shapes.length - 1) { begin(); P.shapes.splice(i, 1); P.shapes.splice(i + 1, 0, o); sel = { type: 'shape', i: i + 1 }; end(); } }),
      btn(_t("Send backward"), () => { if (i > 0) { begin(); P.shapes.splice(i, 1); P.shapes.splice(i - 1, 0, o); sel = { type: 'shape', i: i - 1 }; end(); } })),
    btn(_t("Delete shape"), remove, 'wide danger'),
  );
}
