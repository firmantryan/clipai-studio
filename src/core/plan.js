// Pure logic: turns AI output into a list of cuts that is guaranteed to be valid
var _t = (typeof window !== 'undefined' && window._t) || require('../ui/i18n')._t;
const round = (n) => Math.round(n * 100) / 100;
// cut length on the timeline (after speed)
const cutLen = (c) => (c.end - c.start) / (c.speed || 1);

const BASE_STYLE = { preset: '', font: 'Arial', size: 5.8, color: '#ffffff', bold: true, upper: false, outline: 10, outlineColor: '#000000', box: false, boxColor: '#000000', glow: false, highlight: '#ffe135', anim: 'none' };
const TEMPLATES = [
  ['pro', _t("Kinetic Pro, 20 styles"), { anim: 'dinamis', highlight: '#ffd21f', preset: 'pro', y: 36 }],
  ['dinamis', _t("Dynamic Premium"), { anim: 'dinamis', highlight: '#d90416' }],
  ['klinik', _t("Warm Yellow"), { anim: 'dinamis', highlight: '#ffd21f', preset: 'klinik' }],
  ['klasik', _t("Classic"), {}],
  ['kotak', _t("Black Box"), { box: true }],
  ['kuning', _t("Bold Yellow"), { font: 'Arial Black', color: '#ffe135', outline: 16, anim: 'pop' }],
  ['sorot', _t("Word Highlight"), { font: 'Arial Black', upper: true, outline: 15, anim: 'word' }],
  ['muncul', _t("Word by Word"), { font: 'Impact', size: 7.2, upper: true, outline: 12, anim: 'reveal' }],
  ['neon', 'Neon', { color: '#ffffff', outlineColor: '#b026ff', outline: 14, glow: true, anim: 'fade' }],
  ['putih', _t("White Label"), { color: '#111111', box: true, boxColor: '#ffffff', anim: 'pop' }],
  ['merah', 'Breaking', { font: 'Arial Black', box: true, boxColor: '#e11d2e', upper: true }],
  ['hijau', _t("Green Highlight"), { font: 'Verdana', highlight: '#39ff88', anim: 'word' }],
  ['elegan', _t("Elegant"), { font: 'Georgia', bold: false, size: 5.4, color: '#fff4dc', outline: 6, anim: 'fade' }],
].map(([id, name, s]) => ({ id, name, style: { ...BASE_STYLE, ...s } }));

// each word's time is split by its length
function wordTimes(sub) {
  const words = String(sub.text).split(/\s+/).filter(Boolean);
  const chars = words.reduce((a, w) => a + w.length + 1, 0);
  let t = sub.start;
  return words.map((text) => {
    const start = t;
    t += (sub.end - sub.start) * (text.length + 1) / chars;
    return { text, start, end: t };
  });
}

// per-cut settings are kept when the AI revises
const EXTRAS = ['speed', 'volume', 'filter', 'transition', 'motion', 'light', 'scale', 'x', 'y'];
function carryExtras(cuts, current) {
  return cuts.map((c) => {
    const old = (current || []).find((o) => o.clipId === c.clipId && Math.min(o.end, c.end) - Math.max(o.start, c.start) > 0.2);
    const out = { ...c };
    for (const k of EXTRAS) if (old && old[k] !== undefined) out[k] = old[k];
    return out;
  });
}

function toSec(v) {
  if (typeof v === 'number') return v;
  const s = String(v ?? '').trim();
  if (!s) return NaN;
  return s.split(':').reduce((a, p) => a * 60 + Number(p), 0);
}

function normalizeCuts(cuts, clips) {
  const byId = new Map(clips.map((c) => [c.id, c]));
  const out = [];
  for (const c of Array.isArray(cuts) ? cuts : []) {
    const clip = byId.get(String(c.clip_id ?? c.clipId));
    if (!clip) continue;
    let start = toSec(c.start), end = toSec(c.end);
    if (!Number.isFinite(start) || !Number.isFinite(end)) continue;
    start = Math.max(0, Math.min(start, clip.duration));
    end = Math.max(0, Math.min(end, clip.duration));
    if (end - start < 0.3) continue;
    out.push({ clipId: clip.id, start: round(start), end: round(end), note: String(c.note || c.reason || '') });
  }
  return out;
}

