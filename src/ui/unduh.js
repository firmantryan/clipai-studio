// Get videos from a YouTube link (using yt-dlp) and the Speed Pack for speech recognition
const credit = () => el('p', { className: 'muted small credit' },
  _t("Downloaded with "), el('a', { href: '#', textContent: 'yt-dlp', onclick: (e) => { e.preventDefault(); call('openLink', 'ytdlp'); } }),
  _t(", an open-source project (github.com/yt-dlp/yt-dlp, Unlicense license) with help from "),
  el('a', { href: '#', textContent: 'Deno', onclick: (e) => { e.preventDefault(); call('openLink', 'deno'); } }),
  _t(". Thanks to the creators and contributors of yt-dlp."));

// its own window (not a regular message dialog) so it doesn't close while checking the link
function sheet(title, icon) {
  const wrap = el('div', { className: 'overlay' });
  const body = el('div', { className: 'sbody' }), foot = el('div', { className: 'row end' });
  wrap.append(el('div', { className: 'modal sheet' }, el('h3', {}, ...(icon ? [Ikon.el(icon, 26)] : []), title), body, foot));
  document.body.append(wrap);
  return { body, foot, close: () => wrap.remove(), wrap };
}
const fmtLen = (t) => { const h = Math.floor(t / 3600), m = Math.round((t % 3600) / 60); return h ? _t("{0} h {1} min", h, m) : _t("{0} min", Math.max(1, m)); };

async function openYoutube(fromKlip) {
  stop();
  const w = sheet(_t("Get video from YouTube"), 'unggah');
  const url = el('input', { type: 'text', placeholder: 'https://www.youtube.com/watch?v=…' });
  const box = el('div', { className: 'ytInfo' });
  let folder = '';
  try { folder = localStorage.getItem('ytDir') || ''; } catch {}
  if (!folder) folder = await call('yt:dir');
  const where = el('input', { type: 'text', value: folder, readOnly: true });
  const pick = el('button', { title: _t("Choose folder"), onclick: async () => { const d = await call('pickDir'); if (d) { folder = d; where.value = d; try { localStorage.setItem('ytDir', d); } catch {} } } }, Ikon.el('folder', 16));
  const go = el('button', { className: 'primary', textContent: _t("Check link") }), cancel = el('button', { textContent: _t("Cancel") });
  w.body.append(el('label', { className: 'slider' }, _t("Video link"), url), box,
    el('p', { className: 'muted small', textContent: _t("Only download videos you own or have permission to cut and reuse.") }), credit());
  w.foot.append(cancel, go);
  let meta = null, chosen = null, busyNow = false, checked = '';
  const close = () => { statusHook = null; w.close(); };
  cancel.onclick = () => { if (busyNow) call('cancel'); close(); };
  w.wrap.onkeydown = (e) => { if (e.key === 'Escape') cancel.onclick(); };

  const showFormats = () => {
    const rows = meta.options.length ? meta.options : [{ id: '', height: 0, codec: '', size: 0 }];
    chosen = rows.find((o) => o.height === 1080 && o.codec === 'H.264') || rows.find((o) => o.height <= 1080 && o.codec === 'H.264') || rows[0];
    const list = el('div', { className: 'fmtList' });
    const paint = () => { for (const r of list.children) r.classList.toggle('on', r.dataset.k === (chosen.id || 'best')); };
    let lastH = null;
    for (const o of rows) {
      const note = !o.height ? _t("Best available quality") : o.codec === 'H.264' ? _t("Lightest to edit and play") : o.codec === 'AV1' ? _t("Smallest file, heaviest to process") : o.codec === 'VP9' ? _t("Smaller file, heavier to process") : '';
      const row = el('button', { className: 'fmt' + (o.height !== lastH ? ' first' : ''), onclick: () => { chosen = o; paint(); } },
        el('b', { className: 'res', textContent: o.height ? `${o.height}p${o.fps > 30 ? o.fps : ''}` : _t("Best") }),
        el('span', { className: 'tags' }, ...(o.codec ? [el('i', { textContent: o.codec })] : []), el('i', { textContent: 'MP4' }), ...(o.hdr ? [el('i', { className: 'hdr', textContent: 'HDR' })] : [])),
        el('span', { className: 'note', textContent: note }),
        el('span', { className: 'sz', textContent: o.size ? `${o.approx ? '±' : ''}${fmtMB(o.size)}` : '' }));
      row.dataset.k = o.id || 'best';
      list.append(row);
      lastH = o.height;
    }
    paint();
    box.replaceChildren(
      el('div', { className: 'ytCard' }, ...(meta.thumb ? [el('img', { src: meta.thumb, alt: '' })] : []),
        el('div', {}, el('b', { textContent: meta.title }), el('div', { className: 'muted small', textContent: `${meta.uploader}${meta.uploader ? ' · ' : ''}durasi ${fmtLen(meta.duration)}` }))),
      el('div', { className: 'slider' }, _t("Choose format")), list,
      el('p', { className: 'muted small', textContent: _t("Everything is saved as .mp4 (audio {0}). The size is large because the video is {1} long: size = bitrate × duration. For 9:16 clips from a wide video, 1440p/4K gives sharper crops.", meta.audio ? meta.audio.codec === 'mp4a' ? 'AAC' : meta.audio.codec.toUpperCase() : 'AAC', fmtLen(meta.duration)) }),
      el('label', { className: 'slider' }, _t("Save to"), el('div', { className: 'row', style: 'margin:0' }, where, pick)));
    go.textContent = _t("Download");
  };

  const check = async () => {
    const link = url.value.trim();
    if (!link || busyNow || link === checked) return;
    busyNow = true; go.disabled = true; meta = null;
    const msg = el('span', { textContent: _t("Please wait, reading video info…") });
    box.replaceChildren(el('div', { className: 'loading' }, el('i', { className: 'spin' }), msg));
    statusHook = ({ text }) => { if (text) msg.textContent = text; };
    try {
      await call('start');
      meta = await call('yt:info', link);
      checked = link;
      if (meta.live) throw new Error(_t("This is a live stream that's still running. Wait until it ends, then try again."));
      showFormats();
    } catch (e) {
      meta = null; checked = '';
      if (e.message !== 'Dibatalkan') box.replaceChildren(el('p', { className: 'err', textContent: e.message }));
      go.textContent = _t("Check link");
    } finally { statusHook = null; busyNow = false; go.disabled = false; }
  };
  url.onkeydown = (e) => { if (e.key === 'Enter') check(); };
  url.oninput = () => { if (url.value.trim() !== checked) { meta = null; go.textContent = _t("Check link"); } };
  url.onpaste = () => setTimeout(check, 30);
  go.onclick = async () => {
    if (!meta) return check();
    const d = await call('dl:start', { url: meta.url, vid: meta.id, title: meta.title, thumb: meta.thumb, duration: meta.duration, format: chosen.id, height: chosen.height,
      label: chosen.height ? `${chosen.height}p ${chosen.codec} MP4` : _t("Best MP4"), estimate: chosen.size, folder, forKlip: !!fromKlip });
    DL.set(d.id, d);
    close();
    showDl(true);
  };
  try { const t = (await navigator.clipboard.readText()).trim(); if (/youtu\.?be/.test(t)) { url.value = t; check(); } } catch {}
  url.focus();
}
$('btnYt').onclick = () => openYoutube(false);
$('btnPodYt').onclick = () => openYoutube(true);

