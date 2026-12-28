// Long video -> Clip Results -> My Projects, Transcript tab + themes, and camera fixes.
let RES = null; // last analysis result: {clip, model, picks, opt, brolls, list}
const POD = { podFillers: true, podCamera: true, podSpeaker: true, podSplit: true, podBroll: false, podAll: false };
for (const [id, v] of Object.entries(POD)) $(id).checked = v;
$('podAll').onchange = () => { $('podCount').disabled = $('podAll').checked; };
const newId = () => 'p' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
const plain = (t) => String(t || '').replace(/\*/g, '');
const join = (dir, name) => `${dir}${dir.includes('\\') ? '\\' : '/'}${name}`;
const fileName = (t) => String(t).replace(/[^\p{L}\p{N} ._-]/gu, '').trim().slice(0, 70) || 'klip';
const btn = (label, onclick, cls = '', icon) => el('button', { className: cls, onclick }, ...(icon ? [Ikon.el(icon, 16)] : []), el('span', { textContent: label }));
const showView = (id) => { stop(); for (const v of ['viewHasil', 'viewProyek']) $(v).classList.toggle('hidden', v !== id); };

function podSources() {
  const keep = $('podClip').value, vids = P.clips.filter((c) => !c.image && c.hasAudio).sort((a, b) => b.duration - a.duration);
  $('podClip').replaceChildren(...vids.map((c) => el('option', { value: c.id, textContent: `${c.name} (${fmt(c.duration)})` })));
  if (vids.some((c) => c.id === keep)) $('podClip').value = keep;
  $('btnHasil').classList.toggle('hidden', !RES?.picks?.length);
  if (RES?.picks?.length) $('btnHasil').textContent = _t("View clip results ({0})", RES.picks.length);
}

// ---------- stage 1: analysis ----------
$('btnPod').onclick = () => {
  const clip = P.clips.find((c) => c.id === $('podClip').value);
  if (!clip) return info(_t("Auto clips"), _t("First import the podcast or talk video in the Media tab."));
  let min = Math.round(+$('podMin').value) || 30, max = Math.round(+$('podMax').value) || 60;
  min = Math.max(8, Math.min(min, 600)); max = Math.max(min + 5, Math.min(max, 900));
  $('podMin').value = min; $('podMax').value = max;
  return busy(_t("Starting…"), async () => {
    const brolls = $('podBroll').checked ? P.clips.filter((c) => c.id !== clip.id) : [];
    const source = slim().find((c) => c.id === clip.id);
    const res = await call('podcast:analyze', { clip: source, model: $('podModel').value, lang: $('podLang').value, mode: $('podMode').value, jenis: $('podJenis').value, all: $('podAll').checked, count: Math.max(1, Math.min(50, +$('podCount').value || 5)), min, max,
      brief: $('podBrief').value.trim(), brolls: brolls.map(({ id, name, note, duration }) => ({ id, name, note, duration })) });
    RES = { clip: source, brolls: brolls.map(({ peaks, strip, ...c }) => c), model: $('podModel').value, lang: $('podLang').value, list: res.list, sentences: res.sentences,
      picks: res.picks.map((p) => ({ ...p, on: true })), timing: res.timing };
    await call('hasil:put', RES);
    podSources(); showResults();
    if (res.warning) info(_t("Notes"), res.warning);
  });
};
$('btnHasil').onclick = () => showResults();

// ---------- Clip Results page ----------
const podOpt = () => ({ fillers: $('podFillers').checked, camera: $('podCamera').checked, speaker: $('podSpeaker').checked, split: $('podSplit').checked, speakers: +$('podPeople').value });
const lengthOf = (p) => Math.round(p.e - p.s);

