const $ = (id) => document.getElementById(id);
const fmt = (t) => `${String(Math.floor(t / 60)).padStart(2, '0')}:${String(Math.floor(t % 60)).padStart(2, '0')}`;
const fmtF = (t) => `${fmt(t)}:${String(Math.floor((t % 1) * 30 + 1e-6)).padStart(2, '0')}`;
const r2 = (n) => Math.round(n * 100) / 100;
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
const STYLE = { ...BASE_STYLE, y: 25, template: 'dinamis', anim: 'dinamis', highlight: '#d90416' };
const FX = {
  filter: [['', 'Normal'], ['cerah', _t("Bright")], ['vivid', 'Vivid'], ['hangat', _t("Warm")], ['dingin', _t("Cool")], ['sinema', _t("Cinematic")], ['hitamputih', _t("Black & white")], ['vintage', 'Vintage'], ['tajam', _t("Sharp")]],
  transition: [['none', _t("None")], ['fadeblack', _t("Fade to black")], ['fadewhite', _t("Fade to white")], ['dissolve', _t("Dissolve")], ['slideleft', _t("Slide left")], ['slideright', _t("Slide right")], ['slideup', _t("Slide up")]],
  motion: [['', _t("Still")], ['zoomin', _t("Zoom in")], ['zoomout', _t("Zoom out")]],
};
// approximate filters for the preview
const CSS_FILTER = { cerah: 'brightness(1.12) saturate(1.1)', vivid: 'contrast(1.12) saturate(1.4)', hangat: 'sepia(.25) saturate(1.2)', dingin: 'hue-rotate(12deg) saturate(.95)',
  sinema: 'contrast(1.15) saturate(.85)', hitamputih: 'grayscale(1)', vintage: 'sepia(.45) contrast(.95)', tajam: 'contrast(1.08)' };
const empty = () => ({ clips: [], cuts: [], subs: [], vo: null, music: null, title: '', explanation: '', nextId: 1,
  brief: '', voScript: '', smartPick: true, autoPolish: true, pack: 'auto', hook: '', podcast: null, audioPolish: true, logo: null, outro: true, target: '', aspect: '9:16', fit: 'crop', fitVo: true, useSubs: true, origVolume: 100, musicVolume: 12, subStyle: { ...STYLE }, shapes: [] });
let P = empty();
let past = [], future = [];
let sel = null; // { type: 'cut' | 'sub' | 'vo', i }
const multi = new Set(); // cut / text objects selected in bulk
let anchor = null;
let pos = 0, playing = false, current = -1, pps = 40, snapping = true;
const player = $('player');
const FIELDS = ['brief', 'voScript', 'target', 'aspect', 'fit', 'origVolume', 'musicVolume', 'pack', 'hook'];
const CHECKS = ['fitVo', 'useSubs', 'smartPick', 'outro', 'autoPolish', 'audioPolish'];

Ikon.pasang();

// ---------- dialogs & progress (no built-in popups) ----------
function modal(title, body, buttons, icon) {
  return new Promise((resolve) => {
    $('dlgTitle').replaceChildren(...(icon ? [Ikon.el(icon, 28)] : []), title);
    $('dlgBody').replaceChildren(...[].concat(body).map((b) => (typeof b === 'string' ? Object.assign(document.createElement('p'), { textContent: b }) : b)));
    $('dlgButtons').replaceChildren(...buttons.map(([label, value, cls]) => {
      const b = document.createElement('button');
      b.textContent = label; if (cls) b.className = cls;
      b.onclick = () => { $('dialog').classList.add('hidden'); resolve(value); };
      return b;
    }));
    $('dialog').classList.remove('hidden');
  });
}
const info = (title, text, icon) => modal(title, text, [['OK', true, 'primary']], icon);
const ask = (title, text, yes, icon) => modal(title, text, [[_t("Cancel"), false], [yes, true, 'primary']], icon);

async function call(name, ...args) {
  const r = await window.api.call(name, ...args);
  if (!r.ok) throw new Error(r.error);
  return r.data;
}

async function busy(text, fn) {
  stop();
  $('busyText').textContent = text; $('busyBar').removeAttribute('value');
  $('busy').classList.remove('hidden');
  await call('start');
  try { return await fn(); }
  catch (e) { $('busy').classList.add('hidden'); if (e.message !== 'Dibatalkan') await info(_t("Failed"), e.message); }
  finally { $('busy').classList.add('hidden'); }
}
let statusHook = null; // the export screen has its own view
function setStatus(text, progress, stage) {
  if (statusHook) return statusHook({ text, progress, stage });
  $('busyText').textContent = text;
  if (progress === undefined) $('busyBar').removeAttribute('value'); else $('busyBar').value = progress;
}
window.api.onStatus(({ text, progress, stage }) => {
  if (statusHook) return statusHook({ text, progress, stage });
  $('busyText').textContent = text;
  if (progress === undefined) $('busyBar').removeAttribute('value'); else $('busyBar').value = progress;
});
let cancelled = false;
$('btnCancel').onclick = () => { cancelled = true; $('busyText').textContent = _t("Cancelling…"); call('cancel'); };

// ---------- save & history ----------
let saveTimer;
async function flushSave() {
  clearTimeout(saveTimer);
  await call('project:save', P);
  if (!P.projectId) return;
  const rec = await call('proj:get', P.projectId);
  if (!rec) return;
  const { projectId, ...data } = P;
  data.clips = slim();
  Object.assign(rec, { data, length: videoLen() });
  await call('proj:put', rec);
}
function save() { clearTimeout(saveTimer); saveTimer = setTimeout(flushSave, 400); }
const state = () => JSON.stringify({ cuts: P.cuts, subs: P.subs, shapes: P.shapes || [], voOffset: P.vo?.offset || 0 });
function restore(j) { multi.clear(); const s = JSON.parse(j); P.cuts = s.cuts; P.subs = s.subs; P.shapes = s.shapes || []; if (P.vo) P.vo.offset = s.voOffset; }
function snapshot(before = state()) { past.push(before); if (past.length > 60) past.shift(); future = []; history_buttons(); }
function history_buttons() { $('btnUndo').disabled = !past.length; $('btnRedo').disabled = !future.length; }
function step(from, to) {
  if (!from.length) return;
  stop(); to.push(state()); restore(from.pop()); sel = null; history_buttons(); refresh();
}
function clearHistory() { past = []; future = []; history_buttons(); }

// ---------- timeline data ----------
const clipOf = (cut) => P.clips.find((c) => c.id === cut.clipId);
const videoLen = () => P.cuts.reduce((a, c) => a + cutLen(c), 0);
const total = () => Math.max(videoLen(), P.vo ? (P.vo.offset || 0) + P.vo.duration : 0);
const offsetOf = (i) => P.cuts.slice(0, i).reduce((a, c) => a + cutLen(c), 0);
function cutAt(t) {
  let acc = 0;
  for (let i = 0; i < P.cuts.length; i++) {
    const len = cutLen(P.cuts[i]);
    if (t < acc + len - 1e-6) return { i, inside: t - acc };
    acc += len;
  }
  return null;
}
// change video cuts; subtitles from the footage speech follow along
function changeCuts(fn) {
  stop(); snapshot();
  const old = P.cuts.map((c) => ({ ...c }));
  fn();
  if (!P.vo) P.subs = remapSubs(old, P.cuts, P.subs);
  refresh();
}
function refresh() { render(); save(); seekTo(pos); }

// ---------- footage ----------
// imports appear right away (no waiting screen); heavy preparation runs in the background
async function addFiles(paths) {
  if (!paths.length) return;
  paths = await call('expandPaths', paths);
  if (!paths.length) return info(_t("Import"), _t("No recognized video or photo files there."));
  const failed = [];
  for (const p of paths) {
    if (P.clips.some((c) => c.path === p)) continue;
    try { P.clips.push({ id: 'c' + P.nextId++, ...(await call('import', p, 'video')) }); render(); save(); }
    catch (e) { failed.push(e.message); }
  }
  if (failed.length) await info(_t("Some files were skipped"), failed);
  if (P.cuts.length) seekTo(pos);
  ensureViews(false, 'bg');
}
// updates from background preparation: timeline thumbnails, waveform, preview
window.api.onMedia((m) => {
  let touched = false;
  for (const c of [...P.clips, ...(typeof RES !== 'undefined' && RES?.clip ? [RES.clip] : [])]) {
    if (c.hash !== m.hash) continue;
    touched = true;
    if (m.text !== undefined) c.prep = m.done || m.error ? null : { text: m.text, progress: m.progress };
    if (m.error) c.prepError = m.error;
    for (const k of ['proxy', 'proxyUrl', 'pending', 'strip', 'peaks']) if (m[k] !== undefined) c[k] = m[k];
  }
  if (!touched) return;
  if (m.proxyUrl) { current = -1; player.dataset.url = ''; seekTo(pos); }
  if (m.strip || m.peaks || m.proxyUrl || m.done || m.error) { render(); save(); }
  else paintPrep();
});
// the "preparing" label on the Media card, without redrawing everything
function paintPrep() {
  for (const card of $('bin').children) {
    const c = P.clips.find((x) => x.path === card.title);
    const tag = card.querySelector('.prep');
    if (!c?.prep) { tag?.remove(); continue; }
    const text = `${c.prep.text.replace('…', '')}${c.prep.progress !== undefined ? ' ' + Math.round(c.prep.progress * 100) + '%' : '…'}`;
    if (tag) tag.textContent = text; else card.querySelector('.pic').append(el('i', { className: 'prep', textContent: text }));
  }
  const cut = shownCut(), c = cut && clipOf(cut);
  $('prepMsg').classList.toggle('hidden', !(c && !viewOf(c)));
  if (c && !viewOf(c)) $('prepMsg').textContent = c.prep ? `${c.prep.text} ${c.prep.progress !== undefined ? Math.round(c.prep.progress * 100) + '%' : ''}` : _t("Preparing preview…");
}
$('btnAdd').onclick = async () => addFiles(await call('pick', 'video'));
// files dropped from Explorer arrive with their real paths (from the app, not the page)
window.addDroppedFiles = (paths) => { $('left').classList.remove('drag'); addFiles(paths || []); };
document.addEventListener('dragover', (e) => e.preventDefault());
document.addEventListener('drop', (e) => e.preventDefault());
// dragging footage from the Media panel onto the timeline (pointer events, so it also works
// while the app handles file drops from Explorer)
let mediaDrag = null;
function startMediaDrag(e, c, pic) {
  if (e.button !== 0) return;
  const x0 = e.clientX, y0 = e.clientY;
  const move = (ev) => {
    if (!mediaDrag) {
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return;
      const ghost = pic.cloneNode(true);
      ghost.className = pic.className + ' dragGhost';
      Object.assign(ghost.style, { position: 'fixed', width: pic.offsetWidth + 'px', height: pic.offsetHeight + 'px', pointerEvents: 'none', opacity: '0.85', zIndex: 9999, left: '0', top: '0' });
      document.body.append(ghost);
      mediaDrag = { id: c.id, ghost };
    }
    mediaDrag.ghost.style.transform = `translate(${ev.clientX - 40}px, ${ev.clientY - 24}px)`;
    const over = document.elementFromPoint(ev.clientX, ev.clientY);
    if (!over || !over.closest('#scroll')) return hideDrop();
    const t = timeAt(ev.clientX);
    let k = P.cuts.findIndex((o, n) => t < offsetOf(n) + cutLen(o) / 2);
    if (k < 0) k = P.cuts.length;
    showDrop(offsetOf(k), ev);
  };
  const up = (ev) => {
    document.removeEventListener('pointermove', move);
    document.removeEventListener('pointerup', up);
    if (!mediaDrag) return;
    const d = mediaDrag; mediaDrag = null;
    d.ghost.remove(); hideDrop();
    const over = document.elementFromPoint(ev.clientX, ev.clientY);
    if (over && over.closest('#scroll')) insertClip(d.id, timeAt(ev.clientX));
  };
  document.addEventListener('pointermove', move);
  document.addEventListener('pointerup', up);
}
function insertClip(id, t) {
  const clip = P.clips.find((c) => c.id === id);
  let at = P.cuts.findIndex((c, i) => t < offsetOf(i) + cutLen(c) / 2);
  if (at < 0) at = P.cuts.length;
  changeCuts(() => P.cuts.splice(at, 0, { clipId: id, start: 0, end: r2(clip.duration), note: '' }));
  sel = { type: 'cut', i: at }; render();
}

for (const [kind, btn, del] of [['vo', 'btnVo', 'voDel'], ['music', 'btnMusic', 'musicDel']]) {
  $(btn).onclick = async () => {
    const [p] = await call('pick', 'audio');
    if (!p) return;
    await busy(_t("Preparing audio…"), async () => {
      P[kind] = { ...(await call('import', p, 'audio')), offset: 0 };
      if (kind === 'vo') { P.subs = []; P.origVolume = 15; $('origVolume').value = 15; clearHistory(); }
      refresh();
    });
  };
  $(del).onclick = () => {
    stop(); P[kind] = null;
    if (kind === 'vo') { P.subs = []; P.origVolume = 100; $('origVolume').value = 100; clearHistory(); }
    sel = null; refresh();
  };
}

