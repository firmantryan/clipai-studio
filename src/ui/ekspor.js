// Export: settings screen, progress screen, and done screen
const safeName = (t) => String(t || '').replace(/[^\p{L}\p{N} ._-]/gu, '').replace(/\s+/g, ' ').trim().slice(0, 80) || 'video-clipai';
const joinPath = (dir, name) => dir.replace(/[\\/]+$/, '') + (dir.includes('\\') ? '\\' : '/') + name;
const fmtDur = (t) => { const m = Math.floor(t / 60), s = Math.round(t % 60); return m ? _t("{0} min {1} sec", m, s) : _t("{0} sec", s); };
const fmtMB = (b) => (b >= 1024 ** 3 ? (b / 1024 ** 3).toFixed(2) + ' GB' : Math.max(0.1, b / 1024 ** 2).toFixed(b < 1024 ** 2 * 10 ? 1 : 0) + ' MB');
const QUALITY_NAMES = { hemat: _t("Smaller file"), normal: _t("Recommended"), tinggi: _t("Height") };
const MBPS = { hemat: 3.5, normal: 7, tinggi: 12 };
const estimateBytes = (o, len = total()) => {
  const mbps = MBPS[o.quality] * Math.pow(+o.res / 1080, 1.6) * Math.pow(+o.fps / 30, 0.6) * (o.codec === 'h265' ? 0.6 : 1) + 0.19;
  return (mbps * 1e6 * len) / 8;
};

function exportJob(o, outputPath) {
  const shown = P.useSubs ? P.subs.filter((s) => s.text.trim()) : [];
  const textInOverlay = !!(o.burn && P.subStyle.anim === 'dinamis' && (shown.length || P.hook));
  return {
    shown, textInOverlay, needOverlay: textInOverlay || (P.shapes || []).length > 0,
    job: {
      outputPath, logo: P.logo && { path: P.logo.path, outro: P.outro }, audioPolish: P.audioPolish,
      cuts: P.cuts, clips: P.clips.map(({ peaks, strip, view, ...c }) => c), aspect: P.aspect, fit: P.fit, vo: P.vo, music: P.music, title: P.title,
      subs: shown, subStyle: P.subStyle, origVolume: P.origVolume / 100, musicVolume: P.musicVolume / 100,
      exportOptions: { ...o, res: +o.res, fps: +o.fps, gpu: o.gpu !== false }, pbar: P.pbar,
    },
  };
}
// video cuts are built while the text is drawn, then combined
async function runExportFull(o, outputPath) {
  const x = exportJob(o, outputPath);
  x.job.sfx = typeof sfxJob === 'function' ? await sfxJob() : null;
  await call('export:begin', x.job);
  try {
    const overlayList = x.needOverlay ? await makeOverlay(x.shown, +o.res, +o.fps, x.textInOverlay) : null;
    return await call('export:end', { overlayList, textInOverlay: x.textInOverlay });
  } catch (e) {
    await call('export:abort').catch(() => {});
    throw e;
  }
}
// used by bulk export in My Projects
async function runExport(o, outputPath) { return (await runExportFull(o, outputPath)).path; }

// cover image from the preview currently shown
function coverCanvas(maxW = 380, maxH = 560) {
  const fr = $('frame').getBoundingClientRect();
  const k = Math.min(maxW / fr.width, maxH / fr.height) * 1.5;
  const W = Math.round(fr.width * k), H = Math.round(fr.height * k);
  const cv = el('canvas', { width: W, height: H }), g = cv.getContext('2d');
  g.fillStyle = '#000'; g.fillRect(0, 0, W, H);
  g.save(); g.beginPath(); g.rect(0, 0, W, H); g.clip();
  for (const node of [player, $('broll'), $('splitCv'), $('glfx'), $('kine'), $('logoImg')]) {
    if (node.classList.contains('hidden') || (node.tagName === 'VIDEO' && !node.videoWidth)) continue;
    const b = node.getBoundingClientRect();
    let x = (b.left - fr.left) * k, y = (b.top - fr.top) * k, w = b.width * k, h = b.height * k;
    if (node.tagName === 'VIDEO') {
      const fit = getComputedStyle(node).objectFit, vw = node.videoWidth, vh = node.videoHeight;
      if (fit === 'cover' || fit === 'contain') {
        const s = (fit === 'cover' ? Math.max : Math.min)(w / vw, h / vh);
        x += (w - vw * s) / 2; y += (h - vh * s) / 2; w = vw * s; h = vh * s;
      }
    }
    try { g.drawImage(node, x, y, w, h); } catch {}
  }
  g.restore();
  return cv;
}