function showResults() {
  if (!RES?.picks?.length) return;
  showView('viewHasil');
  const chosen = RES.picks.filter((p) => p.on).length;
  const tm = RES.timing, took = (s) => (s >= 60 ? _t("{0} min", Math.round(s / 60)) : _t("{0} sec", s));
  const timing = tm ? _t(" Listening: {0}, picking clips: {1} ({2}).", tm.engine === 'cache' ? _t("reused previous result") : `${took(tm.listen)} (${tm.engine === 'GPU' ? _t("graphics card") : _t("processor")})`, took(tm.choose), tm.mode === 'ai' ? _t("online AI") : 'offline') : '';
  $('hasilInfo').textContent = _t("{0} clips from {1}, sorted by highest score. Tick the ones you want to turn into projects.{2}", RES.picks.length, RES.clip.name, timing);
  $('btnMake').querySelector('span').textContent = _t("Make projects ({0})", chosen);
  $('btnMake').disabled = !chosen;
  $('hasilGrid').replaceChildren(...RES.picks.map((p, i) => {
    const box = el('input', { type: 'checkbox', checked: p.on });
    box.onchange = () => { p.on = box.checked; call('hasil:put', RES); showResults(); };
    const num = (key) => {
      const n = el('input', { type: 'number', step: '0.5', min: '0', value: p[key].toFixed(1) });
      n.onchange = () => {
        const v = Math.max(0, Math.min(RES.clip.duration, +n.value));
        if (key === 's' ? v < p.e - 3 : v > p.s + 3) p[key] = v;
        call('hasil:put', RES); showResults();
      };
      return n;
    };
    return el('article', { className: 'kartu' + (p.on ? ' on' : '') },
      el('div', { className: 'gambar', onclick: () => watch(p) }, el('img', { src: p.thumb, alt: '' }),
        el('span', { className: 'nilai' }, Ikon.el('nilai', 14), ` ${p.score}/10`), el('span', { className: 'lama', textContent: fmt(lengthOf(p)) })),
      el('label', { className: 'check judul' }, box, el('b', { textContent: p.title })),
      el('div', { className: 'hook', textContent: '“' + plain(p.hook) + '”' }),
      el('div', { className: 'muted small', textContent: p.why }),
      el('div', { className: 'waktu' }, el('span', { textContent: _t("From") }), num('s'), el('span', { textContent: _t("to") }), num('e'), el('span', { textContent: _t("sec") })),
      el('div', { className: 'row' }, btn(_t("Watch"), () => watch(p), '', 'play'), btn(_t("Discard"), () => { RES.picks.splice(i, 1); call('hasil:put', RES); podSources(); if (RES.picks.length) showResults(); else showView(null); }, '', 'hapus')));
  }));
}

// watch the original part of the source video
async function watch(p) {
  const v = el('video', { src: RES.clip.proxyUrl, controls: true, autoplay: true, className: 'tonton' });
  v.onloadedmetadata = () => { v.currentTime = p.s; };
  v.ontimeupdate = () => { if (v.currentTime >= p.e) v.pause(); };
  const words = el('p', { className: 'small muted isi', textContent: RES.list.filter((x) => x.e > p.s && x.s < p.e).map((x) => x.text).join(' ') });
  await modal(p.title, [v, words], [[_t("Close"), true, 'primary']]);
  v.pause(); v.removeAttribute('src'); v.load();
}

$('btnHasilClose').onclick = () => showView(null);
$('btnAllPick').onclick = () => { const all = RES.picks.every((p) => p.on); for (const p of RES.picks) p.on = !all; call('hasil:put', RES); showResults(); };