// ---------- AI ----------
function apply(res) {
  snapshot();
  const off = P.vo?.offset || 0;
  const keepText = P.vo && !res.subs.length; // cut silent pauses: VO text must not be lost
  Object.assign(P, { cuts: res.cuts, subs: keepText ? P.subs : res.subs.map((s) => ({ ...s, start: r2(s.start + off), end: r2(s.end + off) })), title: res.title || P.title, explanation: res.explanation });
  sel = null; pos = 0; refresh(); fitZoom();
}
const slim = () => P.clips.map(({ peaks, strip, ...c }) => c);
const audioOf = (a) => a && (({ peaks, strip, ...x }) => x)(a);
const planInput = () => ({ clips: slim(), music: audioOf(P.music), smartPick: P.smartPick, vo: P.vo, voScript: P.voScript, brief: P.brief, targetSec: +P.target || 0, fitVo: P.fitVo });
// AI / montage results are polished by the edit brain before going on the timeline
async function applyNew(res) {
  if (P.autoPolish && res.cuts.length) {
    res.cuts = (await call('polish', { cuts: res.cuts, clips: slim(), pack: P.pack, music: audioOf(P.music) })).cuts;
    if (!res.subs.length && !P.vo && res.title) res.subs = [{ start: 0, end: 2.2, text: res.title }];
  }
  apply(res);
}
$('btnPlan').onclick = () => busy(_t("Starting…"), async () => applyNew(await call('plan', planInput())));
$('btnPolish').onclick = () => busy(_t("Polishing…"), async () => {
  if (!P.cuts.length) throw new Error(_t("The timeline is empty."));
  const { cuts, stats, mood } = await call('polish', { cuts: P.cuts, clips: slim(), pack: P.pack, music: audioOf(P.music) });
  changeCuts(() => { P.cuts = cuts; });
  P.explanation = _t("{0}Polished: {1} transitions, {2} slow zooms, {3} dark cuts brightened. You can Undo this.", mood ? _t("Music {0} (~{1} BPM). ", mood.mood, mood.bpm) : '', stats.fancy, stats.zooms, stats.brightened);
  render(); save();
});
$('btnRevise').onclick = () => busy(_t("Revising…"), async () => {
  const revision = $('revision').value.trim();
  if (!P.cuts.length) throw new Error(_t("Create the video first, then revise it."));
  if (!revision) throw new Error(_t("Write your revision first."));
  apply(await call('plan', { ...planInput(), current: P.cuts, revision }));
  $('revision').value = '';
});
$('btnMontage').onclick = () => busy(_t("Scoring footage…"), async () => applyNew(await call('montage', { clips: slim(), vo: audioOf(P.vo), music: audioOf(P.music), target: +P.target || 0 })));
$('btnBeat').onclick = () => busy(_t("Finding the beat…"), async () => {
  if (!P.cuts.length) throw new Error(_t("The timeline is empty."));
  if (!P.music) throw new Error(_t("Add music in the Audio tab first."));
  const cuts = await call('beatcut', { cuts: P.cuts, clips: slim(), music: audioOf(P.music) });
  changeCuts(() => { P.cuts = cuts; });
});
let logoData = '';
async function showLogo() {
  logoData = P.logo ? await call('logo:read', P.logo.path).catch(() => '') : '';
  if (P.logo && !logoData) P.logo = null;
  $('logoImg').src = logoData || 'data:,'; $('logoImg').classList.toggle('hidden', !logoData);
  $('logoName').textContent = P.logo ? P.logo.path.split(/[\\/]/).pop() : _t("No logo yet");
}
$('btnLogo').onclick = async () => { const [p] = await call('pick', 'logo'); if (p) { P.logo = { path: p }; await showLogo(); save(); } };
$('btnLogoDel').onclick = async () => { P.logo = null; await showLogo(); save(); };
$('btnSilence').onclick = () => busy(_t("Detecting pauses…"), async () => apply(await call('silencecut', P.clips.map(({ peaks, strip, ...c }) => c))));

// ---------- toolbar ----------
function split() {
  if (sel?.type === 'shape') {
    const o = P.shapes[sel.i];
    if (pos > o.start + 0.2 && pos < o.end - 0.2) { snapshot(); const b = { ...structuredClone(o), id: Bentuk.make(o.type, 0, 1).id, start: r2(pos) }; o.end = r2(pos); P.shapes.splice(sel.i + 1, 0, b); refresh(); }
    return;
  }
  if (sel?.type === 'sub') {
    const s = P.subs[sel.i];
    if (pos > s.start + 0.2 && pos < s.end - 0.2) { snapshot(); P.subs.splice(sel.i + 1, 0, { ...s, start: r2(pos) }); s.end = r2(pos); refresh(); }
    return;
  }
  const at = cutAt(pos);
  if (!at || at.inside < 0.1 || cutLen(P.cuts[at.i]) - at.inside < 0.1) return;
  changeCuts(() => {
    const c = P.cuts[at.i], mid = r2(c.start + at.inside * (c.speed || 1));
    P.cuts.splice(at.i + 1, 0, { ...c, start: mid }); c.end = mid;
  });
  sel = { type: 'cut', i: at.i + 1 }; render();
}
function trim(side) {
  const at = cutAt(pos);
  if (!at) return;
  const c = P.cuts[at.i], mid = r2(c.start + at.inside * (c.speed || 1));
  if (mid - c.start < 0.1 || c.end - mid < 0.1) return;
  const start = offsetOf(at.i);
  changeCuts(() => { if (side === 'l') c.start = mid; else c.end = mid; });
  sel = { type: 'cut', i: at.i }; render();
  if (side === 'l') seekTo(start);
}
function remove() {
  if (multi.size) return removeMany();
  if (!sel) return;
  if (sel.type === 'cut') changeCuts(() => P.cuts.splice(sel.i, 1));
  else if (sel.type === 'sub') { stop(); snapshot(); P.subs.splice(sel.i, 1); }
  else if (sel.type === 'shape') { stop(); snapshot(); P.shapes.splice(sel.i, 1); }
  else return;
  sel = null; refresh();
}
function duplicate() {
  if (sel?.type === 'shape') {
    stop(); snapshot();
    const o = P.shapes[sel.i], copy = { ...structuredClone(o), id: Bentuk.make(o.type, 0, 1).id, x: Math.min(95, o.x + 4), y: Math.min(95, o.y + 4) };
    P.shapes.splice(sel.i + 1, 0, copy); sel = { type: 'shape', i: sel.i + 1 }; refresh(); return;
  }
  if (sel?.type !== 'cut') return;
  changeCuts(() => P.cuts.splice(sel.i + 1, 0, { ...P.cuts[sel.i] }));
}
$('btnUndo').onclick = () => step(past, future);
$('btnRedo').onclick = () => step(future, past);
$('btnSplit').onclick = split;
$('btnTrimL').onclick = () => trim('l');
$('btnTrimR').onclick = () => trim('r');
$('btnDel').onclick = remove;
$('btnDup').onclick = duplicate;
$('btnSnap').onclick = () => { snapping = !snapping; $('btnSnap').classList.toggle('on', snapping); };
document.addEventListener('keydown', (e) => {
  if (/INPUT|TEXTAREA|SELECT/.test(e.target.tagName) && e.target.type !== 'range') return;
  if (!$('dialog').classList.contains('hidden') || !$('busy').classList.contains('hidden')) return;
  const k = e.key.toLowerCase();
  const map = { ' ': () => (playing ? stop() : play()), s: split, q: () => trim('l'), w: () => trim('r'), delete: remove, backspace: remove,
    arrowleft: () => { stop(); seekTo(pos - 1 / 30); }, arrowright: () => { stop(); seekTo(pos + 1 / 30); } };
  if ((e.ctrlKey || e.metaKey) && k === 'a') selectAll();
  else if (k === 'escape') selectNone();
  else if (e.ctrlKey && k === 'z') step(past, future);
  else if (e.ctrlKey && k === 'y') step(future, past);
  else if (!e.ctrlKey && map[k]) map[k]();
  else return;
  e.preventDefault();
});

// ---------- theme ----------
function setTheme(t) {
  document.documentElement.dataset.theme = t;
  $('brand').src = t === 'light' ? 'logo-terang.svg' : 'logo.svg';
  try { localStorage.setItem('tema', t); } catch {}
}
let theme = 'dark';
try { theme = localStorage.getItem('tema') || 'dark'; } catch {}
setTheme(theme);
$('btnTheme').onclick = () => { setTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'); drawRuler(); };
const filterBin = () => { const q = $('binSearch').value.trim().toLowerCase(); for (const c of $('bin').children) c.classList.toggle('hidden', !!q && !c.textContent.toLowerCase().includes(q)); };
$('binSearch').oninput = filterBin;
new MutationObserver(filterBin).observe($('bin'), { childList: true });

// ---------- panel sizes ----------
const PANEL = { l: ['--wl', 340, 260, 640], r: ['--wr', 300, 240, 560], b: ['--hb', 316, 220, 640] };
function setPanel(k, v) {
  const [name, def, min, max] = PANEL[k];
  const room = k === 'b' ? innerHeight - 300 : innerWidth - 420 - parseFloat(getComputedStyle(document.body).getPropertyValue(k === 'l' ? '--wr' : '--wl') || 300);
  const n = Math.round(Math.max(min, Math.min(max, Math.max(min, room), v || def)));
  document.body.style.setProperty(name, n + 'px');
  return n;
}
let sizes = {};
try { sizes = JSON.parse(localStorage.getItem('panel')) || {}; } catch {}
for (const k of Object.keys(PANEL)) setPanel(k, sizes[k]);
const keepSizes = () => { try { localStorage.setItem('panel', JSON.stringify(sizes)); } catch {} };
for (const node of document.querySelectorAll('.split')) {
  const k = node.dataset.split;
  node.onpointerdown = (e) => {
    if (e.button) return;
    const start = parseFloat(document.body.style.getPropertyValue(PANEL[k][0])), x0 = e.clientX, y0 = e.clientY;
    node.classList.add('on');
    drag(e, (_d, ev) => { sizes[k] = setPanel(k, k === 'l' ? start + ev.clientX - x0 : k === 'r' ? start - ev.clientX + x0 : start - ev.clientY + y0); },
      () => { node.classList.remove('on'); keepSizes(); drawRuler(); layout(); showTime(pos); });
  };
  node.ondblclick = () => { delete sizes[k]; setPanel(k); keepSizes(); };
}
window.addEventListener('resize', () => { for (const k of Object.keys(PANEL)) setPanel(k, sizes[k]); drawRuler(); });

// ---------- timeline drawing ----------
const X = (t) => t * pps;
const timeAt = (clientX) => Math.max(0, (clientX - $('tracks').getBoundingClientRect().left) / pps);
function setZoom(v) { $('zoom').value = v; pps = 4 * Math.pow(75, v / 100); render(); showTime(pos); }
function fitZoom() { const t = total(); if (t) setZoom(Math.max(0, Math.min(100, 100 * Math.log((($('scroll').clientWidth - 40) / t) / 4) / Math.log(75)))); $('scroll').scrollLeft = 0; }
$('zoom').oninput = () => setZoom(+$('zoom').value);
$('btnZoomIn').onclick = () => setZoom(Math.min(100, +$('zoom').value + 8));
$('btnZoomOut').onclick = () => setZoom(Math.max(0, +$('zoom').value - 8));
$('btnFitZoom').onclick = fitZoom;
$('scroll').addEventListener('wheel', (e) => {
  e.preventDefault();
  if (e.ctrlKey) setZoom(Math.max(0, Math.min(100, +$('zoom').value - Math.sign(e.deltaY) * 5)));
  else $('scroll').scrollLeft += e.deltaY + e.deltaX;
}, { passive: false });
$('scroll').addEventListener('scroll', drawRuler);

function drawRuler() {
  const cv = $('ruler'), w = $('scroll').clientWidth, left = $('scroll').scrollLeft;
  cv.width = w;
  const g = cv.getContext('2d');
  g.fillStyle = getComputedStyle(document.body).getPropertyValue('--muted'); g.font = '10px Consolas, monospace';
  const gap = [0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300].find((s) => s * pps >= 70) || 600;
  for (let t = Math.floor(left / pps / gap) * gap; X(t) - left < w; t += gap) {
    const x = Math.round(X(t) - left);
    g.fillRect(x, 16, 1, 10); g.fillText(gap < 1 ? `${fmt(t)}.${Math.round((t % 1) * 10)}` : fmt(t), x + 3, 12);
    for (let k = 1; k < 5; k++) g.fillRect(x + Math.round(X(gap) * k / 5), 22, 1, 4);
  }
}

function wave(peaks, from, to, width, height) {
  const cv = el('canvas', { width: Math.max(1, Math.min(8000, Math.round(width))), height });
  cv.style.width = width + 'px';
  const g = cv.getContext('2d');
  g.fillStyle = '#ffffff90';
  const top = Math.max(20, ...peaks.slice(0, 20000));
  for (let x = 0; x < cv.width; x += 2) {
    const v = peaks[Math.floor((from + (to - from) * x / cv.width) * 20)] || 0;
    const h = Math.max(1, v / top * height);
    g.fillRect(x, height - h, 1.4, h);
  }
  return cv;
}

function filmstrip(c, cut) {
  const box = el('div', { className: 'strip' });
  if (!c.strip) return box;
  const width = X(cutLen(cut));
  for (let x = 0; x < width; x += 96) {
    const i = Math.min(c.strip.count - 1, Math.floor((cut.start + x / pps * (cut.speed || 1)) / c.strip.step));
    const d = el('div');
    d.style.cssText = `left:${x}px;background-image:url("${c.strip.url}");background-position:${-96 * i}px 0`;
    box.append(d);
  }
  return box;
}

function block(cls, start, len, label, type, i, icons = []) {
  const b = el('div', { className: `blk ${cls}` + ((sel?.type === type && sel.i === i) || multi.has(listOf(type)?.[i]) ? ' sel' : ''), title: label }, el('label', {}, ...icons, label));
  b.style.left = X(start) + 'px'; b.style.width = Math.max(6, X(len)) + 'px';
  return b;
}

function select(type, i) { multi.clear(); sel = { type, i }; anchor = { type, i }; showTab('r', 'prop'); }

// ---------- bulk selection ----------
const listOf = (type) => (type === 'cut' ? P.cuts : type === 'sub' ? P.subs : type === 'shape' ? P.shapes : null);
function single2multi() { if (sel && listOf(sel.type)?.[sel.i]) multi.add(listOf(sel.type)[sel.i]); sel = null; }
// Ctrl+click adds/removes, Shift+click selects a range
function multiClick(e, type, i) {
  if (!(e.ctrlKey || e.metaKey || e.shiftKey)) return false;
  stop();
  const list = listOf(type), from = anchor?.type === type ? anchor.i : sel?.type === type ? sel.i : i;
  single2multi();
  if (e.shiftKey) for (let k = Math.min(from, i); k <= Math.max(from, i); k++) multi.add(list[k]);
  else { if (multi.has(list[i])) multi.delete(list[i]); else multi.add(list[i]); anchor = { type, i }; }
  render();
  return true;
}
function selectAll() { stop(); sel = null; for (const o of [...P.cuts, ...P.subs, ...(P.shapes || [])]) multi.add(o); render(); }
function selectNone() { multi.clear(); sel = null; render(); }
function removeMany() {
  stop(); snapshot();
  const old = P.cuts.map((c) => ({ ...c })), before = P.cuts.length;
  P.subs = P.subs.filter((s) => !multi.has(s));
  P.shapes = (P.shapes || []).filter((s) => !multi.has(s));
  P.cuts = P.cuts.filter((c) => !multi.has(c));
  if (!P.vo && P.cuts.length !== before) P.subs = remapSubs(old, P.cuts, P.subs);
  multi.clear(); sel = null; refresh();
}
const pickedCuts = () => (multi.size ? P.cuts.filter((c) => multi.has(c)) : sel?.type === 'cut' ? [P.cuts[sel.i]] : []);
$('btnAll').onclick = selectAll;
$('btnSelNone').onclick = selectNone;
$('btnSelDel').onclick = removeMany;

// drag with the mouse; onMove receives the difference in seconds
function drag(e, onMove, onEnd) {
  const x0 = e.clientX, y0 = e.clientY, sc0 = $('scroll').scrollLeft;
  let moved = false;
  const move = (ev) => {
    const dx = ev.clientX - x0 + $('scroll').scrollLeft - sc0;
    if (!moved && Math.abs(dx) < 4 && Math.abs(ev.clientY - y0) < 4) return;
    moved = true; onMove(dx / pps, ev);
  };
  const up = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); onEnd(moved); };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
}
const snapTime = (t, points) => {
  if (!snapping) return t;
  const hit = points.find((p) => Math.abs(p - t) * pps < 8);
  return hit === undefined ? t : hit;
};
const edgePoints = () => [0, pos, ...P.cuts.map((c, i) => offsetOf(i) + cutLen(c))];