// ---------- download icon & panel in the header ----------
const DL = new Map();
const imported = new Set();
const dlActive = () => [...DL.values()].filter((d) => d.status === 'berjalan' || d.importing);
function paintDlButton() {
  const act = dlActive(), btn = $('btnDl');
  btn.classList.toggle('busy', act.length > 0);
  const p = act.length ? act.reduce((a, d) => a + (d.progress || 0), 0) / act.length : 0;
  btn.querySelector('circle.on').style.strokeDashoffset = String(100.5 * (1 - p));
  $('dlBadge').classList.toggle('hidden', act.length < 2);
  $('dlBadge').textContent = act.length;
}
function dlRow(d) {
  const running = d.status === 'berjalan' || d.importing;
  const state = running ? d.text || _t("Downloading…") : d.status === 'selesai' ? _t("Done · {0}{1}", fmtMB(d.size || 0), d.exists === false ? _t(" · file moved/deleted") : '') : d.status === 'gagal' ? _t("Failed: {0}", d.error || '') : d.status === 'dibatalkan' ? _t('Cancelled') : d.text || d.status;
  const act = (icon, title, fn) => el('button', { className: 'ghost icon', title, onclick: (e) => { e.stopPropagation(); fn(); } }, Ikon.el(icon, 15));
  const actions = d.importing ? [] : d.status === 'berjalan' ? [act('tutup', _t("Cancel"), () => call('dl:cancel', d.id))]
    : d.status === 'selesai' ? [act('impor', _t("Add to Media"), () => importDl(d, true)), act('folder', _t("Open folder"), () => call('reveal', d.file))]
      : [act('putar', _t("Retry"), async () => { DL.set(d.id, await call('dl:retry', d.id)); paintDl(); })];
  return el('div', { className: 'dlRow ' + d.status },
    d.thumb ? el('img', { src: d.thumb, alt: '' }) : el('span', { className: 'ph' }, Ikon.el('unduh', 18)),
    el('div', { className: 'dlMid' }, el('b', { textContent: d.title || d.url, title: d.title || '' }), el('small', { className: d.status === 'gagal' ? 'err' : 'muted', textContent: state, title: state }),
      ...(running ? [el('div', { className: 'bar' }, (() => { const i = el('i'); i.style.width = (d.progress || 0) * 100 + '%'; return i; })())] : [])),
    el('div', { className: 'dlAct' }, ...actions));
}
function paintDl() {
  paintDlButton();
  const panel = $('dlPanel');
  if (panel.classList.contains('hidden')) return;
  const list = [...DL.values()].sort((a, b) => b.created - a.created).slice(0, 8);
  panel.replaceChildren(el('div', { className: 'dlHead' }, el('b', { textContent: _t("Recent downloads") }), el('button', { className: 'ghost', textContent: _t("Get from YouTube"), onclick: () => { showDl(false); openYoutube(false); } })),
    ...(list.length ? list.map(dlRow) : [el('p', { className: 'muted small', style: 'padding:10px', textContent: _t("No downloads yet.") })]),
    el('button', { className: 'dlAll', textContent: _t("All downloads"), onclick: () => { showDl(false); openSettings('unduhan'); } }));
}
function showDl(on) {
  const panel = $('dlPanel');
  panel.classList.toggle('hidden', on === undefined ? !panel.classList.contains('hidden') : !on);
  const r = $('btnDl').getBoundingClientRect();
  panel.style.right = Math.max(8, innerWidth - r.right - 40) + 'px';
  paintDl();
}
$('btnDl').onclick = (e) => { e.stopPropagation(); showDl(); };
document.addEventListener('pointerdown', (e) => { if (!e.target.closest('#dlPanel, #btnDl')) $('dlPanel').classList.add('hidden'); });