// ---------- stage 2: make projects ----------
$('btnMake').onclick = () => busy(_t("Preparing projects…"), async () => {
  const chosen = RES.picks.filter((p) => p.on);
  if (!chosen.length) return;
  // times moved by the user: title and caption stay
  const res = await call('podcast:build', { clip: RES.clip, model: RES.model, lang: RES.lang || 'auto', picks: chosen.map(({ thumb, on, ...p }) => p), brolls: RES.brolls.map(({ id, name, note, duration }) => ({ id, name, note, duration })), opt: podOpt() });
  const brand = (await call('brand:get')) || {};
  const pro = TEMPLATES.find((t) => t.id === 'pro');
  const theme = TEMA.find((t) => t.id === $('podTema').value) || TEMA[0];
  const media = [RES.clip, ...RES.brolls];
  let first = null;
  for (const [i, p] of res.picks.entries()) {
    const used = new Set(p.cuts.flatMap((c) => [c.clipId, c.broll?.clipId]));
    const data = { ...empty(), ...structuredClone(brand), clips: media.filter((c) => used.has(c.id)), cuts: p.cuts, subs: p.subs, hook: p.hook, title: p.title,
      nextId: P.nextId, aspect: '9:16', fit: 'crop', useSubs: true, explanation: `${p.title}: ${p.why}` };
    data.subStyle = { ...STYLE, ...pro.style, template: 'pro', y: 36, theme: theme.id, highlight: theme.highlight };
    const rec = { id: newId(), name: p.title, created: Date.now() - i, score: p.score, length: p.length, people: p.people, source: RES.clip.name,
      caption: p.caption, hashtags: p.hashtags, thumb: chosen[i].thumb, data };
    await call('proj:put', rec);
    first ||= rec.id;
  }
  if (res.warning) await info(_t("Notes"), res.warning);
  await showProjects();
});

// ---------- My Projects page ----------
const picked = new Set();
async function showProjects() {
  showView('viewProyek');
  const list = await call('proj:list');
  for (const id of [...picked]) if (!list.some((r) => r.id === id)) picked.delete(id);
  $('proyekInfo').textContent = list.length ? _t("{0} projects. {1}", list.length, picked.size ? picked.size + _t(" selected.") : _t("Tick to export or change the theme in bulk.")) : _t("No projects yet. Create some from the Clips tab.");
  $('btnProjExport').disabled = $('btnProjTema').disabled = $('btnProjDel').disabled = !picked.size;
  $('proyekGrid').replaceChildren(...list.map((r) => {
    const box = el('input', { type: 'checkbox', checked: picked.has(r.id) });
    box.onchange = () => { if (box.checked) picked.add(r.id); else picked.delete(r.id); showProjects(); };
    const name = el('input', { type: 'text', value: r.name, className: 'nama' });
    name.onchange = async () => {
      const rec = await call('proj:get', r.id);
      rec.name = name.value.trim() || rec.name; rec.data.title = rec.name;
      await call('proj:put', rec);
      if (P.projectId === r.id) { P.title = rec.name; save(); showTitle(); }
    };
    return el('article', { className: 'kartu' + (picked.has(r.id) ? ' on' : '') + (P.projectId === r.id ? _t(" now") : '') },
      el('div', { className: 'gambar', onclick: () => openProject(r.id) }, ...(r.thumb ? [el('img', { src: r.thumb, alt: '' })] : []),
        el('span', { className: 'nilai' }, Ikon.el('nilai', 14), ` ${r.score ?? '-'}/10`), el('span', { className: 'lama', textContent: fmt(r.length || 0) })),
      el('div', { className: 'row judul' }, box, name),
      el('div', { className: 'muted small', textContent: `${r.source || ''}${P.projectId === r.id ? _t(" · open now") : ''}` }),
      el('div', { className: 'row' }, btn('Edit', () => openProject(r.id), 'primary'),
        btn(_t("Copy caption"), async () => { await navigator.clipboard.writeText(`${r.caption || ''}\n${(r.hashtags || []).join(' ')}`.trim()); info(_t("Copied"), _t("Caption and hashtags copied.")); })));
  }));
}
const showTitle = () => { $('projTitle').textContent = P.projectId ? P.title : (P.title || _t("Untitled project")); };