// small image "held" by the cursor while moving a clip
function makeGhost(c, cut) {
  const pic = el('div', { className: 'gpic' });
  const strip = filmstrip(c, { ...cut, end: cut.start + 0.1 }).firstChild;
  if (strip) pic.append(strip);
  const g = el('div', { id: 'ghost' }, pic, el('small', { textContent: `${c.name} · ${cutLen(cut).toFixed(1)}s` }));
  document.body.append(g);
  return g;
}
function showDrop(t, ev) {
  const line = $('dropline'), sc = $('scroll'), r = sc.getBoundingClientRect();
  line.classList.remove('hidden');
  line.style.left = X(t) + 'px';
  line.firstChild.textContent = fmtF(t);
  if (ev && ev.clientX > r.right - 30) sc.scrollLeft += 14;
  if (ev && ev.clientX < r.left + 30) sc.scrollLeft -= 14;
}
const hideDrop = () => $('dropline').classList.add('hidden');
function videoBlock(cut, i) {
  const c = clipOf(cut);
  const br = cut.broll && P.clips.find((x) => x.id === cut.broll.clipId);
  const marks = [cut.transition && cut.transition !== 'none' && 'markTransisi', cut.filter && 'markFilter', cut.motion && 'markGerak', cut.cam && 'kamera'].filter(Boolean).map((n) => Ikon.el(n, 12));
  const speed = cut.speed && cut.speed !== 1 ? cut.speed + 'x  ' : '';
  const b = block('v', offsetOf(i), cutLen(cut), `${speed}${br ? 'B-roll: ' + br.name : c.name}  ${cutLen(cut).toFixed(1)}s`, 'cut', i, marks);
  b.append(filmstrip(c, cut));
  if (c.peaks) { const w = wave(c.peaks, cut.start, cut.end, X(cutLen(cut)), 14); b.append(w); }
  b.onpointerdown = (e) => {
    if (e.button || multiClick(e, 'cut', i)) return;
    stop(); select('cut', i);
    const side = e.target.dataset.side;
    const before = state(), old = P.cuts.map((k) => ({ ...k }));
    const commit = (moved) => {
      if (!moved) return render();
      if (!P.vo) P.subs = remapSubs(old, P.cuts, P.subs);
      snapshot(before); refresh();
    };
    if (side) {
      drag(e, (d) => {
        const k = P.cuts[i], o = old[i];
        const sp = o.speed || 1;
        if (side === 'l') k.start = r2(Math.max(0, Math.min(o.end - 0.2, o.start + d * sp)));
        else {
          const at = offsetOf(i);
          const end = (snapTime(at + cutLen(o) + d, [pos, P.vo ? (P.vo.offset || 0) + P.vo.duration : -99]) - at) * sp + o.start;
          k.end = r2(Math.max(o.start + 0.2, Math.min(c.duration, end)));
        }
        render();
        player.pause(); current = -1; loadCut(i, side === 'l' ? 0 : cutLen(k) - 0.03);
      }, commit);
    } else {
      let target = i, ghost = null;
      drag(e, (_d, ev) => {
        const t = timeAt(ev.clientX);
        // nearest cut point in the arrangement currently shown
        let k = P.cuts.findIndex((o, n) => t < offsetOf(n) + cutLen(o) / 2);
        if (k < 0) k = P.cuts.length;
        target = k > i ? k - 1 : k;
        showDrop(offsetOf(k), ev);
        if (!ghost) ghost = makeGhost(c, cut);
        ghost.style.transform = `translate(${ev.clientX - 48}px, ${ev.clientY - 30}px) rotate(-2deg)`;
        $('trVideo').children[i].classList.add('dragging');
      }, (moved) => {
        ghost?.remove(); hideDrop();
        if (moved) { const [k] = P.cuts.splice(i, 1); P.cuts.splice(target, 0, k); sel = { type: 'cut', i: target }; }
        commit(moved);
        if (!moved) seekTo(timeAt(e.clientX));
      });
    }
    render();
  };
  b.append(el('div', { className: 'edge l' }), el('div', { className: 'edge r' }));
  b.querySelector('.edge.l').dataset.side = 'l'; b.querySelector('.edge.r').dataset.side = 'r';
  return b;
}

function subBlock(s, i) {
  const b = block('t', s.start, s.end - s.start, s.text.replace(/\*/g, ''), 'sub', i, [Ikon.el('teks', 12)]);
  b.append(el('div', { className: 'edge l' }), el('div', { className: 'edge r' }));
  b.querySelector('.edge.l').dataset.side = 'l'; b.querySelector('.edge.r').dataset.side = 'r';
  b.onpointerdown = (e) => {
    if (e.button || multiClick(e, 'sub', i)) return;
    stop(); select('sub', i);
    const side = e.target.dataset.side, before = state(), o = { ...s };
    drag(e, (d) => {
      const points = edgePoints();
      if (side === 'l') s.start = r2(Math.max(0, Math.min(o.end - 0.2, snapTime(o.start + d, points))));
      else if (side === 'r') s.end = r2(Math.max(o.start + 0.2, snapTime(o.end + d, points)));
      else { s.start = r2(Math.max(0, snapTime(o.start + d, points))); s.end = r2(s.start + o.end - o.start); }
      render(); showTime(pos);
      showDrop(side === 'r' ? s.end : s.start);
    }, (moved) => { hideDrop(); if (moved) { snapshot(before); P.subs.sort((a, z) => a.start - z.start); sel = { type: 'sub', i: P.subs.indexOf(s) }; refresh(); } else seekTo(s.start + 0.01); });
    render();
  };
  return b;
}

function shapeBlock(o, i) {
  const b = block('s', o.start, o.end - o.start, Bentuk.NAMES[o.type] || _t("Shapes"), 'shape', i, [Ikon.el('bentuk', 12)]);
  b.append(el('div', { className: 'edge l' }), el('div', { className: 'edge r' }));
  b.querySelector('.edge.l').dataset.side = 'l'; b.querySelector('.edge.r').dataset.side = 'r';
  b.onpointerdown = (e) => {
    if (e.button || multiClick(e, 'shape', i)) return;
    stop(); select('shape', i);
    const side = e.target.dataset.side, before = state(), old = { ...o };
    drag(e, (d) => {
      const points = edgePoints();
      if (side === 'l') o.start = r2(Math.max(0, Math.min(old.end - 0.2, snapTime(old.start + d, points))));
      else if (side === 'r') o.end = r2(Math.max(old.start + 0.2, snapTime(old.end + d, points)));
      else { o.start = r2(Math.max(0, snapTime(old.start + d, points))); o.end = r2(o.start + old.end - old.start); }
      render(); showTime(pos); showDrop(side === 'r' ? o.end : o.start);
    }, (moved) => { hideDrop(); if (moved) { snapshot(before); refresh(); } else seekTo(Math.max(pos, o.start) < o.end ? Math.max(pos, o.start) : o.start + 0.01); });
    render();
  };
  return b;
}

