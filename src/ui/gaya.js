// "Kinetic Pro": 20 text styles. Key words big, other words small.
// With a transcript, each word appears exactly when it's spoken (sub.words).
const Gaya = (() => {
  const LIST = [
    ['blur', _t("Giant blur")], ['kotak', _t("Highlight box")], ['hitung', _t("Rolling numbers")], ['serif', _t("Serif + bold")],
    ['jatuh', _t("Falling letters")], ['isi', _t("Outline fill")], ['belah', _t("Split slide")], ['tangga', _t("Word per line")],
    ['stempel', _t("Stamp")], ['neon', 'Neon'], ['kilau', _t("Gradient shine")], ['pil', _t("Word pills")],
    ['miring', _t("Fast skew")], ['tirai', _t("Center reveal")], ['bayang', _t("Giant behind")], ['stabilo', _t("Highlighter")],
    ['ombak', _t("Letter wave")], ['iris', _t("Two-tone slice")], ['tembak', _t("Zoom punch")], ['kutip', _t("Quote")],
  ];
  const KEYS = LIST.map(([k]) => k);
  const WHITE = '#ffffff', INK = '#121212';

  const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const outExpo = (x) => (x >= 1 ? 1 : 1 - Math.pow(2, -10 * x));
  const outBack = (x, k = 1.7) => (x <= 0 ? 0 : 1 + (k + 1) * Math.pow(x - 1, 3) + k * Math.pow(x - 1, 2));
  const inOut = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
  const outCubic = (x) => 1 - Math.pow(1 - x, 3);
  const F = {
    big: (s) => `400 ${s}px Anton`, black: (s) => `900 ${s}px Montserrat`, bold: (s) => `800 ${s}px Montserrat`,
    mid: (s) => `500 ${s}px Montserrat`, serif: (s) => `italic 400 ${s}px "Playfair Display"`, serifB: (s) => `italic 700 ${s}px "Playfair Display"`,
  };

  // auto pick: numbers -> rolling, long words aren't dropped, not the same as the previous sentence
  function pick(sub, index, style) {
    if (sub.variant && KEYS.includes(sub.variant)) return sub.variant;
    // one style for all text (chosen in templates)
    if (style?.only && KEYS.includes(style.only)) return style.only;
    const p = Kinetik.parse(sub.text), key = p.words.slice(p.from, p.to + 1).map((w) => w.text).join(' ');
    const theme = TEMA.find((t) => t.id === style?.theme)?.list;
    if (/\d/.test(key) && !theme) return 'hitung';
    const pool = (theme || KEYS).filter((k) => k !== 'hitung' && !(k === 'jatuh' && key.length > 7) && !(k === 'belah' && p.to === p.from && !p.words[p.to + 1]));
    const i = (index * 7 + (sub.seed || 0)) % pool.length;
    return pool[i];
  }

  // when each word appears
  function timing(sub, n) {
    const dur = sub.end - sub.start;
    if (Array.isArray(sub.words) && sub.words.length === n) {
      const k = sub.wd ? dur / sub.wd : 1;
      return sub.words.map((w) => sub.start + Math.min(dur - 0.05, w.s * k));
    }
    const step = Math.min(0.24, (dur * 0.6) / Math.max(1, n));
    return Array.from({ length: n }, (_, i) => sub.start + i * step);
  }

  function setup(g, W, H, sub, t, style, index) {
    const portrait = H > W;
    // wide screens (16:9, 1:1): smaller text, lower down so faces aren't covered
    const s = (Math.min(W, H) / 1080) * ((style.size || 5.8) / 5.8) * (portrait ? 1 : W > H ? 0.68 : 0.85);
    const maxW = portrait ? W * 0.76 : Math.min(W * 0.62, H * 1.05);
    const L = portrait ? W * 0.1 : (W - maxW) / 2;
    const p = Kinetik.parse(sub.text);
    const words = p.words.map((w) => w.text);
    const at = timing(sub, words.length);
    const pre = words.slice(0, p.from), key = words.slice(p.from, p.to + 1), post = words.slice(p.to + 1);
    const tKey = at[p.from] ?? sub.start, tPost = at[p.to + 1] ?? tKey + 0.35;
    const k = seg(t, sub.end - 0.22, sub.end + 0.001);
    const yp = style.y ?? 25, cy = H * (1 - (portrait ? yp : yp > 50 ? Math.max(yp, 76) : Math.min(yp, W > H ? 20 : 26)) / 100);
    return {
      g, W, H, s, t, L, R: L + maxW, maxW, cy, sub, style, index, words, at, p, pre, key, post, tKey, tPost,
      accent: style.highlight || '#ffd21f', fade: 1 - k, blurOut: k * 22 * s, from: p.from, to: p.to,
    };
  }

  // ---------- drawing tools ----------
  // blurred text without ctx.filter (slow): draw small then scale up = cheap blur
  const scratch = document.createElement('canvas'), sg = scratch.getContext('2d');
  function paint(t, str, o) {
    t.font = o.font;
    t.letterSpacing = (o.track || 0) + 'px';
    t.textAlign = o.align || 'left';
    t.textBaseline = 'alphabetic';
    if (o.glow) { t.shadowColor = o.glow; t.shadowBlur = o.glowSize || 30; }
    else if (o.shadow !== false && !(o.blur > 0.3)) { t.shadowColor = 'rgba(0,0,0,.55)'; t.shadowBlur = 22 * (o.s || 1); t.shadowOffsetY = 5 * (o.s || 1); }
    if (o.stroke) { t.lineWidth = o.stroke; t.strokeStyle = o.strokeColor || WHITE; t.lineJoin = 'round'; t.strokeText(str, 0, 0); }
    if (o.fill !== null) { t.fillStyle = o.fill || WHITE; t.fillText(str, 0, 0); }
  }
  function text(g, str, o) {
    const alpha = clamp(o.alpha ?? 1);
    if (alpha <= 0.002 || !str) return;
    g.save();
    g.globalAlpha = alpha;
    g.translate(o.x, o.y);
    if (o.rot) g.rotate(o.rot);
    if (o.skew) g.transform(1, 0, o.skew, 1, 0, 0);
    if (o.sx !== undefined || o.sy !== undefined || o.sc !== undefined) g.scale(o.sx ?? o.sc ?? 1, o.sy ?? o.sc ?? 1);
    if (!(o.blur > 0.3)) { paint(g, str, o); g.restore(); return; }
    const size = parseFloat((/([\d.]+)px/.exec(o.font) || [0, 60])[1]);
    g.font = o.font; g.letterSpacing = (o.track || 0) + 'px';
    const w = g.measureText(str).width, pad = o.blur * 1.5 + size * 0.25 + (o.glow ? (o.glowSize || 30) : 0);
    const x0 = (o.align === 'right' ? -w : o.align === 'center' ? -w / 2 : 0) - pad, y0 = -size * 1.05 - pad, bw = w + pad * 2, bh = size * 1.4 + pad * 2;
    const f = clamp(1.6 / o.blur, 0.05, 1), cw = Math.max(2, Math.ceil(bw * f)), ch = Math.max(2, Math.ceil(bh * f));
    if (scratch.width < cw || scratch.height < ch) { scratch.width = Math.max(scratch.width, cw); scratch.height = Math.max(scratch.height, ch); }
    sg.setTransform(1, 0, 0, 1, 0, 0); sg.clearRect(0, 0, cw + 2, ch + 2);
    sg.setTransform(f, 0, 0, f, -x0 * f, -y0 * f);
    sg.save(); paint(sg, str, { ...o, glowSize: (o.glowSize || 30) * f }); sg.restore();
    g.imageSmoothingEnabled = true; g.imageSmoothingQuality = 'high';
    g.drawImage(scratch, 0, 0, cw, ch, x0, y0, bw, bh);
    g.restore();
  }
  const measure = (g, str, font, track = 0) => { g.save(); g.font = font; g.letterSpacing = track + 'px'; const w = g.measureText(str).width; g.restore(); return w; };
  const fitSize = (g, str, font, maxW, max, min) => clamp((max * maxW) / Math.max(1, measure(g, str, font(max))), min, max);
  // small lines: wrapped so they fit
  function wrap(g, words, font, maxW) {
    const lines = [];
    let row = [];
    for (const w of words) {
      if (row.length && measure(g, [...row, w].join(' '), font) > maxW) { lines.push(row); row = []; }
      row.push(w);
    }
    if (row.length) lines.push(row);
    return lines;
  }
  // small words appear one by one as they're spoken
  function smallLines(c, list, offset, font, size, y, o = {}) {
    const { g, t } = c;
    const lines = wrap(g, list, font(size), c.maxW);
    let i = offset;
    for (const row of lines) {
      let x = o.align === 'right' ? c.R - measure(g, row.join(' '), font(size)) : o.align === 'center' ? (c.L + c.R) / 2 - measure(g, row.join(' '), font(size)) / 2 : c.L;
      for (const w of row) {
        const k = outCubic(seg(t, c.at[i] - 0.02, c.at[i] + 0.2));
        if (k > 0) text(g, w, { font: font(size), x, y: y + (1 - k) * 14 * c.s, alpha: k * c.fade, blur: (1 - k) * 8 * c.s + c.blurOut, fill: o.fill, s: c.s });
        x += measure(g, w + ' ', font(size));
        i++;
      }
      y += size * 1.28;
    }
    return y;
  }
  const smallH = (c, list, font, size) => (list.length ? wrap(c.g, list, font(size), c.maxW).length * size * 1.28 : 0);
  const keyStr = (c, upper = true) => (upper ? c.key.join(' ').toUpperCase() : c.key.join(' '));
  const kt = (c, a, b) => seg(c.t, c.tKey + a, c.tKey + b);

  // common layout: small line on top, big key word, small line below
  function stack(c, o) {
    const { s } = c;
    const sz = 46 * s, font = o.small || F.mid, bigFont = o.font || F.big;
    const str = o.str ?? keyStr(c, o.upper !== false);
    const size = o.size ?? fitSize(c.g, str, bigFont, c.maxW * (o.widthK || 1), (o.max || 260) * s, 80 * s);
    const hPre = smallH(c, c.pre, font, sz), hPost = smallH(c, c.post, o.postFont || font, o.postSize || sz);
    const total = hPre + size * 0.95 + (c.post.length ? 26 * s + hPost : 0);
    let y = c.cy - total / 2;
    smallLines(c, c.pre, 0, font, sz, y + sz, o.preOpt || {});
    const base = y + hPre + size * 0.86;
    o.key({ str, size, font: bigFont, x: c.L, y: base });
    if (c.post.length) smallLines(c, c.post, c.to + 1, o.postFont || font, o.postSize || sz, base + 26 * s + (o.postSize || sz), o.postOpt || {});
  }

  // ---------- 20 styles ----------
  const S = {
    blur(c) {
      stack(c, { key: (k) => { const e = outExpo(kt(c, 0, 0.7)); text(c.g, k.str, { font: k.font(k.size), x: k.x, y: k.y, track: (1 - e) * 60 * c.s, sc: 1.15 - 0.15 * e, blur: (1 - e) * 36 * c.s + c.blurOut, alpha: e * c.fade, s: c.s }); } });
    },
    kotak(c) {
      stack(c, { max: 220, widthK: 0.92, key: (k) => {
        const { g } = c, w = measure(g, k.str, k.font(k.size)), wipe = inOut(kt(c, 0, 0.4)), pad = 22 * c.s;
        g.save(); g.globalAlpha = c.fade; g.fillStyle = c.accent;
        g.beginPath(); g.roundRect(k.x - pad, k.y - k.size * 0.92, (w + pad * 2) * wipe, k.size * 1.1, 16 * c.s); g.fill(); g.restore();
        const e = outBack(kt(c, 0.2, 0.55));
        g.save(); g.beginPath(); g.rect(k.x - pad, k.y - k.size * 0.92, (w + pad * 2) * wipe, k.size * 1.1); g.clip();
        text(g, k.str, { font: k.font(k.size), x: k.x, y: k.y + (1 - Math.min(1, e)) * k.size * 0.4, fill: INK, shadow: false, alpha: c.fade, blur: c.blurOut });
        g.restore();
      }, postFont: F.serifB, postSize: 64 * c.s });
    },
    hitung(c) {
      stack(c, { key: (k) => {
        const e = inOut(kt(c, 0, 0.9));
        const str = k.str.replace(/\d[\d.,]*/g, (m) => { const v = Number(m.replace(/[.,]/g, '')); const n = Math.round(v * e); return m.includes('.') || m.includes(',') || v >= 1000 ? n.toLocaleString('id-ID') : String(n); });
        const a = outExpo(kt(c, 0, 0.3));
        text(c.g, str, { font: k.font(k.size), x: k.x, y: k.y, alpha: a * c.fade, sc: 0.9 + 0.1 * a, blur: c.blurOut, s: c.s });
      }, postOpt: { fill: c.accent }, postFont: F.black });
    },
    serif(c) {
      stack(c, { small: F.serif, key: (k) => {
        const { g } = c;
        g.save(); g.beginPath(); g.rect(0, k.y - k.size, c.W, k.size * 1.06); g.clip();
        let x = k.x;
        [...k.str].forEach((ch, i) => {
          const e = outExpo(kt(c, i * 0.04, 0.45 + i * 0.04));
          text(g, ch, { font: k.font(k.size), x, y: k.y + (1 - e) * k.size, alpha: c.fade, blur: c.blurOut, s: c.s });
          x += measure(g, ch, k.font(k.size));
        });
        g.restore();
        const u = inOut(kt(c, 0.35, 0.75)), w = measure(g, k.str, k.font(k.size));
        g.save(); g.globalAlpha = c.fade; g.fillStyle = c.accent; g.fillRect(k.x, k.y + 16 * c.s, w * u, 9 * c.s); g.restore();
      }, postFont: F.bold });
    },
    jatuh(c) {
      stack(c, { max: 320, key: (k) => {
        const { g } = c;
        let x = k.x;
        [...k.str].forEach((ch, i) => {
          const e = seg(c.t, c.tKey + i * 0.07, c.tKey + 0.45 + i * 0.07);
          text(g, ch, { font: k.font(k.size), x, y: k.y - (1 - outBack(e, 2.4)) * 420 * c.s, alpha: Math.min(1, e * 3) * c.fade, rot: (1 - outBack(e)) * ((i % 3) - 1) * 0.25, blur: c.blurOut, s: c.s });
          x += measure(g, ch, k.font(k.size));
        });
      } });
    },
    isi(c) {
      stack(c, { key: (k) => {
        const { g } = c, e = outExpo(kt(c, 0, 0.4)), w = measure(g, k.str, k.font(k.size));
        text(g, k.str, { font: k.font(k.size), x: k.x, y: k.y, fill: null, stroke: 3.5 * c.s, alpha: e * c.fade, blur: c.blurOut, shadow: false });
        const wipe = inOut(kt(c, 0.35, 0.95));
        g.save(); g.beginPath(); g.rect(k.x - 10, k.y - k.size, (w + 20) * wipe, k.size * 1.1); g.clip();
        text(g, k.str, { font: k.font(k.size), x: k.x, y: k.y, fill: c.accent, alpha: c.fade, blur: c.blurOut, s: c.s });
        g.restore();
      }, postFont: F.serifB, postSize: 62 * c.s, postOpt: { align: 'right' } });
    },
    belah(c) {
      // key word from the left, the next word (italic) from the right
      const { g, s } = c, str = keyStr(c), size = fitSize(g, str, F.big, c.maxW, 250 * s, 90 * s);
      const tail = c.post.join(' '), tailSize = 72 * s;
      const hPre = smallH(c, c.pre, F.mid, 46 * s), total = hPre + size * 0.95 + (tail ? tailSize * 1.4 : 0);
      let y = c.cy - total / 2;
      smallLines(c, c.pre, 0, F.mid, 46 * s, y + 46 * s, { align: 'center' });
      const base = y + hPre + size * 0.86, e1 = outExpo(kt(c, 0, 0.5));
      text(g, str, { font: F.big(size), x: c.L - (1 - e1) * 600 * s, y: base, alpha: c.fade, blur: (1 - e1) * 26 * s + c.blurOut, sx: 1 + (1 - e1) * 0.5, s });
      if (tail) {
        const e2 = outExpo(seg(c.t, c.tPost, c.tPost + 0.5));
        text(g, tail, { font: F.serifB(tailSize), x: c.R + (1 - e2) * 600 * s, y: base + tailSize * 1.25, align: 'right', fill: c.accent, alpha: Math.min(1, e2 * 2) * c.fade, blur: (1 - e2) * 20 * s + c.blurOut, s });
        const u = inOut(seg(c.t, c.tPost + 0.2, c.tPost + 0.6));
        g.save(); g.globalAlpha = c.fade; g.strokeStyle = WHITE; g.lineWidth = 4 * s; g.lineCap = 'round';
        g.beginPath(); g.moveTo(c.R, base + tailSize * 1.5); g.lineTo(c.R - c.maxW * 0.55 * u, base + tailSize * 1.5); g.stroke(); g.restore();
      }
    },
    tangga(c) {
      // one word per line, sizes going up and down
      const { g, s } = c;
      const items = c.words.map((w, i) => {
        const isKey = i >= c.from && i <= c.to;
        const font = isKey ? F.big : i % 3 === 1 ? F.serifB : F.bold;
        const str = isKey ? w.toUpperCase() : w;
        const size = isKey ? fitSize(g, str, F.big, c.maxW, 230 * s, 90 * s) : fitSize(g, str, font, c.maxW, (i % 3 === 1 ? 84 : 66) * s, 40 * s);
        return { str, size, font, isKey, i };
      });
      // long sentences: only the last 5 spoken words
      const said = items.filter((it) => c.t >= c.at[it.i] - 0.02);
      const show = said.slice(-5);
      const total = show.reduce((a, it) => a + it.size * (it.font === F.big ? 0.92 : 1.05), 0);
      let y = c.cy - total / 2;
      for (const it of show) {
        y += it.size * (it.font === F.big ? 0.92 : 1.05);
        const e = outExpo(seg(c.t, c.at[it.i], c.at[it.i] + 0.35));
        text(g, it.str, { font: it.font(it.size), x: c.L, y: y + (1 - e) * 36 * s, alpha: e * c.fade, blur: (1 - e) * 16 * s + c.blurOut, fill: it.isKey || it.font === F.serifB ? (it.isKey ? WHITE : c.accent) : WHITE, s });
      }
    },
    stempel(c) {
      stack(c, { font: F.black, upper: true, max: 200, key: (k) => {
        const e = kt(c, 0, 0.28), sc = e < 1 ? 1.7 - 0.7 * outCubic(e) : 1, shake = e >= 1 ? Math.sin((c.t - c.tKey) * 60) * Math.max(0, 1 - (c.t - c.tKey - 0.28) * 5) * 6 * c.s : 0;
        const w = measure(c.g, k.str, k.font(k.size));
        c.g.save(); c.g.translate(k.x + w / 2 + shake, k.y - k.size * 0.35); c.g.rotate(-0.06);
        text(c.g, k.str, { font: k.font(k.size), x: -w / 2, y: k.size * 0.35, sc, alpha: Math.min(1, e * 4) * c.fade, fill: c.accent, stroke: 6 * c.s, strokeColor: INK, blur: c.blurOut, s: c.s });
        c.g.restore();
      } });
    },
    neon(c) {
      stack(c, { small: F.bold, preOpt: { fill: '#dfe8ff' }, key: (k) => {
        const e = outExpo(kt(c, 0, 0.5)), flick = c.t - c.tKey < 0.35 ? (Math.sin((c.t - c.tKey) * 90) > 0 ? 1 : 0.35) : 1;
        const pulse = 0.75 + 0.25 * Math.sin(Math.min(c.t - c.tKey, 1.8) * 6);
        text(c.g, k.str, { font: k.font(k.size), x: k.x, y: k.y, fill: '#fffaf0', glow: c.accent, glowSize: 40 * c.s * pulse, alpha: e * flick * c.fade, blur: c.blurOut });
        text(c.g, k.str, { font: k.font(k.size), x: k.x, y: k.y, fill: null, stroke: 2 * c.s, strokeColor: c.accent, glow: c.accent, glowSize: 12 * c.s, alpha: e * flick * c.fade });
      } });
    },
    kilau(c) {
      stack(c, { key: (k) => {
        const { g } = c, w = measure(g, k.str, k.font(k.size));
        let x = k.x;
        const shine = Math.min(1.3, (c.t - c.tKey) * 0.9) - 0.3;
        [...k.str].forEach((ch, i) => {
          const e = outExpo(kt(c, i * 0.035, 0.4 + i * 0.035));
          g.save();
          const gr = g.createLinearGradient(k.x, 0, k.x + w, 0);
          gr.addColorStop(0, WHITE); gr.addColorStop(clamp(shine - 0.12), WHITE); gr.addColorStop(clamp(shine), c.accent); gr.addColorStop(clamp(shine + 0.12), WHITE); gr.addColorStop(1, WHITE);
          text(g, ch, { font: k.font(k.size), x: x + (1 - e) * 120 * c.s, y: k.y, fill: gr, alpha: e * c.fade, blur: (1 - e) * 10 * c.s + c.blurOut, s: c.s });
          g.restore();
          x += measure(g, ch, k.font(k.size));
        });
      } });
    },
    pil(c) {
      // every word becomes a pill; the key word is a bigger yellow pill
      const { g, s } = c, rows = [];
      let row = [], width = 0;
      const items = c.words.map((w, i) => {
        const isKey = i >= c.from && i <= c.to, size = (isKey ? 78 : 48) * s, font = isKey ? F.black(size) : F.bold(size);
        return { w: isKey ? w.toUpperCase() : w, size, font, isKey, i, width: measure(g, isKey ? w.toUpperCase() : w, font) + size * 0.9 };
      });
      for (const it of items) {
        if (row.length && width + it.width > c.maxW) { rows.push(row); row = []; width = 0; }
        row.push(it); width += it.width + 10 * s;
      }
      if (row.length) rows.push(row);
      const rowH = (r) => Math.max(...r.map((it) => it.size)) * 1.55;
      let y = c.cy - rows.reduce((a, r) => a + rowH(r), 0) / 2;
      for (const r of rows) {
        let x = c.L;
        const h = rowH(r);
        for (const it of r) {
          const e = outBack(seg(c.t, c.at[it.i], c.at[it.i] + 0.3));
          if (e > 0) {
            const cx = x + it.width / 2, cy = y + h / 2;
            g.save(); g.globalAlpha = clamp(e) * c.fade;
            g.translate(cx, cy); g.scale(e, e); g.translate(-cx, -cy);
            g.fillStyle = it.isKey ? c.accent : 'rgba(20,20,24,.72)';
            g.beginPath(); g.roundRect(x, cy - it.size * 0.72, it.width, it.size * 1.44, it.size * 0.72); g.fill();
            g.fillStyle = it.isKey ? INK : WHITE; g.font = it.font; g.textBaseline = 'middle'; g.textAlign = 'center'; g.fillText(it.w, cx, cy + it.size * 0.04);
            g.restore();
          }
          x += it.width + 10 * s;
        }
        y += h;
      }
    },
    miring(c) {
      stack(c, { font: F.black, max: 210, key: (k) => {
        const { g } = c, e = outExpo(kt(c, 0, 0.35)), w = measure(g, k.str, k.font(k.size));
        g.save(); g.globalAlpha = c.fade * (1 - e) * 0.9; g.strokeStyle = c.accent; g.lineWidth = 4 * c.s;
        for (let i = 0; i < 6; i++) { const yy = k.y - k.size * (0.15 + i * 0.13), len = (200 + i * 40) * c.s; g.beginPath(); g.moveTo(k.x - 20 * c.s - len * (1 - e), yy); g.lineTo(k.x - 20 * c.s, yy); g.stroke(); }
        g.restore();
        text(g, k.str, { font: k.font(k.size), x: k.x + (1 - e) * -300 * c.s, y: k.y, skew: -0.22 + 0.1 * e, alpha: Math.min(1, e * 2) * c.fade, blur: (1 - e) * 20 * c.s + c.blurOut, s: c.s });
        const u = inOut(kt(c, 0.2, 0.5));
        g.save(); g.globalAlpha = c.fade; g.fillStyle = c.accent; g.fillRect(k.x, k.y + 14 * c.s, w * 0.35 * u, 12 * c.s); g.restore();
      } });
    },
    tirai(c) {
      stack(c, { small: F.bold, key: (k) => {
        const { g } = c, w = measure(g, k.str, k.font(k.size)), e = inOut(kt(c, 0.1, 0.6)), cx = k.x + w / 2;
        const line = outExpo(kt(c, 0, 0.3));
        g.save(); g.globalAlpha = c.fade; g.fillStyle = c.accent;
        g.fillRect(cx - (w / 2 + 20 * c.s) * line, k.y - k.size * 0.95, (w + 40 * c.s) * line, 4 * c.s);
        g.fillRect(cx - (w / 2 + 20 * c.s) * line, k.y + 12 * c.s, (w + 40 * c.s) * line, 4 * c.s);
        g.restore();
        g.save(); g.beginPath(); g.rect(cx - (w / 2 + 10) * e, k.y - k.size, (w + 20) * e, k.size * 1.1); g.clip();
        text(g, k.str, { font: k.font(k.size), x: k.x, y: k.y, track: (1 - e) * 30 * c.s, alpha: c.fade, blur: c.blurOut, s: c.s });
        g.restore();
      }, preOpt: { align: 'center' }, postOpt: { align: 'center' } });
    },
    bayang(c) {
      // giant faded key word behind, full sentence in front
      const { g, s } = c, str = keyStr(c);
      const huge = fitSize(g, str, F.big, c.W * 1.15, 700 * s, 200 * s), e = outExpo(kt(c, 0, 0.8));
      text(g, str, { font: F.big(huge), x: c.W / 2, y: c.cy + huge * 0.36, align: 'center', fill: null, stroke: 3 * s, strokeColor: 'rgba(255,255,255,.55)', sc: 1.2 - 0.2 * e, alpha: e * c.fade * 0.9, blur: c.blurOut, shadow: false });
      const sz = 62 * s, all = c.words;
      const lines = wrap(g, all, F.black(sz), c.maxW);
      let y = c.cy - (lines.length * sz * 1.25) / 2 + sz, i = 0;
      for (const row of lines) {
        let x = (c.L + c.R) / 2 - measure(g, row.join(' '), F.black(sz)) / 2;
        for (const w of row) {
          const isKey = i >= c.from && i <= c.to, k = outCubic(seg(c.t, c.at[i] - 0.02, c.at[i] + 0.2));
          if (k > 0) text(g, w, { font: F.black(sz), x, y: y + (1 - k) * 12 * s, fill: isKey ? c.accent : WHITE, alpha: k * c.fade, blur: (1 - k) * 8 * s + c.blurOut, s });
          x += measure(g, w + ' ', F.black(sz)); i++;
        }
        y += sz * 1.25;
      }
    },
    stabilo(c) {
      // full sentence, key word highlighted with a marker
      const { g, s } = c, sz = 74 * s, font = F.black(sz);
      const lines = wrap(g, c.words, font, c.maxW);
      let y = c.cy - (lines.length * sz * 1.3) / 2 + sz, i = 0;
      for (const row of lines) {
        let x = c.L;
        for (const w of row) {
          const isKey = i >= c.from && i <= c.to, ww = measure(g, w, font), k = outCubic(seg(c.t, c.at[i] - 0.02, c.at[i] + 0.2));
          if (isKey) {
            const m = inOut(seg(c.t, c.at[i] + 0.05, c.at[i] + 0.4));
            g.save(); g.globalAlpha = 0.92 * c.fade; g.fillStyle = c.accent; g.translate(x - 10 * s, y - sz * 0.8); g.rotate(-0.02);
            g.beginPath(); g.roundRect(0, 0, (ww + 20 * s) * m, sz * 0.98, 8 * s); g.fill(); g.restore();
          }
          if (k > 0) text(g, w, { font, x, y: y + (1 - k) * 12 * s, alpha: k * c.fade, blur: (1 - k) * 8 * s + c.blurOut, fill: isKey ? INK : WHITE, shadow: !isKey, s });
          x += ww + measure(g, ' ', font); i++;
        }
        y += sz * 1.3;
      }
    },
    ombak(c) {
      stack(c, { key: (k) => {
        const { g } = c;
        let x = k.x;
        [...k.str].forEach((ch, i) => {
          const e = outBack(kt(c, i * 0.05, 0.4 + i * 0.05), 2.2), wave = Math.sin((c.t - c.tKey) * 7 - i * 0.6) * 6 * c.s * clamp((c.t - c.tKey - 0.5) * 2) * clamp((2.2 - (c.t - c.tKey)) / 0.6);
          text(g, ch, { font: k.font(k.size), x, y: k.y - wave + (1 - Math.min(1, e)) * 60 * c.s, sc: Math.max(0.01, e), alpha: clamp(e * 2) * c.fade, fill: i % 2 ? c.accent : WHITE, blur: c.blurOut, s: c.s });
          x += measure(g, ch, k.font(k.size));
        });
      } });
    },
    iris(c) {
      stack(c, { key: (k) => {
        const { g } = c, e = outExpo(kt(c, 0, 0.55)), off = (1 - e) * 180 * c.s, mid = k.y - k.size * 0.4;
        g.save(); g.beginPath(); g.rect(0, k.y - k.size, c.W, mid - (k.y - k.size)); g.clip();
        text(g, k.str, { font: k.font(k.size), x: k.x - off, y: k.y, alpha: Math.min(1, e * 2) * c.fade, blur: c.blurOut, s: c.s });
        g.restore();
        g.save(); g.beginPath(); g.rect(0, mid, c.W, k.size); g.clip();
        text(g, k.str, { font: k.font(k.size), x: k.x + off, y: k.y, fill: c.accent, alpha: Math.min(1, e * 2) * c.fade, blur: c.blurOut, s: c.s });
        g.restore();
      } });
    },
    tembak(c) {
      stack(c, { key: (k) => {
        const e = outExpo(kt(c, 0, 0.45)), w = measure(c.g, k.str, k.font(k.size));
        c.g.save(); c.g.translate(k.x + w / 2, k.y - k.size * 0.4);
        text(c.g, k.str, { font: k.font(k.size), x: -w / 2, y: k.size * 0.4, sc: 3.2 - 2.2 * e, alpha: Math.min(1, e * 1.6) * c.fade, blur: (1 - e) * 30 * c.s + c.blurOut, s: c.s });
        c.g.restore();
        if (e < 1 && c.t >= c.tKey) { c.g.save(); c.g.globalAlpha = (1 - e) * 0.5 * c.fade; c.g.fillStyle = WHITE; c.g.fillRect(0, 0, c.W, c.H); c.g.restore(); }
      } });
    },
    kutip(c) {
      // big quote mark, elegant italic sentence, bold key word
      const { g, s } = c, sz = 70 * s;
      const lines = wrap(g, c.words, F.serif(sz), c.maxW - 30 * s);
      const total = lines.length * sz * 1.3 + 110 * s;
      const q = outBack(seg(c.t, c.sub.start, c.sub.start + 0.4));
      let y = c.cy - total / 2 + sz + 110 * s;
      text(g, '“', { font: F.serifB(240 * s), x: c.L + 20 * s, y: y - sz + 80 * s, fill: c.accent, sc: Math.max(0.01, q), alpha: clamp(q) * c.fade, blur: c.blurOut, s });
      let i = 0;
      for (const row of lines) {
        let x = c.L + 40 * s;
        for (const w of row) {
          const isKey = i >= c.from && i <= c.to, font = isKey ? F.big(sz * 1.15) : F.serif(sz);
          const k = outCubic(seg(c.t, c.at[i] - 0.02, c.at[i] + 0.25));
          if (k > 0) text(g, isKey ? w.toUpperCase() : w, { font, x, y: y + (1 - k) * 12 * s, fill: isKey ? c.accent : WHITE, alpha: k * c.fade, blur: (1 - k) * 8 * s + c.blurOut, s });
          x += measure(g, (isKey ? w.toUpperCase() : w) + ' ', font); i++;
        }
        y += sz * 1.3;
      }
    },
  };

  function busy(sub, t, index, style) {
    const p = Kinetik.parse(sub.text), at = timing(sub, p.words.length), tKey = at[p.from] ?? sub.start;
    if (t < sub.start + 0.55 || t > sub.end - 0.26) return true;
    if (t >= tKey - 0.03 && t < tKey + (['neon', 'kilau', 'ombak'].includes(pick(sub, index, style)) ? 2.3 : 1.3)) return true;
    return at.some((a) => t >= a - 0.03 && t < a + 0.7);
  }
  function draw(g, W, H, sub, t, style, index) {
    if (t < sub.start - 0.001 || t > sub.end + 0.001) return;
    const c = setup(g, W, H, sub, t, style, index);
    if (!c.words.length) return;
    g.save();
    S[pick(sub, index, style)](c);
    g.restore();
  }
  const fonts = ['400 40px Anton', 'italic 400 40px "Playfair Display"', 'italic 700 40px "Playfair Display"', '900 40px Montserrat', '800 40px Montserrat', '500 40px Montserrat'];
  const ready = () => Promise.all(fonts.map((f) => document.fonts.load(f)));
  return { LIST, KEYS, draw, pick, ready, busy };
})();