// save the open project, then open another
async function openProject(id, quiet) {
  const rec = await call('proj:get', id);
  if (!rec) return showProjects();
  await flushSave();
  P = { ...empty(), ...structuredClone(rec.data), projectId: rec.id };
  sel = null; multi.clear(); pos = 0; clearHistory();
  if (!quiet) showView(null);
  await hydrate();
  fill(); seekTo(0); fitZoom(); save(); showTitle();
  if (!quiet) showTab('r', 'script');
}
$('btnProyek').onclick = () => showProjects();
$('btnProyekClose').onclick = () => showView(null);
$('btnProjAll').onclick = async () => { const list = await call('proj:list'); const all = list.every((r) => picked.has(r.id)); picked.clear(); if (!all) for (const r of list) picked.add(r.id); showProjects(); };
$('btnProjDel').onclick = async () => {
  if (!(await ask(_t("Delete project?"), _t("{0} projects will be deleted. The original videos are not deleted.", picked.size), _t("Delete")))) return;
  for (const id of picked) { await call('proj:delete', id); if (P.projectId === id) { delete P.projectId; save(); showTitle(); } }
  picked.clear(); showProjects();
};
$('btnProjTema').onclick = async () => {
  const s = el('select', {}, ...TEMA.map((t) => el('option', { value: t.id, textContent: t.name })));
  if (!(await modal(_t("Change text theme"), [el('p', { textContent: _t("Applied to {0} projects.", picked.size) }), s], [[_t("Cancel"), false], [_t("Apply"), true, 'primary']]))) return;
  const theme = TEMA.find((t) => t.id === s.value);
  for (const id of picked) {
    if (P.projectId === id) { applyTheme(theme.id); await flushSave(); continue; }
    const rec = await call('proj:get', id);
    applyThemeTo(rec.data, theme);
    await call('proj:put', rec);
  }
  showProjects();
};
$('btnProjExport').onclick = async () => {
  const dir = await call('pickDir');
  if (!dir) return;
  const back = P.projectId, keep = structuredClone(P);
  const ids = (await call('proj:list')).filter((r) => picked.has(r.id)).map((r) => r.id);
  cancelled = false;
  showView(null);
  const done = [];
  try {
    for (const [i, id] of ids.entries()) {
      if (cancelled) break;
      const rec = await call('proj:get', id);
      await openProject(id, true);
      const name = `${String(i + 1).padStart(2, '0')} ${fileName(rec.name)}`;
      const ok = await busy(_t("Export {0}/{1}: {2}", i + 1, ids.length, rec.name), async () => {
        const out = await runExport({ ...EXPORT_DEFAULT, ...P.exportOptions }, join(dir, name + '.mp4'));
        await call('writeText', join(dir, name + '.txt'), `${rec.name}\n\n${rec.caption || ''}\n${(rec.hashtags || []).join(' ')}\n`);
        return out;
      });
      if (!ok) break;
      done.push(ok);
    }
  } finally {
    if (back) await openProject(back, true);
    else { await flushSave(); P = keep; delete P.projectId; clearHistory(); await hydrate(); fill(); seekTo(0); save(); showTitle(); }
  }
  if (done.length && await ask(_t("Export complete"), _t("{0} videos saved to {1}", done.length, dir), _t("Open folder"), 'sukses')) call('reveal', done[0]);
};

