// TikTok safe zone, progress bar, auto sound effects, and cover maker
const pbarOf = () => (P.pbar ||= { on: false, pos: 'bawah', color: '#ffd21f', tebal: 12 });
const sfxOf = () => (P.sfx ||= { trans: false, kata: false, judul: false, vol: 60 });

// ---------- TikTok safe zone ----------
let safeOn = false;
try { safeOn = localStorage.getItem('zonaAman') === '1'; } catch {}
function paintSafe() {
  $('btnSafe').classList.toggle('on', safeOn);
  $('safeZone').classList.toggle('hidden', !safeOn || P.aspect !== '9:16');
}
$('btnSafe').onclick = () => { safeOn = !safeOn; try { localStorage.setItem('zonaAman', safeOn ? '1' : '0'); } catch {} paintSafe(); };

// ---------- progress bar ----------
function paintPbar(t) {
  const pb = pbarOf(), bar = $('pbar');
  bar.classList.toggle('hidden', !pb.on);
  if (!pb.on) return;
  const H = $('frame').clientHeight;
  bar.style.height = Math.max(2, (H * (pb.tebal || 12)) / 1920) + 'px';
  bar.style.top = pb.pos === 'atas' ? '0' : ''; bar.style.bottom = pb.pos === 'atas' ? '' : '0';
  const i = bar.firstChild;
  i.style.background = pb.color;
  i.style.width = Math.min(100, (t / Math.max(0.01, videoLen())) * 100) + '%';
}
function fillFitur() {
  const pb = pbarOf(), sx = sfxOf();
  $('pbOn').checked = pb.on; $('pbPos').value = pb.pos; $('pbColor').value = pb.color; $('pbTebal').value = pb.tebal; $('pbVal').textContent = pb.tebal;
  $('sfxTrans').checked = sx.trans; $('sfxKata').checked = sx.kata; $('sfxJudul').checked = sx.judul; $('sfxVol').value = sx.vol; $('sfxVal').textContent = sx.vol + '%';
  paintSafe();
}
for (const [id, key, num] of [['pbOn', 'on'], ['pbPos', 'pos'], ['pbColor', 'color'], ['pbTebal', 'tebal', true]]) {
  $(id).addEventListener($(id).type === 'checkbox' || $(id).tagName === 'SELECT' ? 'change' : 'input', () => {
    pbarOf()[key] = $(id).type === 'checkbox' ? $(id).checked : num ? +$(id).value : $(id).value;
    $('pbVal').textContent = pbarOf().tebal; showTime(pos); save();
  });
}

// ---------- auto sound effects ----------
let sfxFiles = null, sfxAudio = {};
async function loadSfx() {
  if (!sfxFiles) {
    sfxFiles = await call('sfx:files');
    for (const [k, v] of Object.entries(sfxFiles)) { sfxAudio[k] = new Audio(v.url); sfxAudio[k].preload = 'auto'; }
  }
  return sfxFiles;
}
function playSfx(k) {
  const a = sfxAudio[k];
  if (!a) return;
  const c = a.cloneNode();
  c.volume = Math.min(1, (sfxOf().vol ?? 60) / 100);
  c.play().catch(() => {});
}
// when sound effects play, computed from the current timeline
function sfxEvents() {
  const S = sfxOf(), out = [];
  if (S.trans) P.cuts.forEach((c, i) => { if (i && c.transition && c.transition !== 'none') out.push({ t: +Math.max(0, offsetOf(i) - 0.3).toFixed(3), k: 'whoosh' }); });
  if (S.kata && P.useSubs) {
    let last = -9;
    for (const s of [...P.subs].sort((a, b) => a.start - b.start)) {
      const words = s.text.split(/\s+/).filter(Boolean), k = words.findIndex((w) => w.includes('*'));
      if (k < 0) continue;
      const dur = s.end - s.start, kk = s.wd ? dur / s.wd : 1;
      const t = s.start + (Array.isArray(s.words) && s.words.length === words.length ? Math.min(dur - 0.05, s.words[k].s * kk) : k * Math.min(0.24, (dur * 0.6) / words.length));
      if (t - last >= 0.6) { out.push({ t: +t.toFixed(3), k: 'pop' }); last = t; }
    }
  }
  if (S.judul && P.hook) out.push({ t: 0.05, k: 'ding' });
  return out.sort((a, b) => a.t - b.t);
}
let sfxList = [];
function sfxTick(from, to) {
  if (!playing || to <= from || to - from > 1.5 || !sfxList.length) return;
  for (const e of sfxList) if (e.t > from && e.t <= to) playSfx(e.k);
}
const sfxRefresh = async () => { const S = sfxOf(); if (S.trans || S.kata || S.judul) await loadSfx(); sfxList = sfxEvents(); };
for (const [id, key] of [['sfxTrans', 'trans'], ['sfxKata', 'kata'], ['sfxJudul', 'judul']]) $(id).onchange = () => { sfxOf()[key] = $(id).checked; sfxRefresh(); save(); };
$('sfxVol').oninput = () => { sfxOf().vol = +$('sfxVol').value; $('sfxVal').textContent = sfxOf().vol + '%'; save(); };
['whoosh', 'pop', 'ding'].forEach((k, i) => { $('sfxTest' + (i + 1)).onclick = async () => { await loadSfx(); playSfx(k); }; });
// sound effect data for export
async function sfxJob() {
  const S = sfxOf();
  if (!(S.trans || S.kata || S.judul)) return null;
  const files = await loadSfx(), events = sfxEvents();
  return events.length ? { files: Object.fromEntries(Object.entries(files).map(([k, v]) => [k, v.path])), events, vol: S.vol } : null;
}