async function importDl(d, manual) {
  if (imported.has(d.id) && !manual) return;
  imported.add(d.id);
  call('dl:mark', d.id);
  if (!d.file) return;
  if (!P.clips.some((c) => c.path === d.file)) {
    // in the background: keep editing, progress shows on the icon & download list
    try {
      const info = await call('import:bg', d.file, d.id);
      if (!P.clips.some((c) => c.path === d.file)) { P.clips.push({ id: 'c' + P.nextId++, ...info }); render(); save(); }
      await ensureViews(false, d.id);
    } catch (e) { toast(_t("Couldn't add to Media: ") + e.message, true); return; }
  }
  const clip = P.clips.find((c) => c.path === d.file);
  if (clip && d.forKlip) { podSources(); $('podClip').value = clip.id; }
  if (clip) toast(_t("\"{0}\" was added to Media{1}.", clip.name, d.forKlip ? _t(" and is ready for clips") : ''));
}
window.api.onDl((d) => {
  const old = DL.get(d.id);
  DL.set(d.id, { ...old, ...d });
  paintDl();
  if (d.status === 'selesai' && old?.status !== 'selesai' && !d.imported) importDl(d);
  if (d.status === 'gagal' && old?.status !== 'gagal') toast(_t("Download failed: ") + (d.error || ''), true);
});
call('dl:list').then((list) => { for (const d of list) DL.set(d.id, d); paintDl(); }).catch(() => {});

// small notification in the corner
function toast(text, bad) {
  const t = el('div', { className: 'toast' + (bad ? ' bad' : ''), textContent: text });
  document.body.append(t);
  setTimeout(() => t.classList.add('out'), 4500);
  setTimeout(() => t.remove(), 5200);
}