// Move cut points to the nearest pause so sentences aren't cut off
function snapToSilence(cuts, silenceMap, clips, window = 0.8) {
  return cuts.map((c) => {
    const sil = silenceMap[c.clipId] || [];
    const dur = clips.find((k) => k.id === c.clipId).duration;
    const nearest = (t, list) => list.reduce((best, x) =>
      Math.abs(x - t) <= window && (best === null || Math.abs(x - t) < Math.abs(best - t)) ? x : best, null);
    const speechStart = nearest(c.start, sil.map((s) => s[1]).filter(Number.isFinite));
    const speechEnd = nearest(c.end, sil.map((s) => s[0]));
    let start = speechStart === null ? c.start : Math.max(0, speechStart - 0.1);
    let end = speechEnd === null ? c.end : Math.min(dur, speechEnd + 0.15);
    if (end - start < 0.3) ({ start, end } = c);
    return { ...c, start: round(start), end: round(end) };
  });
}

// Match the total video length to the VO length
function fitDuration(cuts, target, clips) {
  const out = cuts.map((c) => ({ ...c }));
  const total = () => out.reduce((a, c) => a + cutLen(c), 0);
  if (!out.length || !target) return out;
  let diff = target - total();
  if (diff < 0) {
    // too long: trim proportionally, keeping at least 1 second per cut
    const room = out.map((c) => Math.max(0, cutLen(c) - 1));
    const sum = room.reduce((a, b) => a + b, 0);
    const need = Math.min(-diff, sum);
    if (sum > 0) out.forEach((c, i) => { c.end = round(c.end - need * room[i] / sum * (c.speed || 1)); });
    while (total() > target + 0.3 && out.length > 1) {
      const last = out[out.length - 1];
      const over = total() - target;
      if (cutLen(last) - over >= 0.5) last.end = round(last.end - over * (last.speed || 1));
      else out.pop();
    }
  } else {
    // too short: extend cuts that still have footage left
    for (let pass = 0; pass < 2 && diff > 0.05; pass++) {
      for (const c of out) {
        if (diff <= 0.05) break;
        const sp = c.speed || 1;
        const dur = clips.find((k) => k.id === c.clipId).duration;
        const add = Math.min(diff, (dur - c.end) / sp, pass === 0 ? Math.max(0.5, diff / out.length) : diff);
        if (add > 0) { c.end = round(c.end + add * sp); diff -= add; }
      }
    }
  }
  return out;
}

// No-AI mode: drop silent parts, keep the footage list order
function cutsWithoutSilence(clips, silenceMap, pad = 0.12) {
  const out = [];
  for (const clip of clips) {
    let cursor = 0;
    const push = (a, b) => {
      const start = Math.max(0, a - pad), end = Math.min(clip.duration, b + pad);
      if (b - a >= 0.35) out.push({ clipId: clip.id, start: round(start), end: round(end), note: _t("spoken part") });
    };
    for (const [s, e] of silenceMap[clip.id] || []) {
      push(cursor, Math.min(s, clip.duration));
      cursor = Math.min(e, clip.duration);
    }
    push(cursor, clip.duration);
  }
  return out;
}

function splitText(text, max = 32) {
  const words = String(text).trim().split(/\s+/).filter(Boolean);
  const out = [];
  for (const w of words) {
    if (out.length && (out[out.length - 1] + ' ' + w).length <= max) out[out.length - 1] += ' ' + w;
    else out.push(w);
  }
  return out;
}

// Split long sentences into short text pieces with proportional timing
function chunkSubs(subs) {
  const out = [];
  for (const s of subs) {
    const parts = splitText(s.text);
    const chars = parts.reduce((a, p) => a + p.length, 0);
    let t = s.start;
    for (const p of parts) {
      const d = (s.end - s.start) * p.length / chars;
      out.push({ start: round(t), end: round(t + d), text: p });
      t += d;
    }
  }
  return out;
}

function subtitlesFromCuts(cuts, analyses) {
  const subs = [];
  let offset = 0;
  for (const c of cuts) {
    for (const s of analyses[c.clipId]?.segments || []) {
      const a = Math.max(toSec(s.start), c.start), b = Math.min(toSec(s.end), c.end);
      const sp = c.speed || 1;
      if (s.speech && b - a > 0.3) subs.push({ start: offset + (a - c.start) / sp, end: offset + (b - c.start) / sp, text: s.speech });
    }
    offset += cutLen(c);
  }
  return chunkSubs(subs);
}

// When cuts are edited manually, subtitles from the footage speech move along
function remapSubs(oldCuts, newCuts, subs) {
  const place = (cuts) => { let t = 0; return cuts.map((c) => { const p = { c, at: t }; t += cutLen(c); return p; }); };
  const before = place(oldCuts), after = place(newCuts);
  const out = [];
  for (const s of subs) {
    const home = before.find(({ c, at }) => (s.start + s.end) / 2 >= at && (s.start + s.end) / 2 < at + cutLen(c));
    if (!home) continue;
    const hs = home.c.speed || 1;
    const a = home.c.start + (s.start - home.at) * hs, b = home.c.start + (s.end - home.at) * hs;
    for (const { c, at } of after) {
      const x = Math.max(a, c.start), y = Math.min(b, c.end);
      const mid = (a + b) / 2;
      if (c.clipId === home.c.clipId && mid >= c.start && mid < c.end && y - x > 0.1) {
        const sp = c.speed || 1;
        out.push({ ...s, start: round(at + (x - c.start) / sp), end: round(at + (y - c.start) / sp) });
        break;
      }
    }
  }
  return out.sort((a, b) => a.start - b.start);
}