// ---------- Transcript tab + themes ----------
function applyThemeTo(data, theme) {
  data.subStyle = { ...data.subStyle, anim: 'dinamis', preset: 'pro', template: 'pro', theme: theme.id, highlight: theme.highlight };
  delete data.subStyle.only;
  delete data.subStyle.only;
  for (const s of data.subs) s.variant = 'auto';
  data.useSubs = true;
}
function applyTheme(id) {
  const theme = TEMA.find((t) => t.id === id);
  stop(); snapshot();
  applyThemeTo(P, theme);
  if (P.aspect === '9:16' || P.aspect === '4:5') P.subStyle.y = 36;
  fill(); refresh(); showScript();
  const s = P.subs.find((x) => x.start >= pos) || P.subs[0];
  if (s) seekTo(s.start + Math.min(0.9, (s.end - s.start) * 0.8));
}
// word count changed: each word's time is re-split by word length
function retime(s) {
  const words = plain(s.text).split(/\s+/).filter(Boolean);
  if (!s.words || s.words.length === words.length) return;
  const dur = s.wd || s.end - s.start, total = words.reduce((a, w) => a + w.length + 1, 0);
  let at = 0;
  s.words = words.map((w) => { const row = { s: +(at / total * dur * 0.85).toFixed(3) }; at += w.length + 1; return row; });
}
let scriptKey = '';
function showScript() {
  for (const b of $('temaList').children) b.classList.toggle('on', b.dataset.id === P.subStyle.theme);
  const key = P.subs.map((s) => `${s.start}:${s.text}`).join('|');
  // don't rebuild while the user is typing here
  if (key === scriptKey || $('scriptList').contains(document.activeElement)) return;
  scriptKey = key;
  $('scriptEmpty').classList.toggle('hidden', !!P.subs.length);
  $('scriptList').replaceChildren(...P.subs.map((s) => {
    const input = el('textarea', { rows: 1, value: s.text });
    let before = null;
    input.onfocus = () => { before = state(); stop(); seekTo(s.start + Math.min(0.9, (s.end - s.start) * 0.8)); };
    input.oninput = () => { s.text = input.value.replace(/\n/g, ' '); retime(s); render(); showTime(pos); save(); };
    input.onblur = () => { if (before && before !== state()) snapshot(before); before = null; scriptKey = P.subs.map((x) => `${x.start}:${x.text}`).join('|'); };
    return el('div', { className: 'baris' }, el('button', { className: 'ghost', textContent: fmt(s.start), title: _t("Jump here"), onclick: () => { stop(); seekTo(s.start + 0.05); } }), input);
  }));
}
$('temaList').replaceChildren(...TEMA.map((t) => {
  const dot = el('i'); dot.style.background = t.highlight;
  const b = el('button', { onclick: () => applyTheme(t.id) }, dot, el('span', { textContent: t.name }));
  b.dataset.id = t.id;
  return b;
}));
$('podTema').replaceChildren(...TEMA.map((t) => el('option', { value: t.id, textContent: t.name })));
$('podTema').value = 'podcast';
// the text theme follows the clip type (can still be changed)
const JENIS_TEMA = { otomatis: 'podcast', komedi: 'energik', motivasi: 'elegan', edukasi: 'edukasi', cerita: 'cerita', panas: 'podcast', emosional: 'cerita', fakta: 'neon', bisnis: 'bersih' };
$('podJenis').onchange = () => { $('podTema').value = JENIS_TEMA[$('podJenis').value] || 'podcast'; };

// ---------- camera fixes ----------
const CAM_MODES = (cut) => [...(cut.people || []).map((p, i) => [i, cut.people.length === 2 ? (i ? _t("Right person") : _t("Left person")) : cut.people.length === 1 ? _t("Face") : _t("Person {0}", i + 1)]),
  ...((cut.people || []).length > 1 ? [['both', _t("Top & bottom")]] : []), ['center', _t("Center")], ['utuh', _t("Full frame (blurred background)")]];
function setCam(cut, mode) {
  const z = cut.cam?.z > 1 ? cut.cam.z : 1.08;
  delete cut.split; delete cut.fit;
  cut.who = mode;
  if (mode === 'both') { cut.split = true; const a = cut.people[0], b = cut.people[cut.people.length - 1]; cut.cam = { x: (a.x + b.x) / 2, y: Math.max(0.2, (a.y + b.y) / 2), z: 1 }; }
  else if (mode === 'center') cut.cam = { x: 0.5, y: 0.45, z: 1 };
  else if (mode === 'utuh') { cut.cam = { x: 0.5, y: 0.45, z: 1 }; cut.fit = 'blur'; }
  else cut.cam = { x: cut.people[mode].x, y: Math.max(0.2, cut.people[mode].y), z };
}
function showCamera(cut) {
  const on = !!cut?.cam && !cut.broll;
  $('camBox').classList.toggle('hidden', !on);
  if (!on) return;
  $('camModes').replaceChildren(...CAM_MODES(cut).map(([mode, label]) => el('button', { textContent: label, className: cut.who === mode || (mode === 'utuh' && cut.fit === 'blur') ? 'on' : '', onclick: () => {
    const targets = pickedCuts().filter((c) => c.cam && !c.broll);
    changeCuts(() => {
      for (const c of targets) {
        if (typeof mode === 'number') { if (c.people?.length) setCam(c, Math.min(mode, c.people.length - 1)); }
        else if (mode !== 'both' || c.people?.length > 1) setCam(c, mode);
      }
    });
  } })));
}