function render() {
  podSources();
  const width = X(total()) + 400;
  $('tracks').style.width = width + 'px';
  $('trText').replaceChildren(...P.subs.map(subBlock));
  $('trShape').replaceChildren(...(P.shapes || []).map(shapeBlock));
  $('trVideo').replaceChildren(...P.cuts.map(videoBlock));
  $('trVo').replaceChildren();
  if (P.vo) {
    const at = P.vo.offset || 0;
    const b = block('a', at, P.vo.duration, P.vo.name, 'vo', 0);
    b.append(wave(P.vo.peaks || [], 0, P.vo.duration, X(P.vo.duration), 28));
    b.onpointerdown = (e) => {
      if (e.button) return;
      stop(); select('vo', 0);
      const before = state(), o = at, subs = P.subs.map((s) => ({ ...s }));
      drag(e, (d) => {
        P.vo.offset = r2(Math.max(0, snapTime(o + d, edgePoints())));
        const shift = P.vo.offset - o;
        P.subs = subs.map((s) => ({ ...s, start: r2(Math.max(0, s.start + shift)), end: r2(Math.max(0.1, s.end + shift)) }));
        render(); showTime(pos);
      }, (moved) => { if (moved) { snapshot(before); refresh(); } else seekTo(timeAt(e.clientX)); });
      render();
    };
    $('trVo').append(b);
  }
  $('trMusic').replaceChildren(...(P.music ? [block('m', 0, total() || P.music.duration, P.music.name, 'music', 0)] : []));

  $('bin').replaceChildren(...P.clips.map((c, i) => {
    const pic = el('div', { className: 'pic' },
      el('button', { className: 'add', title: _t("Add to the end of the timeline"), onclick: () => insertClip(c.id, 1e9) }, Ikon.el('tambah', 18)),
      el('button', { className: 'del', title: _t("Remove from project"), onclick: () => {
        stop(); const old = P.cuts; P.clips.splice(i, 1); P.cuts = old.filter((k) => k.clipId !== c.id);
        if (!P.vo) P.subs = remapSubs(old, P.cuts, P.subs);
        sel = null; clearHistory(); refresh();
      } }, Ikon.el('tutup', 18)),
      el('span', { textContent: fmt(c.duration) }));
    if (c.strip) {
      pic.style.backgroundImage = `url("${c.strip.url}")`;
      pic.style.backgroundSize = `auto 100%`;
      pic.style.backgroundPosition = `${c.strip.count > 1 ? 33 : 50}% 0`;
    }
    if (c.prep) pic.append(el('i', { className: 'prep', textContent: c.prep.text }));
    const note = el('input', { type: 'text', className: 'note', placeholder: _t("what's in this video…"), value: c.note || '', title: _t("Description for the AI (optional)") });
    note.oninput = () => { c.note = note.value; save(); };
    pic.onpointerdown = (e) => startMediaDrag(e, c, pic);
    return el('div', { className: 'card', title: c.path }, pic, el('div', { textContent: c.name }), note);
  }));

  $('subList').replaceChildren(...P.subs.map((s, i) => el('div', { className: 'subrow' + (sel?.type === 'sub' && sel.i === i ? ' sel' : ''),
    onclick: () => { stop(); select('sub', i); render(); seekTo(s.start + 0.01); } },
  el('span', { className: 'muted', textContent: fmt(s.start) }), el('span', { className: 'grow', textContent: s.text }))));

  const cut = sel?.type === 'cut' ? P.cuts[sel.i] : null;
  const sub = sel?.type === 'sub' ? P.subs[sel.i] : null;
  const shape = sel?.type === 'shape' ? P.shapes[sel.i] : null;
  $('propClip').classList.toggle('hidden', !cut);
  $('propText').classList.toggle('hidden', !sub);
  $('propShape').classList.toggle('hidden', !shape);
  for (const n of document.querySelectorAll('.page[data-page=prop] > h3, .page[data-page=prop] > label, .page[data-page=prop] > p')) n.classList.toggle('hidden', !!shape);
  if (shape) showShapeProps(shape);
  for (const box of document.querySelectorAll('.chips[data-fx]')) {
    const value = cut ? cut[box.dataset.fx] || (box.dataset.fx === 'transition' ? 'none' : '') : null;
    for (const b of box.children) b.classList.toggle('on', b.dataset.value === value);
  }
  if (cut) { $('edSpeed').value = cut.speed || 1; $('edVolume').value = Math.round((cut.volume ?? 1) * 100); $('edVolVal').textContent = $('edVolume').value + '%'; }
  if (cut) { $('edScale').value = Math.round((cut.scale || 1) * 100); $('edScaleVal').textContent = $('edScale').value + '%'; }
  if (cut) { $('edName').textContent = `#${sel.i + 1} ${clipOf(cut).name}`; $('edStart').value = cut.start; $('edEnd').value = cut.end; $('edNote').textContent = cut.note || ''; }
  showCamera(cut);
  showScript();
  if (sub && document.activeElement !== $('subText')) $('subText').value = sub.text;
  if (sub) { $('subVariant').value = sub.variant || 'auto'; $('subCard').checked = !!sub.card; }

  $('voName').textContent = P.vo ? `${P.vo.name} (${fmt(P.vo.duration)})` : _t("none yet");
  $('musicName').textContent = P.music ? P.music.name : _t("none yet");
  $('voDel').classList.toggle('hidden', !P.vo);
  $('musicDel').classList.toggle('hidden', !P.music);
  showSelBar();
  $('explain').textContent = P.explanation;
  $('projTitle').textContent = P.title || _t("Untitled project");
  $('origVal').textContent = P.origVolume + '%'; $('musVal').textContent = P.musicVolume + '%';
  const [w, h] = { '9:16': [1080, 1920], '16:9': [1920, 1080], '1:1': [1080, 1080], '4:5': [1080, 1350] }[P.aspect];
  $('resInfo').textContent = `${w} × ${h} · 30 fps`;
  setAudio($('voAudio'), P.vo); setAudio($('musicAudio'), P.music);
  drawRuler(); layout(); movePlayhead();
}
function setAudio(a, m) { const url = m ? m.proxyUrl : ''; if (a.dataset.url !== url) { a.dataset.url = url; if (url) a.src = url; else a.removeAttribute('src'); } }

// ruler = move the playhead; empty area = drag a box to select several
$('tracks').addEventListener('pointerdown', (e) => {
  if (e.button || e.target.closest('.blk:not(.m)')) return;
  stop();
  if (e.target.id === 'ruler') {
    seekTo(timeAt(e.clientX));
    return drag(e, (_d, ev) => seekTo(timeAt(ev.clientX)), () => {});
  }
  const add = e.ctrlKey || e.metaKey || e.shiftKey;
  if (add) single2multi(); else { multi.clear(); sel = null; }
  const keep = new Set(multi), box = $('marquee');
  const origin = () => $('tracks').getBoundingClientRect();
  const x0 = e.clientX - origin().left, y0 = e.clientY - origin().top;
  const move = (ev) => {
    const r = origin(), x = ev.clientX - r.left, y = ev.clientY - r.top;
    if (box.classList.contains('hidden') && Math.hypot(x - x0, y - y0) < 4) return;
    box.classList.remove('hidden');
    const l = Math.min(x, x0), t = Math.min(y, y0), rt = Math.max(x, x0), bt = Math.max(y, y0);
    Object.assign(box.style, { left: l + 'px', top: t + 'px', width: rt - l + 'px', height: bt - t + 'px' });
    multi.clear(); for (const o of keep) multi.add(o);
    for (const [id, list] of [['trVideo', P.cuts], ['trText', P.subs]]) [...$(id).children].forEach((node, i) => {
      const n = node.getBoundingClientRect();
      const hit = n.right - r.left > l && n.left - r.left < rt && n.bottom - r.top > t && n.top - r.top < bt;
      if (hit) multi.add(list[i]);
      node.classList.toggle('sel', multi.has(list[i]));
    });
    showSelBar();
  };
  const up = (ev) => {
    window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up);
    const moved = !box.classList.contains('hidden');
    box.classList.add('hidden');
    render();
    if (!moved) seekTo(timeAt(ev.clientX));
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
});
function showSelBar() {
  for (const o of [...multi]) if (!P.cuts.includes(o) && !P.subs.includes(o) && !(P.shapes || []).includes(o)) multi.delete(o);
  $('selBar').classList.toggle('hidden', !multi.size);
  $('selCount').textContent = _t("{0} selected", multi.size);
}

// ---------- preview ----------
function layout() {
  if (typeof paintSafe === 'function') paintSafe();
  const [w, h] = P.aspect.split(':').map(Number);
  const box = $('stage').getBoundingClientRect();
  const scale = Math.min(box.width / w, box.height / h);
  $('frame').style.width = w * scale + 'px'; $('frame').style.height = h * scale + 'px';
  player.style.objectFit = P.fit === 'blur' ? 'contain' : 'cover';
  const st = P.subStyle, cap = $('caption');
  cap.style.bottom = st.y + '%'; cap.style.color = st.color; cap.style.fontSize = st.size + 'cqmin';
  cap.style.left = 12 + (st.x || 0) + '%'; cap.style.right = 12 - (st.x || 0) + '%';
  cap.className = st.anim;
  capKey = null; // force a redraw: text in the old style must not linger
}
new ResizeObserver(() => { layout(); drawRuler(); }).observe($('stage'));

// last frame of the previous cut, used by the 3D transition preview
const lastFrame = document.createElement('canvas');
let lastFrameFor = -1;
function grab(cv, cut) {
  const fr = $('frame'), W = Math.max(2, Math.round(fr.clientWidth)), H = Math.max(2, Math.round(fr.clientHeight));
  if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
  const g = cv.getContext('2d'), vw = player.videoWidth, vh = player.videoHeight;
  g.fillStyle = '#000'; g.fillRect(0, 0, W, H);
  if (!vw) return;
  const k = (P.fit === 'blur' ? Math.min : Math.max)(W / vw, H / vh);
  const sc = cut?.scale || 1;
  g.save(); g.translate(W * (0.5 + (cut?.x || 0)), H * (0.5 + (cut?.y || 0))); g.scale(sc, sc); g.translate(-W / 2, -H / 2);
  g.beginPath(); g.rect(0, 0, W, H); g.clip();
  g.drawImage(player, (W - vw * k) / 2, (H - vh * k) / 2, vw * k, vh * k);
  g.restore();
}
const nowFrame = document.createElement('canvas');
function previewGl(at, cut) {
  const out = $('glfx'), d = cut ? Math.min(0.7, cutLen(cut) / 2) : 0;
  const active = playing && at?.i > 0 && cut.transition?.startsWith('gl:') && at.inside < d && lastFrameFor === at.i;
  out.classList.toggle('hidden', !active);
  if (!active) return;
  if (player.readyState >= 2 && !player.seeking) grab(nowFrame, cut); else { nowFrame.width = lastFrame.width; nowFrame.height = lastFrame.height; nowFrame.getContext('2d').drawImage(lastFrame, 0, 0); }
  try {
    const img = GLT.draw(cut.transition.slice(3), lastFrame, nowFrame, at.inside / d, lastFrame.width, lastFrame.height);
    out.width = img.width; out.height = img.height;
    out.getContext('2d').drawImage(img, 0, 0);
  } catch { out.classList.add('hidden'); }
}

// ---------- preview quality ----------
let PQ = 'ringan';
try { PQ = localStorage.getItem('pratinjau') || 'ringan'; } catch {}
$('pq').value = PQ;
const viewOf = (c) => (PQ !== 'ringan' && c.view?.[PQ]) || c.proxyUrl;
// dlId: from a download, done in the background without a waiting screen
async function ensureViews(force, dlId) {
  if (PQ === 'ringan') return;
  const need = P.clips.filter((c) => !c.image && (force || !c.view?.[PQ]));
  if (!need.length) return;
  const work = async () => {
    for (const c of need) {
      const { peaks, strip, view, ...plain } = c;
      c.view = { ...c.view, [PQ]: await call('preview:make', plain, PQ, dlId) };
    }
  };
  if (dlId) { try { await work(); } catch {} } else await busy(_t("Preparing preview…"), work);
  current = -1; player.dataset.url = ''; seekTo(pos);
}
$('pq').onchange = async () => {
  PQ = $('pq').value;
  try { localStorage.setItem('pratinjau', PQ); } catch {}
  await ensureViews();
  current = -1; player.dataset.url = ''; seekTo(pos);
};