function xWindow(title) {
  const view = el('div', { className: 'xview' });
  const top = el('div', { className: 'xtop', textContent: title });
  const left = el('div', { className: 'xleft' }), right = el('div', { className: 'xright' });
  const foot = el('div', { className: 'xfoot' });
  view.append(el('div', { className: 'xwin' }, top, el('div', { className: 'xmain' }, left, right), foot));
  document.body.append(view);
  return { view, top, left, right, foot, close: () => view.remove() };
}
const xrow = (label, ...kids) => el('div', { className: 'xrow' }, el('span', { textContent: label }), ...kids);
function coverBox(node, ratio, tag) {
  const [w, h] = ratio.split(':').map(Number);
  const box = el('div', { className: 'xcover' }, node, ...(tag ? [el('span', { className: 'tag', textContent: tag })] : []));
  box.style.aspectRatio = `${w} / ${h}`;
  box.style.height = h >= w ? 'min(560px, 100%)' : 'auto';
  box.style.width = h >= w ? 'auto' : '100%';
  return box;
}

async function openExport() {
  if (!P.cuts.length) return info('Export', _t("The timeline is empty."));
  stop();
  const o = { ...EXPORT_DEFAULT, ...P.exportOptions };
  let dir = '';
  try { dir = localStorage.getItem('exportDir') || ''; } catch {}
  if (!dir) dir = await call('export:dir');
  const cover = coverCanvas();
  const w = xWindow(_t("Export · {0}", P.title || _t("Untitled project")));
  w.left.append(coverBox(cover, P.aspect, _t("Cover")), el('p', { className: 'muted small', textContent: _t("The cover is taken from the current playhead position.") }));

  const name = el('input', { type: 'text', value: safeName(P.title || 'video-clipai') });
  const where = el('input', { type: 'text', value: dir, readOnly: true });
  const pickBtn = el('button', { title: _t("Choose folder"), onclick: async () => { const d = await call('pickDir'); if (d) { dir = d; where.value = d; } } }, Ikon.el('folder', 18));
  const select = (key, items, after) => {
    const s = el('select', {}, ...items.map(([v, t]) => el('option', { value: v, textContent: t })));
    s.value = o[key]; s.onchange = () => { o[key] = s.value; after?.(); foot(); };
    return s;
  };
  const toggle = (key, after) => {
    const c = el('input', { type: 'checkbox', className: 'toggle', checked: o[key] !== false });
    c.onchange = () => { o[key] = c.checked; after?.(); foot(); };
    return c;
  };
  const gpuNote = el('span', { className: 'muted small', textContent: _t("Checking graphics card…") });
  call('export:gpu').then((list) => { gpuNote.textContent = list.length ? _t("Detected: {0}. Much faster.", list.join(', ').toUpperCase()) : _t("No graphics card detected, using the processor."); }).catch(() => { gpuNote.textContent = ''; });
  const others = ['9:16', '16:9', '1:1'].filter((a) => a !== P.aspect);
  w.right.append(
    xrow(_t("Name"), name),
    xrow(_t("Save to"), el('div', { className: 'with' }, where, pickBtn)),
    el('div', { className: 'xsec' },
      el('h4', {}, Ikon.el('jalurVideo', 16), 'Video'),
      xrow(_t("Resolution"), select('res', [['720', '720p'], ['1080', '1080p'], ['1440', '2K (1440p)'], ['2160', '4K (2160p)']])),
      xrow(_t("Quality"), select('quality', [['hemat', _t("Smaller file")], ['normal', _t("Recommended")], ['tinggi', _t("Height")]])),
      xrow('Codec', select('codec', [['h264', _t("H.264 (most compatible)")], ['h265', _t("HEVC / H.265 (smaller)")]])),
      xrow('Format', select('format', [['mp4', 'mp4'], ['mov', 'mov']])),
      xrow(_t("Frame rate"), select('fps', [['24', '24 fps'], ['25', '25 fps'], ['30', '30 fps'], ['50', '50 fps'], ['60', '60 fps']])),
      xrow(_t("Use graphics card"), el('div', { className: 'with', style: 'align-items:center' }, toggle('gpu'), gpuNote)),
      xrow(_t("Color space"), el('span', { className: 'muted', textContent: 'Rec. 709 SDR' }))),
    el('div', { className: 'xsec' },
      el('h4', {}, Ikon.el('teks', 16), _t("Text")),
      xrow(_t("Burn text into video"), toggle('burn')),
      xrow(_t("Subtitle file .srt"), toggle('srt'))),
    el('div', { className: 'xsec' },
      el('h4', {}, Ikon.el('pas', 16), _t("Other sizes at once")),
      xrow(_t("Also create"), el('div', { className: 'with' }, ...others.map((a) => {
        const k = 'also' + a.replace(':', '');
        const c = el('input', { type: 'checkbox', checked: !!o[k] });
        c.onchange = () => { o[k] = c.checked; foot(); };
        return el('label', { className: 'check', style: 'margin:0 10px 0 0' }, c, a);
      })))),
  );
  const summary = el('span', { className: 'grow muted' });
  const foot = () => {
    const n = 1 + others.filter((a) => o['also' + a.replace(':', '')]).length;
    summary.replaceChildren(Ikon.el('jalurVideo', 16), _t(" Duration: {0}  |  Size: about {1}{2}", fmtDur(total() + (P.logo && P.outro ? 2.5 : 0)), fmtMB(estimateBytes(o) * n), n > 1 ? _t(" ({0} videos)", n) : ''));
  };
  foot();
  const go = el('button', { className: 'primary', textContent: 'Export' }), cancel = el('button', { textContent: _t("Cancel"), onclick: () => w.close() });
  w.foot.append(summary, go, cancel);
  w.view.onkeydown = (e) => { if (e.key === 'Escape') w.close(); };
  name.focus(); name.select();
  go.onclick = () => {
    P.exportOptions = o; save();
    try { localStorage.setItem('exportDir', dir); } catch {}
    exporting(w, o, cover, joinPath(dir, safeName(name.value) + '.' + (o.format === 'mov' ? 'mov' : 'mp4')), others.filter((a) => o['also' + a.replace(':', '')]));
  };
}