// ---------- TikTok cover maker ----------
async function openCover() {
  stop();
  const cut = shownCut() || P.cuts[0];
  if (!cut) return info(_t("Cover"), _t("Add a video to the timeline first, then move the playhead to the frame you want as the cover."));
  const clip = clipOf(cut), i = P.cuts.indexOf(cut);
  const srcT = cut.start + Math.max(0, pos - offsetOf(i)) * (cut.speed || 1);
  const [aw, ah] = P.aspect.split(':').map(Number);
  const W = aw >= ah ? 1920 : 1080, H = Math.round((W * ah) / aw);
  const cv = el('canvas', { width: W, height: H }), g = cv.getContext('2d');
  const img = new Image();
  const w = sheet(_t("Create TikTok cover"), 'media');
  w.wrap.querySelector('.modal').classList.add('wide');
  const loading = el('div', { className: 'loading' }, el('i', { className: 'spin' }), el('span', { textContent: _t("Grabbing a full-resolution frame…") }));
  w.body.append(loading);
  try { img.src = await call('frameAt', clip.path, srcT); await img.decode(); }
  catch (e) { loading.replaceWith(el('p', { className: 'err', textContent: _t("Couldn't grab the frame: ") + e.message })); return; }
  const o = { text: (P.hook || P.title || _t("Video title")).replace(/\s+/g, ' ').trim(), pos: 'tengah', size: 120, color: P.subStyle.highlight || '#ffd21f', dark: 25, upper: true };
  const draw = () => {
    g.fillStyle = '#000'; g.fillRect(0, 0, W, H);
    const iw = img.naturalWidth, ih = img.naturalHeight;
    if (cut.cam && !cut.fit) { const r = camRect(cut.cam, iw, ih, W, H); g.drawImage(img, -r.X, -r.Y, r.SW, r.SH); }
    else if (cut.fit === 'blur' || P.fit === 'blur') { const k = Math.max(W / iw, H / ih); g.filter = 'blur(40px) brightness(0.7)'; g.drawImage(img, (W - iw * k) / 2, (H - ih * k) / 2, iw * k, ih * k); g.filter = 'none'; const k2 = Math.min(W / iw, H / ih); g.drawImage(img, (W - iw * k2) / 2, (H - ih * k2) / 2, iw * k2, ih * k2); }
    else { const k = Math.max(W / iw, H / ih); g.drawImage(img, (W - iw * k) / 2, (H - ih * k) / 2, iw * k, ih * k); }
    if (o.dark) { g.fillStyle = `rgba(0,0,0,${o.dark / 100})`; g.fillRect(0, 0, W, H); }
    // text is always centered horizontally (TikTok crops text near the edges)
    const size = (o.size * W) / 1080;
    g.font = `900 ${size}px Montserrat, sans-serif`;
    const words = (o.upper ? o.text.toUpperCase() : o.text).split(/\s+/).filter(Boolean).map((w2) => ({ w: w2.replace(/\*/g, ''), hl: w2.includes('*') }));
    const lines = [];
    let line = [];
    const widthOf = (arr) => g.measureText(arr.map((x) => x.w).join(' ')).width;
    for (const wd of words) { if (line.length && widthOf([...line, wd]) > W * 0.84) { lines.push(line); line = []; } line.push(wd); }
    if (line.length) lines.push(line);
    const lh = size * 1.08, block = lh * lines.length;
    const cy = o.pos === 'atas' ? H * 0.3 : o.pos === 'bawah' ? H * 0.66 : H * 0.5;
    g.textBaseline = 'middle'; g.lineJoin = 'round';
    lines.forEach((ln, k) => {
      const y = cy - block / 2 + lh * (k + 0.5);
      let x = W / 2 - widthOf(ln) / 2;
      for (const wd of ln) {
        const ww = g.measureText(wd.w).width;
        g.shadowColor = 'rgba(0,0,0,.55)'; g.shadowBlur = size * 0.25; g.shadowOffsetY = size * 0.06;
        g.lineWidth = size * 0.16; g.strokeStyle = '#000'; g.strokeText(wd.w, x, y);
        g.shadowColor = 'transparent';
        g.fillStyle = wd.hl ? o.color : '#fff'; g.fillText(wd.w, x, y);
        x += ww + g.measureText(' ').width;
      }
    });
    if (safeView.checked && P.aspect === '9:16') { g.fillStyle = 'rgba(255,42,42,.25)'; g.fillRect(0, 0, W, H * 0.08); g.fillRect(0, H * 0.81, W, H * 0.19); g.fillRect(W * 0.86, H * 0.38, W * 0.14, H * 0.44); }
  };
  const text = el('textarea', { rows: 3, value: o.text });
  text.oninput = () => { o.text = text.value; draw(); };
  const slider = (label, key, min, max, unit = '') => { const r = el('input', { type: 'range', min, max, value: o[key] }); const b = el('b', { textContent: o[key] + unit }); r.oninput = () => { o[key] = +r.value; b.textContent = r.value + unit; draw(); }; return el('label', { className: 'slider' }, el('span', {}, label, ' ', b), r); };
  const chips = el('div', { className: 'chips' }, ...[['atas', _t("Top")], ['tengah', _t("Center")], ['bawah', _t("Bottom")]].map(([v, t]) => { const b = el('button', { textContent: t, className: v === o.pos ? 'on' : '', onclick: () => { o.pos = v; for (const x of chips.children) x.classList.toggle('on', x === b); draw(); } }); return b; }));
  const col = el('input', { type: 'color', value: o.color }); col.oninput = () => { o.color = col.value; draw(); };
  const upper = el('input', { type: 'checkbox', checked: o.upper }); upper.onchange = () => { o.upper = upper.checked; draw(); };
  const safeView = el('input', { type: 'checkbox', checked: true }); safeView.onchange = draw;
  loading.replaceWith(el('div', { className: 'coverEd' }, cv, el('div', {},
    el('label', { className: 'slider' }, _t("Cover title (wrap words in *asterisks* to highlight them)"), text),
    el('div', { className: 'slider' }, _t("Text position")), chips,
    slider(_t("Text size"), 'size', 60, 220), slider(_t("Darken image"), 'dark', 0, 70, '%'),
    el('div', { className: 'row' }, el('label', { className: 'slider' }, _t("Highlight color"), col), el('label', { className: 'check' }, upper, _t("Uppercase"))),
    el('label', { className: 'check' }, safeView, _t("Show TikTok safe zone (not saved)")),
    el('p', { className: 'muted small', textContent: _t("The frame is taken from the current playhead position, at the original file's full resolution. Want a different frame? Close this, move the playhead, and open it again.") }))));
  await document.fonts.load(`900 100px Montserrat`).catch(() => {});
  draw();
  const savePng = el('button', { className: 'primary', textContent: _t("Save PNG") });
  w.foot.append(el('button', { textContent: _t("Close"), onclick: w.close }), savePng);
  savePng.onclick = async () => {
    const keep = safeView.checked; safeView.checked = false; draw();
    let dir = '';
    try { dir = localStorage.getItem('exportDir') || ''; } catch {}
    if (!dir) dir = await call('export:dir');
    const file = await call('saveImage', joinPath(dir, `${safeName(P.title || 'video')} sampul.png`), cv.toDataURL('image/png'));
    safeView.checked = keep; draw();
    w.close();
    toast(_t("Cover saved: {0}", file.split(/[\\/]/).pop()));
    call('reveal', file);
  };
}
$('btnCover').onclick = openCover;