function loadCut(i, inside) {
  if (playing && i === current + 1 && current >= 0 && player.readyState >= 2) { grab(lastFrame, P.cuts[current]); lastFrameFor = i; }
  const cut = P.cuts[i], c = clipOf(cut), at = cut.start + inside * (cut.speed || 1);
  current = i;
  player.volume = Math.min(1, P.origVolume / 100 * (cut.volume ?? 1));
  player.defaultPlaybackRate = player.playbackRate = cut.speed || 1;
  const url = viewOf(c);
  paintPrep();
  if (!url) { player.removeAttribute('src'); player.dataset.url = ''; return; }
  if (player.dataset.url !== url) {
    player.dataset.url = url; player.src = url;
    player.onloadedmetadata = () => { player.currentTime = at; if (playing) player.play().catch(() => {}); };
  } else { player.currentTime = at; if (playing) player.play().catch(() => {}); }
}
function movePlayhead() { $('playhead').style.left = X(pos) + 'px'; }
// auto camera: same formula as the export (core/render.js camRect)
function camRect(cam, sw, sh, W, H) {
  const k = Math.max(W / sw, H / sh) * (cam.z || 1), SW = sw * k, SH = sh * k;
  return { SW, SH, X: Math.max(0, Math.min(SW - W, cam.x * SW - W / 2)), Y: Math.max(0, Math.min(SH - H, cam.y * SH - H * 0.4)) };
}
function camStyle(cut) {
  const fr = $('frame'), Wp = fr.clientWidth, Hp = fr.clientHeight, vw = player.videoWidth, vh = player.videoHeight;
  const fit = cut?.fit || P.fit;
  if (!cut?.cam || cut.broll || fit === 'blur' || !vw) {
    if (player.style.position || player.style.objectFit !== (fit === 'blur' ? 'contain' : 'cover')) Object.assign(player.style, { position: '', width: '', height: '', left: '', top: '', transformOrigin: '', objectFit: fit === 'blur' ? 'contain' : 'cover' });
    return;
  }
  const r = camRect(cut.cam, vw, vh, Wp, Hp);
  Object.assign(player.style, { position: 'absolute', width: r.SW + 'px', height: r.SH + 'px', left: -r.X + 'px', top: -r.Y + 'px', objectFit: 'fill', transformOrigin: `${r.X + Wp / 2}px ${r.Y + Hp / 2}px` });
}
// two people at once: two crops from the same video, top and bottom
function splitFx(cut) {
  const cv = $('splitCv'), vw = player.videoWidth, vh = player.videoHeight;
  const on = !!(cut?.split && cut.people?.length > 1 && !cut.broll && isTall() && P.fit !== 'blur' && vw);
  cv.classList.toggle('hidden', !on);
  if (!on) return;
  const W = 540, [aw, ah] = P.aspect.split(':').map(Number), H = Math.round(W * ah / aw), half = H / 2;
  if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
  const g = cv.getContext('2d');
  if (player.readyState < 2) return;
  splitCams(cut.people, vw, vh, W, half).forEach((cam, i) => {
    const r = camRect(cam, vw, vh, W, half), k = vw / r.SW;
    g.drawImage(player, r.X * k, r.Y * k, W * k, half * k, 0, i * half, W, half);
  });
  g.fillStyle = '#fff'; g.fillRect(0, half - 1.5, W, 3);
  cv.style.filter = CSS_FILTER[cut.filter] || 'none';
}
player.addEventListener('seeked', () => splitFx(shownCut()));
// b-roll: another video on top, audio stays from the main cut
function brollFx(cut, at) {
  const b = $('broll'), bc = cut?.broll && P.clips.find((c) => c.id === cut.broll.clipId);
  if (!bc) { if (!b.classList.contains('hidden')) { b.classList.add('hidden'); b.pause(); } return; }
  if (b.dataset.url !== viewOf(bc)) { b.dataset.url = viewOf(bc); b.src = viewOf(bc); }
  const want = Math.min((bc.duration || 999) - 0.05, cut.broll.start + at.inside * (cut.speed || 1));
  if (b.readyState >= 1 && Math.abs(b.currentTime - want) > (playing ? 0.3 : 0.04)) b.currentTime = want;
  if (playing && b.paused) b.play().catch(() => {});
  if (!playing && !b.paused) b.pause();
  b.classList.remove('hidden');
}
// imitation of transitions/motion in the preview (the export is accurate)
function previewFx(t) {
  const at = cutAt(Math.min(t, videoLen() - 0.001));
  const cut = at ? P.cuts[at.i] : null;
  const shade = $('shade');
  let transform = '', opacity = 0;
  if (cut) {
    const k = Math.min(1, at.inside / cutLen(cut));
    if (cut.motion === 'zoomin') transform = `scale(${1 + 0.14 * k})`;
    if (cut.motion === 'zoomout') transform = `scale(${1.14 - 0.14 * k})`;
    const tr = at.i > 0 ? cut.transition : null;
    if (tr && tr !== 'none' && !tr.startsWith('gl:') && at.inside < 0.4 && playing) {
      const left = 1 - at.inside / 0.4;
      if (tr.startsWith('slide')) transform = tr === 'slideup' ? `translateY(${left * 100}%)` : `translateX(${(tr === 'slideleft' ? 1 : -1) * left * 100}%)`;
      else { opacity = left; shade.style.background = tr === 'fadewhite' ? '#fff' : '#000'; }
    }
  }
  camStyle(cut);
  brollFx(cut, at);
  splitFx(cut);
  player.style.filter = CSS_FILTER[cut?.filter] || 'none';
  player.style.transform = `${transform} translate(${(cut?.x || 0) * 100}%, ${(cut?.y || 0) * 100}%) scale(${cut?.scale || 1})`;
  shade.style.opacity = opacity;
  previewGl(at, cut);
  showXform(cut);
  showObjBox();
  showTxtBox();
}
let capKey = null;
function showTime(t) {
  if (typeof paintPbar === 'function') paintPbar(t);
  let s = P.useSubs ? P.subs.find((k) => t >= k.start && t < k.end) : null;
  const st = P.subStyle, cap = $('caption');
  drawKine(st.anim === 'dinamis' ? s : null, t);
  if (st.anim === 'dinamis') s = null;
  else if (s) s = { ...s, text: s.text.replace(/\*/g, '') };
  const words = s ? wordTimes(s) : [];
  const active = st.anim === 'word' || st.anim === 'reveal' ? Math.max(0, words.findIndex((w) => t < w.end)) : -1;
  const key = s ? `${s.start}|${s.text}|${active}|${JSON.stringify(st)}` : '';
  if (key !== capKey) {
    capKey = key;
    const spans = words.flatMap((w, i) => {
      const e = el('span', { textContent: w.text });
      if (st.anim === 'word' && i === active) e.style.color = st.highlight;
      if (st.anim === 'reveal' && i > active) e.style.visibility = 'hidden';
      return [e, ' '];
    });
    cap.replaceChildren(...(s ? [el('span', { className: 'line' }, ...spans)] : []));
    styleText(cap.firstChild, st);
  }
  previewFx(t);
  $('time').textContent = `${fmtF(t)} / ${fmtF(total())}`;
  movePlayhead();
}
function drawKine(s, t) {
  const cv = $('kine'), [w, h] = P.aspect.split(':').map(Number);
  const W = Math.round(540 * w / Math.min(w, h)), H = Math.round(540 * h / Math.min(w, h));
  if (cv.width !== W || cv.height !== H) { cv.width = W; cv.height = H; }
  const g = cv.getContext('2d');
  g.clearRect(0, 0, W, H);
  paintText(g, W, H, s, t);
}

const isTall = () => { const [w, h] = P.aspect.split(':').map(Number); return h > w; };
const styleAt = (s) => {
  const at = cutAt(Math.min((s.start + s.end) / 2, videoLen() - 0.001));
  return isTall() && at && P.cuts[at.i].split ? { ...P.subStyle, y: 44 } : P.subStyle;
};
const HOOK = 2.8;
const hookSub = () => ({ start: 0, end: HOOK, text: P.hook, variant: 'kotak', seed: 0 });
// text is shifted left-right for all text at once
function drawSub(g, W, H, s, t, idx = P.subs.indexOf(s)) {
  g.save(); g.translate(((P.subStyle.x || 0) / 100) * W, 0);
  Kinetik.draw(g, W, H, s, t, styleAt(s), idx);
  g.restore();
}
const drawShapes = (g, W, H, t) => { for (const sh of P.shapes || []) Bentuk.draw(g, W, H, sh, t); };
function paintText(g, W, H, s, t, shapes = true) {
  if (shapes) drawShapes(g, W, H, t);
  if (s) drawSub(g, W, H, s, t);
  if (P.hook && t < HOOK) Gaya.draw(g, W, H, hookSub(), t, { ...P.subStyle, highlight: P.subStyle.highlight || '#ffd21f', y: H > W ? 72 : 70, size: (P.subStyle.size || 5.8) * 0.85 }, 0);
}
// draw the text & shape layer for export: a frame identical to the previous one is just repeated
async function makeOverlay(subs, res, fps, withText = true) {
  await Kinetik.ready();
  const [w, h] = P.aspect.split(':').map(Number);
  const base = { '9:16': [1080, 1920], '16:9': [1920, 1080], '1:1': [1080, 1080], '4:5': [1080, 1350] }[P.aspect] || [1080 * w / h, 1080];
  const W = Math.round(base[0] * res / 1080 / 2) * 2, H = Math.round(base[1] * res / 1080 / 2) * 2;
  const cv = el('canvas', { width: W, height: H }), g = cv.getContext('2d', { willReadFrequently: true });
  await call('overlay:start', { W, H, fps });
  const sorted = withText ? [...subs].sort((a, b) => a.start - b.start) : [];
  const shapes = P.shapes || [];
  const end = Math.max(1, Math.round(total() * fps));
  let lastKey = null, repeat = 0, k = 0, drawn = 0;
  const flush = async () => { if (repeat) { await call('overlay:repeat', repeat); repeat = 0; } };
  for (let f = 0; f < end; f++) {
    if (cancelled) throw new Error('Dibatalkan');
    const t = f / fps;
    while (k < sorted.length && sorted[k].end <= t) k++;
    const s = sorted[k] && t >= sorted[k].start && t < sorted[k].end ? sorted[k] : null;
    const vis = shapes.filter((x) => t >= x.start && t < x.end);
    const hook = withText && P.hook && t < HOOK;
    let key = 'kosong';
    if (s || vis.length || hook) {
      const idx = s ? P.subs.indexOf(s) : -1;
      const subMoving = s && t - s.start < Kinetik.introTime(s, P.subStyle) && (!Kinetik.usePro(s, P.subStyle) || Gaya.busy(s, t, idx, P.subStyle));
      key = hook || subMoving || vis.some((x) => Bentuk.moving(x, t)) ? 'f' + f : `${idx}|${vis.map((x) => x.id).join(',')}`;
    }
    if (key === lastKey) { repeat++; continue; }
    await flush();
    lastKey = key;
    if (key === 'kosong') await call('overlay:raw', null, 1);
    else {
      g.clearRect(0, 0, W, H);
      drawShapes(g, W, H, t);
      if (s) drawSub(g, W, H, s, t);
      if (hook) Gaya.draw(g, W, H, hookSub(), t, { ...P.subStyle, highlight: P.subStyle.highlight || '#ffd21f', y: H > W ? 72 : 70, size: (P.subStyle.size || 5.8) * 0.85 }, 0);
      await call('overlay:raw', g.getImageData(0, 0, W, H).data, 1);
      if (++drawn % 15 === 0) setStatus(_t("Drawing text & shapes {0}%…", Math.round((f / end) * 100)), f / end, 'teks');
    }
  }
  await flush();
  setStatus(_t("Text & shapes done"), 1, 'teks');
  return call('overlay:done');
}

function styleText(node, st) {
  if (!node) return;
  Object.assign(node.style, {
    fontFamily: st.font, fontWeight: st.bold ? '700' : '400', textTransform: st.upper ? 'uppercase' : 'none',
    background: st.box ? st.boxColor : 'none', padding: st.box ? '0 .25em' : '0', boxDecorationBreak: 'clone',
    webkitTextStroke: st.box ? '0' : `${st.outline / 100 * 2}em ${st.outlineColor}`,
    textShadow: st.glow ? `0 0 .35em ${st.outlineColor}, 0 0 .7em ${st.outlineColor}` : 'none',
  });
}
function syncAudio() {
  const vo = $('voAudio'), mu = $('musicAudio');
  if (P.vo) {
    const t = pos - (P.vo.offset || 0), inside = t >= 0 && t < P.vo.duration;
    if (inside && Math.abs(vo.currentTime - t) > 0.25) vo.currentTime = t;
    if (inside && playing && vo.paused) vo.play().catch(() => {});
    if (!inside || !playing) vo.pause();
  }
  if (P.music) {
    mu.volume = P.musicVolume / 100;
    const t = mu.duration ? pos % mu.duration : 0;
    if (Math.abs(mu.currentTime - t) > 0.5) mu.currentTime = t;
    if (playing && mu.paused) mu.play().catch(() => {});
    if (!playing) mu.pause();
  }
}
function seekTo(t) {
  pos = Math.max(0, Math.min(t, total()));
  const at = cutAt(pos);
  if (at) loadCut(at.i, at.inside);
  else if (P.cuts.length) loadCut(P.cuts.length - 1, cutLen(P.cuts.at(-1)) - 0.03); // the last frame is held
  else { player.removeAttribute('src'); player.dataset.url = ''; player.load(); current = -1; }
  syncAudio(); showTime(pos);
}
let last = 0;
function stop() { playing = false; player.pause(); $('voAudio').pause(); $('musicAudio').pause(); $('btnPlay').replaceChildren(Ikon.el('play')); }
function play() {
  if (typeof sfxRefresh === 'function') sfxList = sfxEvents();
  if (!total()) return;
  if (pos >= total() - 0.05) pos = 0;
  playing = true; $('btnPlay').replaceChildren(Ikon.el('jeda'));
  seekTo(pos);
  last = performance.now();
  requestAnimationFrame(tick);
}
function tick(now) {
  if (!playing) return;
  const before = pos;
  const dt = Math.max(0, (now - last) / 1000); last = now;
  if (pos >= videoLen()) { player.pause(); pos += dt; }
  else if (player.readyState >= 2 && !player.seeking) {
    const cut = P.cuts[current];
    if (player.currentTime >= cut.end - 0.03 || player.ended) {
      pos = offsetOf(current + 1);
      if (current + 1 < P.cuts.length) loadCut(current + 1, 0);
    } else pos = offsetOf(current) + Math.max(0, player.currentTime - cut.start) / (cut.speed || 1);
  }
  if (pos >= total()) { pos = total(); showTime(pos); return stop(); }
  if (typeof sfxTick === 'function') sfxTick(before, pos);
  syncAudio(); showTime(pos);
  const sc = $('scroll'), x = X(pos);
  if (x > sc.scrollLeft + sc.clientWidth - 40 || x < sc.scrollLeft) sc.scrollLeft = x - 40;
  requestAnimationFrame(tick);
}
$('btnPlay').onclick = () => (playing ? stop() : play());
$('btnStart').onclick = () => { stop(); seekTo(0); $('scroll').scrollLeft = 0; };
$('btnEnd').onclick = () => { stop(); seekTo(total()); };
$('btnPrev').onclick = () => { stop(); seekTo(pos - 1 / 30); };
$('btnNext').onclick = () => { stop(); seekTo(pos + 1 / 30); };