// contents of the Downloads tab in Settings
async function downloadsPane() {
  const pane = el('div');
  const draw = async () => {
    const list = await call('dl:list');
    for (const d of list) DL.set(d.id, { ...DL.get(d.id), ...d });
    let folder = '';
    try { folder = localStorage.getItem('ytDir') || ''; } catch {}
    if (!folder) folder = await call('yt:dir');
    const where = el('input', { type: 'text', value: folder, readOnly: true });
    pane.replaceChildren(
      el('label', { className: 'slider' }, _t("YouTube download folder"), el('div', { className: 'row', style: 'margin:0' }, where,
        el('button', { onclick: async () => { const d = await call('pickDir'); if (d) { try { localStorage.setItem('ytDir', d); } catch {} draw(); } } }, Ikon.el('folder', 16)))),
      el('div', { className: 'row' }, el('button', { onclick: () => { closeSettingsThen(() => openYoutube(false)); } }, Ikon.el('unggah', 15), el('span', { textContent: _t("Get video from YouTube") }))),
      el('h3', { textContent: _t("History ({0})", list.length) }),
      ...(list.length ? list.map((d) => {
        const row = dlRow(d);
        row.querySelector('.dlAct').append(el('button', { className: 'ghost icon', title: _t("Remove from list"), onclick: async () => { await call('dl:remove', d.id, false); DL.delete(d.id); draw(); paintDl(); } }, Ikon.el('hapus', 15)));
        const when = new Date(d.created).toLocaleString('id-ID', { dateStyle: 'medium', timeStyle: 'short' });
        row.querySelector('.dlMid').append(el('small', { className: 'muted', textContent: `${d.label || ''} · ${when}${d.imported ? _t(" · in Media") : ''}` }));
        return row;
      }) : [el('p', { className: 'muted small', textContent: _t("No videos downloaded yet.") })]));
  };
  await draw();
  return pane;
}
// close settings first before opening another window
function closeSettingsThen(fn) { const b = [...$('dlgButtons').children].find((x) => x.textContent === _t("Cancel")); b?.click(); setTimeout(fn, 50); }

// ---------- Speed Pack ----------
async function showGpuBox() {
  const box = $('gpuBox');
  let st;
  try { st = await call('gpu:status'); } catch { return; }
  if (st.installed) {
    box.replaceChildren(Ikon.el('sukses', 15), el('span', { textContent: _t(" Speed Pack active: speech recognition uses {0}. Choose \"Accurate\" for the best results.", st.installed.gpu) }));
  } else if (st.card) {
    box.replaceChildren(el('span', { textContent: _t("Graphics card {0} detected. Install the Speed Pack to make speech recognition 5-15x faster (one-time download, 300-700 MB).", st.card.name) }),
      el('button', { className: 'wide', onclick: installGpu }, Ikon.el('otomatis', 15), el('span', { textContent: _t("Install Speed Pack") })));
  } else {
    box.replaceChildren(el('span', { textContent: _t("Tip for long videos: choose \"Fast\" accuracy, and ClipAI automatically splits the audio across several processor cores. The Speed Pack (NVIDIA graphics card) isn't available on this computer.") }));
  }
}
async function installGpu() {
  const ok = await ask(_t("Install the Speed Pack?"), _t("ClipAI will download the NVIDIA graphics card build of whisper.cpp from its official GitHub release (github.com/ggml-org/whisper.cpp), about 300-700 MB, one time only. An up-to-date NVIDIA driver is recommended."), _t("Download & install"), 'otomatis');
  if (!ok) return;
  let pack = null;
  await busy(_t("Preparing the Speed Pack…"), async () => { pack = await call('gpu:install'); });
  if (!pack) return;
  $('podModel').value = 'akurat';
  await showGpuBox();
  info(_t("Speed Pack installed"), _t("Ready to use {0}. If it ever fails, ClipAI automatically falls back to the processor.", pack.gpu), 'sukses');
}
showGpuBox();

// ---------- credits in Settings ----------
const CREDITS = [['ytdlp', 'yt-dlp', _t("video downloader (Unlicense)")], ['deno', 'Deno', _t("yt-dlp helper for YouTube (MIT)")], ['whisper', 'whisper.cpp', _t("speech recognition (MIT)")],
  ['ffmpeg', 'FFmpeg', _t("cutting & saving video (LGPL/GPL)")], ['sherpa', 'sherpa-onnx', _t("speaker recognition (Apache-2.0)")], ['opencv', 'OpenCV', _t("face detection (Apache-2.0)")]];
function creditList() {
  return el('div', { className: 'credits' }, el('h3', { textContent: _t("Built with open-source projects") }),
    ...CREDITS.map(([k, name, what]) => el('div', { className: 'small' }, el('a', { href: '#', textContent: name, onclick: (e) => { e.preventDefault(); call('openLink', k); } }), ` · ${what}`)),
    el('p', { className: 'muted small', textContent: _t("Thanks to all their creators and contributors.") }));
}