async function exporting(w, o, cover, file, extra) {
  w.top.textContent = _t("Export · {0}", file.split(/[\\/]/).pop());
  const len = total() + (P.logo && P.outro ? 2.5 : 0);
  const pct = el('span', { className: 'pct', textContent: '0%' }), bar = el('i'), stage = el('div', { className: 'xstage', textContent: _t("Preparing…") });
  const encoder = el('b', { textContent: o.gpu !== false ? _t("Graphics card (if available)") : _t("Processor") });
  w.right.replaceChildren(el('div', { className: 'xcard' },
    el('h3', { textContent: _t("Exporting") }),
    xrow(_t("Video name"), el('b', { textContent: file.split(/[\\/]/).pop() })),
    xrow(_t("Duration"), el('b', { textContent: fmtDur(len) })),
    xrow(_t("Size"), el('b', { textContent: _t("about {0}", fmtMB(estimateBytes(o, len))) })),
    xrow(_t("Resolution"), el('b', { textContent: `${o.res}p · ${P.aspect}` })),
    xrow(_t("Quality"), el('b', { textContent: QUALITY_NAMES[o.quality] })),
    xrow('Codec', el('b', { textContent: o.codec === 'h265' ? 'HEVC / H.265' : 'H.264' })),
    xrow('Format', el('b', { textContent: o.format })),
    xrow(_t("Color space"), el('b', { textContent: 'Rec. 709 SDR' })),
    xrow(_t("Frame rate"), el('b', { textContent: o.fps + ' fps' })),
    xrow(_t("Processed with"), encoder)), stage,
  el('p', { className: 'muted small', textContent: _t("Video cuts are built in parallel while text and shapes are drawn. Don't close ClipAI until it's done.") }));
  const stop2 = el('button', { textContent: _t("Cancel") });
  w.foot.replaceChildren(el('div', { className: 'xbar' }, pct, el('div', { className: 'track2' }, bar)), stop2);
  w.view.onkeydown = null;
  const jobs = [[P.aspect, file], ...extra.map((a) => [a, file.replace(/(\.\w+)$/, ` ${a.replace(':', 'x')}$1`)])];
  let k = 0, prog = {};
  const update = () => {
    const one = jobs.length ? ((prog.video || 0) + (prog.teks ?? 1)) / 2 * 0.72 + (prog.simpan || 0) * 0.28 : 0;
    const all = Math.min(1, (k + one) / jobs.length);
    pct.textContent = (all * 100).toFixed(1) + '%'; bar.style.width = all * 100 + '%';
  };
  statusHook = ({ text, progress, stage: st }) => {
    if (st && progress !== undefined) prog[st] = progress;
    if (text) stage.textContent = (jobs.length > 1 ? _t("Video {0}/{1} · ", k + 1, jobs.length) : '') + text;
    update();
  };
  cancelled = false;
  stop2.onclick = () => { cancelled = true; stage.textContent = _t("Cancelling…"); stop2.disabled = true; call('cancel'); };
  const started = performance.now(), done = [], keep = P.aspect;
  try {
    await call('start');
    for (const [aspect, path] of jobs) {
      P.aspect = aspect; layout();
      const need = exportJob(o, path).needOverlay;
      prog = need ? { video: 0, teks: 0, simpan: 0 } : { video: 0, simpan: 0 };
      const res = await runExportFull(o, path);
      done.push(res);
      k++;
      encoder.textContent = res.encoder === 'CPU' ? _t("Processor") : _t("Graphics card ({0})", res.encoder);
    }
  } catch (e) {
    statusHook = null;
    P.aspect = keep; layout(); showTime(pos);
    if (cancelled || e.message === 'Dibatalkan') return w.close();
    w.right.replaceChildren(el('div', { className: 'xcard' }, el('h3', { textContent: _t("Export failed") }), el('p', { textContent: e.message, style: 'user-select:text' })));
    w.foot.replaceChildren(el('span', { className: 'grow' }), el('button', { className: 'primary', textContent: _t("Close"), onclick: () => w.close() }));
    return;
  } finally {
    statusHook = null;
    P.aspect = keep; layout(); showTime(pos);
  }
  finished(w, done, (performance.now() - started) / 1000);
}