// ---------- move & resize the video directly in the preview ----------
const shownCut = () => (current >= 0 ? P.cuts[current] : null);
function showXform(cut) {
  const box = $('xform'), on = !!cut && !playing && sel?.type === 'cut' && P.cuts[sel.i] === cut;
  box.classList.toggle('hidden', !on);
  if (!on) return;
  const s = cut.scale || 1, cx = 50 + (cut.x || 0) * 100, cy = 50 + (cut.y || 0) * 100, half = s * 50;
  const lim = (v) => Math.max(0, Math.min(100, v));
  Object.assign(box.style, { left: lim(cx - half) + '%', top: lim(cy - half) + '%', width: lim(cx + half) - lim(cx - half) + '%', height: lim(cy + half) - lim(cy - half) + '%' });
}
const r3 = (n) => Math.round(n * 1000) / 1000;
const setScale = (cut, v) => { cut.scale = r3(Math.max(0.2, Math.min(4, v))); };
function xfDone(before) { snapshot(before); $('guideX').classList.add('hidden'); $('guideY').classList.add('hidden'); render(); save(); showTime(pos); }
$('frame').addEventListener('pointerdown', (e) => {
  if (e.button || e.target.closest('#caption') || !shownCut()) return;
  stop();
  const i = current, cut = P.cuts[i], before = state(), r = $('frame').getBoundingClientRect();
  if (!(sel?.type === 'cut' && sel.i === i)) { select('cut', i); render(); }
  const handle = e.target.dataset.h !== undefined;
  const x0 = cut.x || 0, y0 = cut.y || 0, s0 = cut.scale || 1;
  const centre = () => [r.left + r.width * (0.5 + x0), r.top + r.height * (0.5 + y0)];
  const d0 = Math.hypot(e.clientX - centre()[0], e.clientY - centre()[1]) || 1;
  drag(e, (_d, ev) => {
    if (handle) setScale(cut, s0 * Math.hypot(ev.clientX - centre()[0], ev.clientY - centre()[1]) / d0);
    else {
      let x = x0 + (ev.clientX - e.clientX) / r.width, y = y0 + (ev.clientY - e.clientY) / r.height;
      // snaps to the center
      const snapX = Math.abs(x) < 0.02, snapY = Math.abs(y) < 0.015;
      cut.x = snapX ? 0 : r3(x); cut.y = snapY ? 0 : r3(y);
      $('guideX').classList.toggle('hidden', !snapX); $('guideY').classList.toggle('hidden', !snapY);
    }
    showTime(pos);
  }, (moved) => { if (moved) xfDone(before); else showTime(pos); });
});
let wheelBefore = null, wheelTimer = 0;
$('frame').addEventListener('wheel', (e) => {
  const cut = shownCut();
  if (!cut) return;
  e.preventDefault(); stop();
  if (!(sel?.type === 'cut' && sel.i === current)) { select('cut', current); render(); }
  if (!wheelBefore) wheelBefore = state();
  setScale(cut, (cut.scale || 1) * (e.deltaY < 0 ? 1.04 : 1 / 1.04));
  showTime(pos);
  clearTimeout(wheelTimer);
  wheelTimer = setTimeout(() => { xfDone(wheelBefore); wheelBefore = null; }, 350);
}, { passive: false });
const resetXf = () => {
  const cuts = pickedCuts();
  const list = cuts.length ? cuts : shownCut() ? [shownCut()] : [];
  if (list.length) changeCuts(() => { for (const c of list) { delete c.scale; delete c.x; delete c.y; } });
};
$('frame').ondblclick = (e) => { if (!e.target.closest('#caption')) resetXf(); };
$('btnXfReset').onclick = resetXf;
let scaleBefore = null;
$('edScale').oninput = () => {
  if (sel?.type !== 'cut') return;
  stop(); if (!scaleBefore) scaleBefore = state();
  if (current !== sel.i) seekTo(offsetOf(sel.i) + 0.01);
  setScale(P.cuts[sel.i], $('edScale').value / 100); $('edScaleVal').textContent = $('edScale').value + '%'; showTime(pos);
};
$('edScale').onchange = () => { if (scaleBefore) xfDone(scaleBefore); scaleBefore = null; };

// drag text in the preview to set its position
$('caption').onpointerdown = (e) => {
  const h = $('frame').clientHeight, w = $('frame').clientWidth, x0 = e.clientX, y0 = e.clientY, start = P.subStyle.y, sx = P.subStyle.x || 0;
  drag(e, (_d, ev) => {
    P.subStyle.y = Math.round(Math.max(3, Math.min(90, start + (y0 - ev.clientY) / h * 100)));
    P.subStyle.x = Math.round(Math.max(-45, Math.min(45, sx + (ev.clientX - x0) / w * 100)) * 2) / 2;
    $('stY').value = P.subStyle.y; $('stX').value = P.subStyle.x; layout();
  }, save);
};

// ---------- shapes & text directly in the preview ----------
const frameSize = () => { const f = $('frame'); return [f.clientWidth, f.clientHeight]; };
const shapeAtPos = () => (sel?.type === 'shape' ? P.shapes[sel.i] : null);
function showObjBox() {
  const o = shapeAtPos(), box = $('objBox');
  const on = !!o && !playing && pos >= o.start && pos < o.end;
  box.classList.toggle('hidden', !on);
  if (!on) return;
  const [W, H] = frameSize(), b = Bentuk.box(o, W, H);
  Object.assign(box.style, { left: b.cx - b.w / 2 + 'px', top: b.cy - b.h / 2 + 'px', width: b.w + 'px', height: b.h + 'px', transform: `rotate(${o.rot || 0}deg)` });
}
// click a shape in the preview: select it, then drag
function shapeHit(e) {
  const r = $('frame').getBoundingClientRect(), [W, H] = frameSize();
  const px = e.clientX - r.left, py = e.clientY - r.top;
  const list = P.shapes || [];
  for (let i = list.length - 1; i >= 0; i--) {
    const o = list[i];
    if (pos < o.start || pos >= o.end) continue;
    const b = Bentuk.box(o, W, H), a = (-(o.rot || 0) * Math.PI) / 180;
    const dx = px - b.cx, dy = py - b.cy, lx = dx * Math.cos(a) - dy * Math.sin(a), ly = dx * Math.sin(a) + dy * Math.cos(a);
    if (Math.abs(lx) <= Math.max(8, b.w / 2) && Math.abs(ly) <= Math.max(8, b.h / 2)) return i;
  }
  return -1;
}
let shapeBefore = null;
function shapeDone() { if (shapeBefore && shapeBefore !== state()) snapshot(shapeBefore); shapeBefore = null; $('guideX').classList.add('hidden'); $('guideY').classList.add('hidden'); render(); save(); showTime(pos); }
function moveShape(e, o) {
  const r = $('frame').getBoundingClientRect(), x0 = o.x, y0 = o.y;
  shapeBefore = state();
  drag(e, (_d, ev) => {
    let x = x0 + ((ev.clientX - e.clientX) / r.width) * 100, y = y0 + ((ev.clientY - e.clientY) / r.height) * 100;
    const snapX = Math.abs(x - 50) < 1.2, snapY = Math.abs(y - 50) < 1;
    o.x = snapX ? 50 : r2(x); o.y = snapY ? 50 : r2(y);
    $('guideX').classList.toggle('hidden', !snapX); $('guideY').classList.toggle('hidden', !snapY);
    showTime(pos); showShapeProps(o, true);
  }, (moved) => { if (moved) shapeDone(); else shapeBefore = null; });
}
$('frame').addEventListener('pointerdown', (e) => {
  if (e.button || e.target.closest('#caption, #txtBox, #objBox')) return;
  const i = shapeHit(e);
  if (i < 0) return;
  e.stopImmediatePropagation();
  stop();
  if (!(sel?.type === 'shape' && sel.i === i)) { select('shape', i); render(); showTime(pos); }
  moveShape(e, P.shapes[i]);
}, true);
$('objBox').addEventListener('pointerdown', (e) => {
  const o = shapeAtPos();
  if (e.button || !o) return;
  e.stopPropagation(); stop();
  const r = $('frame').getBoundingClientRect(), [W, H] = frameSize(), b = Bentuk.box(o, W, H);
  const cx = r.left + b.cx, cy = r.top + b.cy;
  if (e.target.dataset.r !== undefined) {
    shapeBefore = state();
    drag(e, (_d, ev) => {
      let deg = (Math.atan2(ev.clientY - cy, ev.clientX - cx) * 180) / Math.PI + 90;
      deg = ((deg + 540) % 360) - 180;
      for (const k of [-180, -90, 0, 90, 180]) if (Math.abs(deg - k) < 4) deg = k;
      o.rot = Math.round(deg); showTime(pos); showShapeProps(o, true);
    }, (moved) => (moved ? shapeDone() : (shapeBefore = null)));
    return;
  }
  if (e.target.dataset.h !== undefined) {
    shapeBefore = state();
    const w0 = o.w, h0 = o.h, a = (-(o.rot || 0) * Math.PI) / 180;
    drag(e, (_d, ev) => {
      const dx = ev.clientX - cx, dy = ev.clientY - cy;
      const lx = Math.abs(dx * Math.cos(a) - dy * Math.sin(a)), ly = Math.abs(dx * Math.sin(a) + dy * Math.cos(a));
      let w = ((lx * 2) / W) * 100, h = ((ly * 2) / W) * 100;
      if (o.lock || ev.shiftKey) { const k = Math.max(w / w0, h / h0); w = w0 * k; h = h0 * k; }
      o.w = r2(Math.max(0.5, Math.min(300, w))); o.h = r2(Math.max(0.3, Math.min(400, h)));
      showTime(pos); showShapeProps(o, true);
    }, (moved) => (moved ? shapeDone() : (shapeBefore = null)));
    return;
  }
  moveShape(e, o);
});
$('objBox').addEventListener('wheel', (e) => {
  const o = shapeAtPos();
  if (!o) return;
  e.preventDefault(); e.stopPropagation();
  if (!shapeBefore) shapeBefore = state();
  const k = e.deltaY < 0 ? 1.05 : 1 / 1.05;
  o.w = r2(Math.max(0.5, o.w * k)); o.h = r2(Math.max(0.3, o.h * k));
  showTime(pos); showShapeProps(o, true);
  clearTimeout(wheelTimer); wheelTimer = setTimeout(shapeDone, 350);
}, { passive: false });

// text box: drag to move ALL text, pull a corner / scroll to resize
const boundsCv = document.createElement('canvas');
function textBounds(s) {
  const [aw, ah] = P.aspect.split(':').map(Number);
  const W = Math.round(270 * aw / Math.min(aw, ah)), H = Math.round(270 * ah / Math.min(aw, ah));
  boundsCv.width = W; boundsCv.height = H;
  const g = boundsCv.getContext('2d', { willReadFrequently: true });
  // union of several moments (now, after the intro animation, middle) so the box stays stable
  const intro = Kinetik.introTime(s, P.subStyle);
  for (const t of [pos, Math.min(s.start + intro + 0.05, s.end - 0.12), (s.start + s.end) / 2]) drawSub(g, W, H, s, Math.max(s.start, Math.min(s.end - 0.02, t)));
  const d = g.getImageData(0, 0, W, H).data;
  let x0 = W, y0 = H, x1 = -1, y1 = -1;
  for (let y = 0; y < H; y += 2) for (let x = 0; x < W; x += 2) if (d[(y * W + x) * 4 + 3] > 24) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  return x1 < 0 ? null : { l: (x0 / W) * 100, t: (y0 / H) * 100, w: ((x1 - x0 + 2) / W) * 100, h: ((y1 - y0 + 2) / H) * 100 };
}
let txtDragging = false;
function showTxtBox() {
  const box = $('txtBox');
  const s = P.useSubs && P.subStyle.anim === 'dinamis' ? P.subs.find((k) => pos >= k.start && pos < k.end) : null;
  const b = s && !playing && sel?.type !== 'shape' ? textBounds(s) : null;
  box.classList.toggle('hidden', !b);
  if (!b) return;
  Object.assign(box.style, { left: b.l - 1 + '%', top: b.t - 1 + '%', width: b.w + 2 + '%', height: b.h + 2 + '%' });
}
const styleChanged = () => { $('stY').value = P.subStyle.y; $('stX').value = P.subStyle.x || 0; $('stSize').value = P.subStyle.size; showTime(pos); };
$('txtBox').addEventListener('pointerdown', (e) => {
  if (e.button) return;
  e.stopPropagation(); stop();
  const r = $('frame').getBoundingClientRect(), st = P.subStyle, x0 = st.x || 0, y0 = st.y ?? 25, s0 = st.size || 5.8;
  const br = $('txtBox').getBoundingClientRect(), cx = br.left + br.width / 2, cy = br.top + br.height / 2;
  const d0 = Math.hypot(e.clientX - cx, e.clientY - cy) || 1, handle = e.target.dataset.h !== undefined;
  $('txtBox').classList.add('on'); txtDragging = true;
  drag(e, (_d, ev) => {
    if (handle) st.size = Math.round(Math.max(2.5, Math.min(16, s0 * Math.hypot(ev.clientX - cx, ev.clientY - cy) / d0)) * 10) / 10;
    else {
      const x = x0 + ((ev.clientX - e.clientX) / r.width) * 100, snap = Math.abs(x) < 1.5;
      st.x = snap ? 0 : Math.round(Math.max(-45, Math.min(45, x)) * 2) / 2;
      st.y = Math.round(Math.max(3, Math.min(90, y0 - ((ev.clientY - e.clientY) / r.height) * 100)));
      $('guideX').classList.toggle('hidden', !snap);
    }
    styleChanged();
  }, () => { txtDragging = false; $('txtBox').classList.remove('on'); $('guideX').classList.add('hidden'); save(); showTime(pos); });
});
$('txtBox').addEventListener('wheel', (e) => {
  e.preventDefault(); e.stopPropagation();
  P.subStyle.size = Math.round(Math.max(2.5, Math.min(16, (P.subStyle.size || 5.8) * (e.deltaY < 0 ? 1.04 : 1 / 1.04))) * 10) / 10;
  styleChanged(); save();
}, { passive: false });
$('txtBox').ondblclick = (e) => { e.stopPropagation(); P.subStyle.x = 0; styleChanged(); save(); };

// ---------- panel ----------
function showTab(group, name) {
  const nav = document.querySelector(`nav[data-group="${group}"]`);
  for (const b of nav.children) {
    b.classList.toggle('on', b.dataset.tab === name);
    document.querySelector(`.page[data-page="${b.dataset.tab}"]`).classList.toggle('hidden', b.dataset.tab !== name);
  }
  if (name === 'trans') showTransitions();
}
for (const nav of document.querySelectorAll('nav.tabs')) for (const b of nav.children) b.onclick = () => showTab(nav.dataset.group, b.dataset.tab);