// spoken parts = the inverse of silent pauses
function speechSpans(silence, duration) {
  const out = [];
  let cursor = 0;
  for (const [s, e] of [...silence, [duration, duration]]) {
    if (Math.min(s, duration) - cursor > 0.15) out.push([round(cursor), round(Math.min(s, duration))]);
    cursor = Math.max(cursor, Math.min(e, duration));
  }
  return out;
}

// VO script -> subtitles: time is spread over the spoken parts by text length
function scriptToSubs(script, spans, duration) {
  const clean = String(script).replace(/<#[\d.]+#>/g, '. ').replace(/_{2,}/g, '. ');
  const parts = clean.split(/(?<=[.!?,;:])\s+|\n+/).map((s) => s.replace(/^[.,;:!?\s]+/, '').trim()).filter(Boolean).flatMap((s) => splitText(s));
  const use = spans.length ? spans : [[0, duration]];
  const speech = use.reduce((a, [s, e]) => a + e - s, 0);
  const chars = parts.reduce((a, p) => a + p.length, 0);
  // position in "speaking time" -> real time (pauses skipped)
  const real = (x, isEnd) => {
    for (const [s, e] of use) {
      if (x < e - s - 1e-6 || (isEnd && x <= e - s + 1e-6)) return s + x;
      x -= e - s;
    }
    return use[use.length - 1][1];
  };
  let done = 0;
  return parts.map((text) => {
    const a = done / chars * speech;
    done += text.length;
    return { start: round(real(a, false)), end: round(real(done / chars * speech, true)), text };
  });
}

// emoji are stripped from AI text so the screen and captions stay clean
const tanpaEmoji = (_key, v) => (typeof v === 'string'
  ? v.replace(/(?![©®™])\p{Extended_Pictographic}|[\uFE0F\u200D\u20E3]|[\u{1F1E6}-\u{1F1FF}]|[\u{1F3FB}-\u{1F3FF}]/gu, '').replace(/ {2,}/g, ' ').trim()
  : v);

// top/bottom layout: camera for two people (leftmost & rightmost), each part W x H/2
function splitCams(people, sw, sh, W, H) {
  const a = people[0], b = people[people.length - 1];
  const half = H / 2, k = Math.max(W / sw, half / sh);
  const z = Math.max(1, Math.min(2.2, (W / (sw * k)) / Math.max(0.05, Math.abs(b.x - a.x)) * 1.02));
  return [a, b].map((p) => ({ x: p.x, y: p.y, z: +z.toFixed(3) }));
}

// kinetic text theme: a set of styles + highlight color
const TEMA = [
  { id: 'campur', name: _t("Mix of 20 styles"), highlight: '#ffd21f', list: null },
  { id: 'podcast', name: _t("Bold podcast"), highlight: '#ffd21f', list: ['kotak', 'blur', 'pil', 'stabilo', 'tangga'] },
  { id: 'elegan', name: _t("Elegant"), highlight: '#e8c27a', list: ['serif', 'blur', 'miring', 'kutip', 'tirai'] },
  { id: 'energik', name: _t("Energetic"), highlight: '#ff5a36', list: ['jatuh', 'stempel', 'tembak', 'belah', 'ombak'] },
  { id: 'neon', name: _t("Night neon"), highlight: '#3df5ff', list: ['neon', 'kilau', 'isi', 'iris', 'bayang'] },
  { id: 'bersih', name: _t("Clean & simple"), highlight: '#8b9bff', list: ['pil', 'tirai', 'miring', 'blur'] },
  { id: 'edukasi', name: _t("Education"), highlight: '#35e08a', list: ['stabilo', 'kotak', 'tangga', 'pil'] },
  { id: 'cerita', name: _t("Story"), highlight: '#ff8fb1', list: ['kutip', 'serif', 'bayang', 'isi'] },
];

if (typeof module !== 'undefined') module.exports = { tanpaEmoji, splitCams, TEMA, cutLen, TEMPLATES, BASE_STYLE, wordTimes, carryExtras, speechSpans, scriptToSubs, remapSubs, toSec, normalizeCuts, snapToSilence, fitDuration, cutsWithoutSilence, chunkSubs, subtitlesFromCuts };