async function finished(w, done, secs) {
  const first = done[0];
  w.top.textContent = _t("Export complete");
  const video = el('video', { controls: true, autoplay: true, muted: true, loop: true, playsInline: true, crossOrigin: 'anonymous' });
  video.src = await call('fileUrl', first.path);
  w.left.replaceChildren(coverBox(video, P.aspect),
    el('button', { className: 'xpromo', onclick: () => { w.close(); showTab('l', 'pod'); } }, el('b', { textContent: _t("Long video to clips") }), el('small', { textContent: _t("Turn one podcast video into many short clips with one click.") })));
  let caption = '';
  if (P.projectId) { const rec = await call('proj:get', P.projectId).catch(() => null); if (rec?.caption) caption = `${rec.caption}\n${(rec.hashtags || []).join(' ')}`.trim(); }
  const fname = first.path.split(/[\\/]/).pop(), folder = first.path.slice(0, first.path.length - fname.length - 1);
  const note = el('p', { className: 'muted small' });
  w.right.replaceChildren(el('div', { className: 'xcard xdone' },
    el('h3', {}, Ikon.el('sukses', 22), _t(" The video is saved on your computer. Ready to share.")),
    xrow(_t("File name"), el('b', { textContent: fname, title: fname })),
    xrow(_t("Location"), el('b', { textContent: folder, title: folder })),
    xrow(_t("Size"), el('b', { textContent: fmtMB(first.size) })),
    xrow(_t("Duration"), el('b', { textContent: fmtDur(first.duration) })),
    xrow(_t("Processed with"), el('b', { textContent: first.encoder === 'CPU' ? _t("Processor") : _t("Graphics card ({0})", first.encoder) })),
    xrow(_t("Processing time"), el('b', { textContent: fmtDur(secs) })),
    ...done.slice(1).map((d) => xrow(_t("Other sizes"), el('b', { textContent: d.path.split(/[\\/]/).pop() }))),
    el('div', { className: 'xbtns' },
      el('button', { onclick: () => call('reveal', first.path) }, Ikon.el('folder', 16), _t("Open folder")),
      el('button', { onclick: () => call('openTikTok') }, Ikon.el('unggah', 16), _t("Upload on TikTok Studio")),
      ...(caption ? [el('button', { onclick: async () => { await navigator.clipboard.writeText(caption); note.textContent = _t("Caption and hashtags copied."); } }, Ikon.el('gandakan', 16), _t("Copy caption"))] : [])),
    note,
    el('p', { className: 'muted small', textContent: _t("TikTok Studio opened in your browser. Pick the file above from that folder.") })));
  w.foot.replaceChildren(el('span', { className: 'grow' }),
    el('button', { onclick: () => call('reveal', first.path) }, Ikon.el('folder', 16), _t("Open folder")),
    el('button', { className: 'primary', textContent: _t("Close"), onclick: () => { video.pause(); video.removeAttribute('src'); video.load(); w.close(); } }));
}

$('btnExport').onclick = openExport;