for (const [id, key] of [['edStart', 'start'], ['edEnd', 'end']]) {
  $(id).onchange = () => {
    if (sel?.type !== 'cut') return;
    const c = P.cuts[sel.i], v = Math.max(0, Math.min(+$(id).value, clipOf(c).duration));
    if (key === 'start' ? v <= c.end - 0.2 : v >= c.start + 0.2) changeCuts(() => { c[key] = v; });
    else render();
  };
}
$('subVariant').replaceChildren(el('option', { value: 'auto', textContent: _t("Follow main style") }), el('optgroup', { label: _t("Kinetic Pro") }, ...Gaya.LIST.map(([value, textContent]) => el('option', { value, textContent }))), el('optgroup', { label: _t("Dynamic Premium") }, ...Kinetik.LAYOUTS.map(([value, textContent]) => el('option', { value, textContent }))));
const editSub = (fn) => { if (sel?.type !== 'sub') return; stop(); snapshot(); fn(P.subs[sel.i]); refresh(); seekTo(Math.min(P.subs[sel.i].end - 0.05, P.subs[sel.i].start + Kinetik.introTime(P.subs[sel.i], P.subStyle))); };
$('subVariant').onchange = () => editSub((s) => { s.variant = $('subVariant').value; });
$('subCard').onchange = () => editSub((s) => { s.card = $('subCard').checked; });
$('btnShuffle').onclick = () => { stop(); snapshot(); const n = 1 + Math.floor(Math.random() * 5); for (const s of P.subs) { s.seed = (s.seed || 0) + n; s.variant = 'auto'; } refresh(); };
let textBefore = null;
$('subText').onfocus = () => { textBefore = state(); };
$('subText').oninput = () => { if (sel?.type === 'sub') { P.subs[sel.i].text = $('subText').value; render(); showTime(pos); save(); } };
$('subText').onchange = () => { if (textBefore) snapshot(textBefore); textBefore = null; };
$('btnAddSub').onclick = () => {
  stop(); snapshot();
  const s = { start: r2(pos), end: r2(pos + 2), text: _t("New text") };
  P.subs.push(s); P.subs.sort((a, b) => a.start - b.start);
  P.useSubs = true; $('useSubs').checked = true;
  select('sub', P.subs.indexOf(s)); render(); save(); showTime(pos + 0.001); $('subText').focus(); $('subText').select();
};
const ST_INPUTS = [['stFont', 'font'], ['stSize', 'size'], ['stY', 'y'], ['stX', 'x'], ['stColor', 'color'], ['stBox', 'box'], ['stBoxColor', 'boxColor'], ['stAnim', 'anim'], ['stHighlight', 'highlight'], ['stUpper', 'upper']];
function fillStyle() {
  for (const [id, key] of ST_INPUTS) $(id)[$(id).type === 'checkbox' ? 'checked' : 'value'] = P.subStyle[key] ?? (key === 'x' ? 0 : '');
  for (const b of $('templates').children) b.classList.toggle('on', b.dataset.id === P.subStyle.template);
  if (typeof showTemplates === 'function') { tplCat = (TPL_CATS.find(([, , ids]) => ids?.includes(P.subStyle.template)) || [tplCat])[0]; showTemplates(); }
}
for (const [id, key] of ST_INPUTS) {
  $(id).oninput = () => {
    P.subStyle[key] = $(id).type === 'checkbox' ? $(id).checked : key === 'size' || key === 'y' || key === 'x' ? +$(id).value : $(id).value;
    layout(); showTime(pos); save();
  };
}
// templates are grouped so there's no long scrolling
var TPL_CATS = [['kinetik', _t("Kinetic"), ['pro', 'dinamis', 'klinik']], ['sorot', _t("Word highlight"), ['sorot', 'muncul', 'hijau', 'kuning']],
  ['label', _t("Labels & boxes"), ['kotak', 'putih', 'merah']], ['polos', _t("Plain"), ['klasik', 'elegan', 'neon']], ['semua', _t("All"), null]];
var tplCat = 'kinetik';
function showTemplates() {
  const ids = TPL_CATS.find(([k]) => k === tplCat)[2];
  $('tplCats').replaceChildren(...TPL_CATS.map(([k, label]) => el('button', { textContent: label, className: k === tplCat ? 'on' : '', onclick: () => { tplCat = k; showTemplates(); } })));
  for (const b of $('templates').children) b.classList.toggle('hidden', !!ids && !ids.includes(b.dataset.id));
  $('proBox').classList.toggle('hidden', P.subStyle.preset !== 'pro' || !(tplCat === 'kinetik' || tplCat === 'semua'));
  for (const b of $('proGrid').children) b.classList.toggle('on', (P.subStyle.only || '') === b.dataset.id);
}
$('templates').replaceChildren(...TEMPLATES.map((t) => {
  const sample = el('b', { textContent: _t("Example") });
  if (t.id === 'dinamis') Object.assign(sample.style, { background: t.style.highlight, padding: '0 6px', font: '800 15px Montserrat' });
  else { styleText(sample, t.style); sample.style.color = t.style.anim === 'word' ? t.style.highlight : t.style.color; }
  const b = el('div', { className: 'tpl', onclick: () => {
    P.subStyle = { ...t.style, y: t.style.y ?? P.subStyle.y, x: P.subStyle.x || 0, template: t.id }; P.useSubs = true; $('useSubs').checked = true;
    fillStyle(); layout(); showTime(pos); save();
  } }, sample, el('small', { textContent: t.name }));
  b.dataset.id = t.id;
  return b;
}));

// 20 Kinetic Pro styles: Mix or a single style. The sample animates when hovered.
const PRO_SAMPLE = { start: 0, end: 2.4, text: _t("The secret to *SUCCESS* is simple"), seed: 3 };
function proTile(id, label) {
  const cv = el('canvas', { width: 216, height: 120 });
  const g = cv.getContext('2d');
  let raf = 0, t0 = 0;
  const paint = (t) => {
    g.clearRect(0, 0, 216, 120);
    const bg = g.createLinearGradient(0, 0, 0, 120); bg.addColorStop(0, '#3a3f58'); bg.addColorStop(1, '#1d2033');
    g.fillStyle = bg; g.fillRect(0, 0, 216, 120);
    const sub = { ...PRO_SAMPLE, variant: id || ['kotak', 'blur', 'stabilo', 'tembak'][Math.floor(t / 2.4) % 4] };
    Gaya.draw(g, 216, 120, sub, t % 2.4, { ...P.subStyle, only: undefined, y: 42, size: 15 }, 0);
  };
  const loop = (now) => { paint((now - t0) / 1000); raf = requestAnimationFrame(loop); };
  const b = el('button', {
    title: label,
    onclick: () => {
      stop(); snapshot();
      if (id) P.subStyle.only = id; else delete P.subStyle.only;
      delete P.subStyle.theme;
      for (const s of P.subs) if (s.variant && s.variant !== 'auto') s.variant = 'auto';
      refresh(); save(); showTemplates();
      const s = P.subs.find((k) => k.end > pos) || P.subs[0];
      if (s) seekTo(Math.max(pos, s.start + 0.6) < s.end ? Math.max(pos, s.start + 0.6) : s.start + 0.6);
    },
    onmouseenter: () => { t0 = performance.now(); cancelAnimationFrame(raf); raf = requestAnimationFrame(loop); },
    onmouseleave: () => { cancelAnimationFrame(raf); paint(1.6); },
  }, cv, el('small', { textContent: label }));
  b.dataset.id = id;
  Kinetik.ready().then(() => paint(1.6));
  return b;
}
$('proGrid').replaceChildren(proTile('', _t("Mix (alternating)")), ...Gaya.LIST.map(([id, label]) => proTile(id, label)));

for (const box of document.querySelectorAll('.chips[data-fx]')) {
  const key = box.dataset.fx;
  box.replaceChildren(...FX[key].map(([value, label]) => {
    const b = el('button', { textContent: label, onclick: () => {
      const all = $('fxAll').checked;
      const targets = all ? P.cuts : pickedCuts();
      if (!targets.length) return info(_t("Effects"), _t("Click a clip on the timeline first, or tick “Apply to all clips”."));
      const i = sel?.type === 'cut' ? sel.i : -1;
      changeCuts(() => { for (const c of targets) c[key] = value; });
    } });
    b.dataset.value = value;
    return b;
  }));
}
// ---------- transitions tab ----------
function sample(colors, letter) {
  const c = el('canvas', { width: 270, height: 480 }), g = c.getContext('2d');
  const grad = g.createLinearGradient(0, 0, 270, 480); grad.addColorStop(0, colors[0]); grad.addColorStop(1, colors[1]);
  g.fillStyle = grad; g.fillRect(0, 0, 270, 480);
  g.fillStyle = 'rgba(255,255,255,.18)';
  for (let y = 0; y < 480; y += 60) for (let x = (y / 60) % 2 * 30; x < 270; x += 60) g.fillRect(x, y, 30, 30);
  g.fillStyle = '#fff'; g.font = '800 150px Montserrat, Arial'; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(letter, 135, 240);
  return c;
}
const TR_A = sample(['#4338ca', '#1e1b4b'], 'A'), TR_B = sample(['#f59e0b', '#be123c'], 'B');
const BASIC = FX.transition.filter(([v]) => v !== 'none');
const GROUPS = [_t("Basic"), ...new Set(GL_TRANSITIONS.map((t) => t.group))];
const itemsOf = (g) => (g === 'Basic' ? BASIC : GL_TRANSITIONS.filter((t) => t.group === g).map((t) => ['gl:' + t.name, t.label]));
let trGroup = 'ClipAI Signature';
// draw a sample of one transition at progress p
function drawSample(g, value, p, W, H) {
  if (value.startsWith('gl:')) { g.drawImage(GLT.draw(value.slice(3), TR_A, TR_B, p, W, H), 0, 0); return; }
  g.globalAlpha = 1; g.drawImage(TR_A, 0, 0, W, H);
  if (value.startsWith('slide')) {
    const [dx, dy] = value === 'slideup' ? [0, 1] : [value === 'slideleft' ? 1 : -1, 0];
    g.drawImage(TR_B, dx * W * (1 - p), dy * H * (1 - p), W, H);
  } else if (value === 'dissolve') { g.globalAlpha = p; g.drawImage(TR_B, 0, 0, W, H); g.globalAlpha = 1; }
  else {
    if (p > 0.5) g.drawImage(TR_B, 0, 0, W, H);
    g.globalAlpha = 1 - Math.abs(p - 0.5) * 2; g.fillStyle = value === 'fadewhite' ? '#fff' : '#000'; g.fillRect(0, 0, W, H); g.globalAlpha = 1;
  }
}
function showTransitions() {
  $('trTabs').replaceChildren(...GROUPS.map((k) => el('button', { textContent: _t(k), className: k === trGroup ? 'on' : '', onclick: () => { trGroup = k; showTransitions(); } })));
  const current = pickedCuts()[0]?.transition || 'none';
  const tile = (value, label) => {
    label = _t(label);
    const cv = el('canvas', { width: 72, height: 112 });
    const b = el('button', { className: 'trTile' + (value === current ? ' on' : ''), title: label, onclick: () => applyTransition(value) }, cv, el('small', { textContent: label }));
    b.dataset.value = value;
    return b;
  };
  $('trGrid').replaceChildren(tile('none', _t("None")), ...itemsOf(trGroup).map(([v, l]) => tile(v, l)));
}
let trLast = 0;
function animateTiles(now) {
  requestAnimationFrame(animateTiles);
  const page = $('trGrid').parentElement;
  if (page.classList.contains('hidden') || playing || now - trLast < 66 || !$('busy').classList.contains('hidden')) return;
  trLast = now;
  const box = page.getBoundingClientRect(), p = Math.min(1, Math.max(0, (now % 1800 - 300) / 1100));
  for (const b of $('trGrid').children) {
    const r = b.getBoundingClientRect();
    if (r.bottom < box.top || r.top > box.bottom) continue; // only the visible ones
    const cv = b.firstChild, g = cv.getContext('2d');
    try { if (b.dataset.value === 'none') g.drawImage(TR_A, 0, 0, 72, 112); else drawSample(g, b.dataset.value, p, 72, 112); } catch { g.fillStyle = '#300'; g.fillRect(0, 0, 72, 112); }
  }
}
let trStop = 0;
function applyTransition(value) {
  if (P.cuts.length < 2) return info(_t("Transitions"), _t("Transitions go between clips, so the timeline needs at least 2 clips."));
  let targets = $('trAll').checked ? P.cuts.slice(1) : pickedCuts();
  if (!targets.length) { const at = cutAt(Math.min(pos, videoLen() - 0.001)); targets = [P.cuts[at ? at.i : 1]]; }
  if (targets.length === 1 && targets[0] === P.cuts[0]) targets = [P.cuts[1]];
  targets = targets.filter((c) => c !== P.cuts[0]);
  const first = P.cuts.indexOf(targets[0]);
  changeCuts(() => { for (const c of targets) c.transition = value; });
  for (const b of $('trGrid').children) b.classList.toggle('on', b.dataset.value === value);
  if (value === 'none') return;
  seekTo(Math.max(0, offsetOf(first) - 0.6)); play();
  clearTimeout(trStop);
  trStop = setTimeout(() => { if (playing) stop(); }, 1700);
}
$('edSpeed').onchange = () => {
  if (sel?.type !== 'cut') return;
  const i = sel.i;
  changeCuts(() => { P.cuts[i].speed = +$('edSpeed').value; });
};
$('edVolume').oninput = () => { $('edVolVal').textContent = $('edVolume').value + '%'; };
$('edVolume').onchange = () => {
  if (sel?.type !== 'cut') return;
  const i = sel.i;
  changeCuts(() => { P.cuts[i].volume = +$('edVolume').value / 100; });
};

for (const id of FIELDS) $(id).oninput = () => {
  P[id] = $(id).value; save();
  if (id === 'aspect') { P.subStyle.y = P.aspect === '9:16' || P.aspect === '4:5' ? (P.subStyle.template === 'pro' ? 36 : 25) : (P.subStyle.template === 'pro' ? 14 : 8); $('stY').value = P.subStyle.y; render(); }
  if (id === 'fit') layout();
  if (id === 'hook') showTime(pos);
  if (id === 'origVolume') { player.volume = P.origVolume / 100; $('origVal').textContent = P.origVolume + '%'; }
  if (id === 'musicVolume') { $('musicAudio').volume = P.musicVolume / 100; $('musVal').textContent = P.musicVolume + '%'; }
};
for (const id of CHECKS) $(id).onchange = () => { P[id] = $(id).checked; save(); showTime(pos); };

const EXPORT_DEFAULT = { res: '1080', fps: '30', quality: 'normal', format: 'mp4', codec: 'h264', burn: true, srt: false, gpu: true };
async function openSettings(startTab = 'ai') {
  stop();
  const s = await call('settings:get');
  const field = (label, input) => el('label', { className: 'slider' }, label, input);
  const keyInput = (has) => el('input', { type: 'password', placeholder: has ? _t("already saved — leave empty to keep it") : _t("paste your API key here") });
  const planner = el('select', {}, el('option', { value: 'dattio', textContent: 'DattioAI' }), el('option', { value: 'gemini', textContent: 'Gemini' }));
  planner.value = s.planner;
  const dKey = keyInput(s.hasDattio), gKey = keyInput(s.hasGemini);
  const base = el('input', { type: 'text', value: s.dattioBase });
  const dList = el('datalist', { id: 'dModels' }, ...['kimi-k2.8', 'glm-5.3', 'glm-5.2', 'deepseek-v4-pro', 'deepseek-v4-flash'].map((m) => el('option', { value: m })));
  const dModel = el('input', { type: 'text', value: s.dattioModel });
  dModel.setAttribute('list', 'dModels');
  const gList = el('datalist', { id: 'gModels' });
  const gModel = el('input', { type: 'text', value: s.model });
  gModel.setAttribute('list', 'gModels');
  const removeG = el('input', { type: 'checkbox' });
  const status = el('p', { className: 'small muted' });
  const values = () => ({ planner: planner.value, dattioKey: dKey.value, dattioBase: base.value, dattioModel: dModel.value,
    geminiKey: gKey.value, model: gModel.value, removeGemini: removeG.checked });
  const action = (text, fn) => el('button', { textContent: text, onclick: async () => {
    status.textContent = _t("One moment…");
    try {
      await call('settings:save', values());
      const res = await fn();
      if (res.ok) status.replaceChildren(Ikon.el('sukses', 16), ' ' + res.ok); else status.textContent = res;
    }
    catch (e) { status.textContent = e.message; }
  } });
  const test = action(_t("Test connection"), async () => {
    const r = await call('testDattio');
    return { ok: r.sees ? _t("Connected. This model can see images.") : _t("Connected, but this model can't see images. Try another model, use a Gemini key, or describe each footage.") };
  });
  const loadD = action(_t("Load model list"), async () => {
    const list = await call('models', 'dattio');
    dList.replaceChildren(...list.map((m) => el('option', { value: m })));
    return `${list.length} model: ${list.join(', ')}`;
  });
  const loadG = action(_t("Load Gemini models"), async () => {
    const list = await call('models', 'gemini');
    gList.replaceChildren(...list.map((m) => el('option', { value: m })));
    return _t("{0} Gemini models loaded. Clear the model field to see the options.", list.length);
  });
  const aiPane = el('div', {}, field(_t("AI that arranges the cuts"), planner),
    el('h3', { textContent: 'DattioAI' }), field(_t("API key"), dKey), field('Base URL', base), field('Model', dModel), dList,
    el('div', { className: 'row' }, test, loadD, el('button', { textContent: _t("Open account"), onclick: () => call('openKeyPage', 'dattio') })),
    el('h3', { textContent: _t("Gemini (optional: watches footage & listens to audio)") }), field(_t("API key"), gKey), field('Model', gModel), gList,
    el('div', { className: 'row' }, loadG, el('button', { textContent: _t("Get an API key"), onclick: () => call('openKeyPage', 'gemini') })),
    el('label', { className: 'check' }, removeG, _t("Remove the saved Gemini key")),
    status,
    el('p', { className: 'small muted', textContent: _t("Frames, transcripts, and prompts are sent to the provider you use. Don't use it for footage containing patients or confidential data.") }));
  // other tabs are filled when opened
  const speedPane = async () => {
    const pane = el('div', {}, el('h3', { textContent: _t("Speed Pack (NVIDIA graphics card)") }));
    const st = await call('gpu:status').catch(() => ({}));
    if (st.installed) pane.append(el('p', { textContent: _t("Active: {0} ({1}).", st.installed.gpu, st.installed.asset) }),
      el('button', { textContent: _t("Remove Speed Pack"), onclick: async (e) => { await call('gpu:remove'); e.target.textContent = _t("Removed"); e.target.disabled = true; showGpuBox?.(); } }));
    else if (st.card) pane.append(el('p', { textContent: _t("Detected {0} (driver {1}). Install it to make speech recognition 5-15x faster. One-time download, 300-700 MB.", st.card.name, st.card.driver) }),
      el('button', { className: 'primary', textContent: _t("Install Speed Pack"), onclick: () => closeSettingsThen(installGpu) }));
    else pane.append(el('p', { className: 'muted', textContent: _t("No NVIDIA graphics card detected. ClipAI still speeds things up by splitting the audio across several processor cores.") }));
    pane.append(el('h3', { textContent: 'Tips' }), el('p', { className: 'small muted', textContent: _t("Long videos: choose \"Fast\" accuracy in the Clips tab. Transcripts are saved, so re-analyzing the same video reuses the previous result.") }));
    return pane;
  };
  const storePane = () => {
    const clear = el('button', { className: 'danger', textContent: _t("Clear cache & start an empty project") });
    let armed = false;
    clear.onclick = async () => {
      if (!armed) { armed = true; clear.textContent = _t("Sure? Click again to delete"); return; }
      await call('cache:clear');
      P = empty(); sel = null; pos = 0; clearHistory(); fill(); seekTo(0); save();
      clear.textContent = _t("Cache cleared"); clear.disabled = true;
    };
    return el('div', {}, el('h3', { textContent: 'Cache' }), el('p', { className: 'small muted', textContent: _t("The cache holds previews, transcripts, and analysis results. Clearing it frees disk space, but videos will need to be processed again. Your original video files and My Projects are not deleted.") }), clear);
  };
  const aboutPane = async () => {
    const ver = await call('app:version').catch(() => '');
    const upd = el('button', { textContent: _t("Update yt-dlp now") });
    const note = el('p', { className: 'small muted' });
    upd.onclick = async () => { upd.disabled = true; note.textContent = _t("Checking…"); try { note.textContent = await call('yt:update'); } catch (e) { note.textContent = e.message; } upd.disabled = false; };
    return el('div', {}, el('h3', { textContent: `ClipAI ${ver}` }), el('p', { className: 'small muted', textContent: _t("A free, open-source video editor by PT Arimbi Technology Indonesia.") }),
      el('div', { className: 'row' }, upd), note, ...(typeof creditList === 'function' ? [creditList()] : []));
  };
  const langPane = () => {
    const cur = I18N.getLang();
    const sel = el('select', {}, ...Object.entries(I18N.LANGS).map(([k, n]) => el('option', { value: k, textContent: n, selected: k === cur })));
    const go = el('button', { className: 'primary', textContent: _t("Apply & restart"), disabled: true });
    sel.onchange = () => { go.disabled = sel.value === cur; };
    go.onclick = async () => { go.disabled = true; go.textContent = _t("Restarting…"); await call('lang:set', sel.value); };
    return el('div', {}, el('h3', { textContent: _t("Language") }), el('label', { className: 'slider' }, _t("App language"), sel),
      el('p', { className: 'small muted', textContent: _t("ClipAI will restart so all text uses the new language. Your projects stay safe.") }), el('div', { className: 'row' }, go),
      el('p', { className: 'small muted', textContent: _t("The video language for transcripts is chosen separately in the Clips tab (Auto detect recognizes many languages).") }));
  };
  const TABS = [['ai', 'AI', 'ai', () => aiPane], ['bahasa', _t("Language"), 'teks', langPane], ['unduhan', _t("Downloads"), 'unduh', downloadsPane], ['kecepatan', _t("Speed"), 'otomatis', speedPane], ['penyimpanan', _t("Storage"), 'folder', storePane], ['tentang', _t("About"), 'sukses', aboutPane]];
  const content = el('div', { className: 'setPane' });
  const nav = el('nav', { className: 'setNav' });
  const open = async (key) => {
    for (const b of nav.children) b.classList.toggle('on', b.dataset.k === key);
    const [, , , make] = TABS.find((t) => t[0] === key);
    content.replaceChildren(el('p', { className: 'muted', textContent: _t("Loading…") }));
    content.replaceChildren(await make());
  };
  nav.append(...TABS.map(([k, label, icon]) => { const b = el('button', { onclick: () => open(k) }, Ikon.el(icon, 18), el('span', { textContent: label })); b.dataset.k = k; return b; }));
  const body = [el('div', { className: 'setWrap' }, nav, content)];
  open(startTab);
  const choice = await modal(_t("Settings"), body, [[_t("Cancel"), null], [_t("Save"), 'save', 'primary']]);
  try {
    if (choice === 'save') await call('settings:save', values());
  } catch (e) { info(_t("Failed"), e.message); }
}
$('btnSettings').onclick = () => openSettings();
// ---------- brand template ----------
const brandOf = () => ({ logo: P.logo, outro: P.outro, subStyle: P.subStyle, pack: P.pack, audioPolish: P.audioPolish, exportOptions: P.exportOptions });
const useBrand = (b) => { if (!b) return false; Object.assign(P, structuredClone(b)); fill(); refresh(); return true; };
$('btnBrandSave').onclick = async () => { await call('brand:save', brandOf()); info(_t("Brand template"), _t("Saved. New projects will automatically use this logo, text style, edit style, and export settings.")); };
$('btnBrandUse').onclick = async () => { snapshot(); if (!useBrand(await call('brand:get'))) info(_t("Brand template"), _t("No template yet. Set up your logo & style first, then click Save template.")); };

$('btnNew').onclick = async () => {
  stop();
  if (!(await ask(_t("New project?"), _t("The footage list and timeline will be cleared. Original files are not deleted."), _t("Clear")))) return;
  await flushSave();
  P = empty(); sel = null; pos = 0; clearHistory(); fill(); seekTo(0); showTitle();
  useBrand(await call('brand:get'));
  save();
};

function fill() {
  if (typeof fillFitur === 'function') { fillFitur(); sfxRefresh(); }
  for (const id of FIELDS) $(id).value = P[id];
  for (const id of CHECKS) $(id).checked = P[id];
  P.subStyle = { ...STYLE, ...P.subStyle };
  fillStyle();
  showLogo();
  setZoom(+$('zoom').value);
}

// the cache can disappear: prepare again, drop footage whose file no longer exists
async function hydrate() {
  if (!(P.clips.length || P.vo || P.music)) return;
  await busy(_t("Opening project…"), async () => {
    const lost = [];
    for (const c of [...P.clips]) {
      try { Object.assign(c, await call('import', c.path, 'video')); }
      catch { lost.push(c.name); P.clips = P.clips.filter((x) => x !== c); P.cuts = P.cuts.filter((k) => k.clipId !== c.id); }
    }
    for (const k of ['vo', 'music']) if (P[k]) { try { Object.assign(P[k], await call('import', P[k].path, 'audio')); } catch { lost.push(P[k].name); P[k] = null; } }
    if (lost.length) await info(_t("File not found"), lost);
  });
  for (const c of P.clips) delete c.view;
  P.shapes ||= [];
  await ensureViews(true);
}

(async () => {
  history_buttons();
  // wait until klip.js has loaded
  if (document.readyState !== 'complete') await new Promise((r) => addEventListener('load', r, { once: true }));
  const saved = await call('project:load');
  if (saved) P = { ...empty(), ...saved };
  RES = await call('hasil:get');
  await hydrate();
  await Kinetik.ready();
  fill(); seekTo(0); fitZoom(); requestAnimationFrame(animateTiles);
  const st = await call('settings:get');
  podSources(); showTitle();
  if (!st.hasDattio && !st.hasGemini) openSettings();
})();
