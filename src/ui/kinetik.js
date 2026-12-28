// "Dynamic Premium" text: one drawing engine for the preview and the export
const Kinetik = (() => {
  const LAYOUTS = [['stack', _t("Stack")], ['blok', _t("Color block")], ['script', _t("Script accent")], ['zigzag', 'Zig-zag'], ['sapuan', _t("Brush stroke")], ['angka', _t("Big number")]];
  const STOP = new Set(('yang dan di ke dari ini itu untuk dengan atau juga sudah akan bisa ada kita kamu saya aku kalian mereka dia nya jadi buat pada dalam adalah agar supaya karena kalau jika tapi tetapi namun lebih sangat banget aja saja lagi belum tidak gak nggak bukan jangan sebagai oleh para setiap semua seperti saat ketika sampai hanya masih telah sedang mau harus dapat yuk ayo nih sih dong kok pun lah kah the a an and or to of in on for is are was be with that this it you your we i as at so if but not were been my me our they them he she his her its just like really very what when where which who will would can could about from than then there these those also only some more much do does did have has had').split(' '));
  const clean = (w) => w.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');

  // key word: the one marked with *asterisks*, otherwise a number, then the longest word
  function parse(text) {
    let inside = false;
    const words = String(text).split(/\s+/).filter(Boolean).map((raw) => {
      const opens = raw.startsWith('*'), closes = /\*[.,!?;:]*$/.test(raw) && (raw.length > 1);
      const key = inside || opens;
      if (opens) inside = true;
      if (closes) inside = false;
      return { text: raw.replace(/\*/g, ''), key };
    }).filter((w) => w.text);
    let from = words.findIndex((w) => w.key), to = from;
    if (from >= 0) { while (words[to + 1]?.key) to++; } else {
      let best = 0;
      const score = (w) => (/\d/.test(w.text) ? 100 : 0) + (STOP.has(clean(w.text)) ? 0 : clean(w.text).length);
      words.forEach((w, i) => { if (score(w) >= score(words[best])) best = i; });
      from = to = best;
      const next = words[to + 1];
      if (next && !STOP.has(clean(next.text)) && (words[from].text + next.text).length <= 13 && !/[.,!?]$/.test(words[from].text)) to++;
    }
    return { words, from, to };
  }

  // automatic variety: not the same as the previous sentence
  function pickLayout(sub, index) {
    if (sub.variant && sub.variant !== 'auto') return sub.variant;
    const p = parse(sub.text);
    if (p.words.slice(p.from, p.to + 1).some((w) => /\d/.test(w.text))) return 'angka';
    const order = ['stack', 'blok', 'zigzag', 'script', 'blok', 'sapuan'];
    return order[(index + (sub.seed || 0)) % order.length];
  }

  const clamp = (x) => Math.max(0, Math.min(1, x));
  const out = (x) => 1 - Math.pow(1 - clamp(x), 3);
  const font = (kind, size) => kind === 'script' ? `400 ${size}px "Great Vibes"` : `${{ light: 400, mid: 500, bold: 800 }[kind]} ${size}px "Montserrat"`;

  // line layout: [{words:[{text, order}], kind, size, dx, box, swoosh}]
  function compose(sub, index) {
    const { words, from, to } = parse(sub.text);
    const layout = pickLayout(sub, index);
    const tagged = words.map((w, order) => ({ text: w.text, order }));
    let before = tagged.slice(0, from), key = tagged.slice(from, to + 1), after = tagged.slice(to + 1);
    const lines = [];
    const small = (list, extra = {}) => {
      let row = [];
      const L = list.map((x) => x.text).join(' ').length, limit = L <= 25 ? 25 : Math.ceil(L / Math.ceil(L / 25)) + 4;
      for (const w of list) {
        if (row.length && [...row, w].map((x) => x.text).join(' ').length > limit) { lines.push({ words: row, kind: 'light', size: 54, ...extra }); row = []; }
        row.push(w);
      }
      if (row.length) lines.push({ words: row, kind: 'light', size: 54, ...extra });
    };
    const big = { words: key, kind: 'bold', size: layout === 'angka' ? 230 : 100, key: true };
    if (layout === 'blok' || layout === 'angka') big.box = layout === 'blok';
    if (layout === 'sapuan') big.swoosh = true;
    let accent = null;
    if (layout === 'script' && after.length) { accent = after[after.length - 1]; after = after.slice(0, -1); }
    small(before, layout === 'zigzag' ? { dx: -110 } : {});
    lines.push(big);
    small(after, layout === 'zigzag' ? { dx: 110 } : {});
    if (accent) lines.push({ words: [accent], kind: 'script', size: 112, dx: 120, lift: 6 });
    else if (layout === 'script') lines[lines.length - 1].swoosh = true;
    return { lines, layout, count: words.length };
  }

  const usePro = (sub, style) => Gaya.KEYS.includes(sub.variant) || (style.preset === 'pro' && !LAYOUTS.some(([k]) => k === sub.variant));
  // intro animation length; after that the picture is still (used during export)
  const introTime = (sub, style = {}) => usePro(sub, style) ? sub.end - sub.start : style.preset === 'klinik' ? Math.min(sub.end - sub.start, (sub.end - sub.start) * 0.75 + 0.2) : Math.min(sub.end - sub.start, Math.max(0.6, (sub.end - sub.start) * 0.6) + 0.45);

  function card(g, W, H) {
    g.fillStyle = '#f7f6f4'; g.fillRect(0, 0, W, H);
    g.save(); g.filter = `blur(${W * 0.045}px)`; g.fillStyle = 'rgba(90,90,100,.16)';
    g.translate(W / 2, H / 2); g.rotate(-0.62);
    for (const [y, h] of [[-H * 0.42, H * 0.09], [-H * 0.2, H * 0.05], [H * 0.34, H * 0.12]]) g.fillRect(-H, y, H * 2, h);
    g.restore();
  }

  // "Warm Yellow" style: big yellow key word, small white other words, appearing one by one
  function klinik(g, W, H, sub, t, style) {
    const s = Math.min(W, H) / 1080 * (style.size || 5.8) / 5.8;
    const words = String(sub.text).replace(/\*/g, '').toUpperCase().split(/\s+/).filter(Boolean);
    const rows = [];
    for (let i = 0, half = Math.ceil(words.length / Math.ceil(words.length / 3)); i < words.length; i += half) rows.push(words.slice(i, i + half));
    const yellow = style.highlight || '#ffd21f', step = (sub.end - sub.start) * 0.7 / Math.max(1, words.length);
    const local = t - sub.start;
    g.save();
    g.textBaseline = 'alphabetic'; g.textAlign = 'left';
    let y = H * (1 - (style.y ?? 25) / 100) - rows.length * 90 * s, order = 0;
    rows.forEach((row, r) => {
      const parts = row.map((text, i) => ({ text, size: (i === 0 ? 82 : r % 2 ? 62 : 48) * s, fill: i ? '#ffffff' : yellow, box: i === 0 && r % 2 === 1 }));
      const measure = () => {
        for (const p of parts) { g.font = font('bold', p.size); g.letterSpacing = '0px'; p.w = g.measureText(p.text).width + (p.box ? 24 * s : 0); }
        return parts.reduce((a, p) => a + p.w, 0) + 16 * s * (parts.length - 1);
      };
      let width = measure();
      const max = W * 0.8;
      if (width > max) { for (const p of parts) p.size *= max / width; width = measure(); }
      let x = (W - width) / 2;
      for (const p of parts) {
        const k = out((local - order++ * step) / 0.18);
        if (k > 0) {
          g.save();
          g.globalAlpha = k; g.font = font('bold', p.size);
          g.translate(x + p.w / 2, y - p.size * 0.35); g.scale(0.7 + 0.3 * k, 0.7 + 0.3 * k); g.translate(-p.w / 2, p.size * 0.35);
          g.shadowColor = 'rgba(0,0,0,.65)'; g.shadowBlur = 16 * s; g.shadowOffsetY = 4 * s;
          if (p.box) { g.fillStyle = yellow; g.fillRect(0, -p.size * 0.88, p.w, p.size * 1.12); g.shadowColor = 'transparent'; }
          g.fillStyle = p.box ? '#141414' : p.fill;
          g.fillText(p.text, p.box ? 12 * s : 0, 0);
          g.restore();
        }
        x += p.w + 16 * s;
      }
      y += 92 * s;
    });
    g.restore();
  }

  function draw(g, W, H, sub, t, style, index) {
    if (usePro(sub, style)) return Gaya.draw(g, W, H, sub, t, style, index);
    if (style.preset === 'klinik' && !sub.card) return klinik(g, W, H, sub, t, style);
    const s = Math.min(W, H) / 1080 * (style.size || 5.8) / 5.8;
    const local = t - sub.start, dur = sub.end - sub.start;
    const { lines, layout, count } = compose(sub, index);
    const accent = style.highlight || '#d90416';
    const step = Math.min(0.22, Math.max(0.6, dur * 0.6) / Math.max(1, count));
    const onCard = !!sub.card;
    const ink = onCard ? '#17171a' : (style.color || '#ffffff');
    g.save();
    if (onCard) card(g, W, H);
    g.textBaseline = 'alphabetic'; g.textAlign = 'left';

    const maxW = W * (H > W ? 0.78 : 0.8);
    const laid = lines.map((line) => {
      let size = line.size * s;
      const measure = () => {
        g.font = font(line.kind, size); g.letterSpacing = line.kind === 'bold' ? `${-size * 0.03}px` : '0px';
        const widths = line.words.map((w) => g.measureText(w.text).width);
        const space = g.measureText(' ').width;
        return { widths, space, width: widths.reduce((a, b) => a + b, 0) + space * (widths.length - 1) };
      };
      let m = measure();
      if (m.width > maxW) { size *= maxW / m.width; m = measure(); }
      const height = size * (line.kind === 'bold' ? (line.box ? 1.3 : 1.04) : line.kind === 'script' ? 0.8 : 1.22);
      return { ...line, ...m, size, height };
    });
    const total = laid.reduce((a, l) => a + l.height, 0);
    const center = onCard ? H * 0.5 : H * (1 - (style.y ?? 25) / 100) - total / 2;
    let y = center - total / 2;

    for (const line of laid) {
      const baseline = y + line.height * 0.8 - (line.lift || 0) * s;
      let x = W / 2 - line.width / 2 + (line.dx || 0) * s;
      x = Math.max(W * 0.08, Math.min(x, W * 0.92 - line.width));
      const appear = line.words[0].order * step;
      if (line.box) {
        const p = out((local - appear) / 0.3), pad = line.size * 0.18;
        g.fillStyle = accent; g.shadowColor = 'rgba(0,0,0,.35)'; g.shadowBlur = 24 * s; g.shadowOffsetY = 6 * s;
        g.fillRect(x - pad, baseline - line.size * 0.86, (line.width + pad * 2) * p, line.size * 1.1);
      }
      if (line.swoosh) {
        const p = out((local - appear - 0.15) / 0.4);
        g.shadowColor = 'transparent'; g.strokeStyle = accent; g.lineCap = 'round';
        for (let k = 0; k < 2; k++) {
          g.lineWidth = (9 - k * 4) * s; g.beginPath();
          for (let i = 0; i <= 30 * p; i++) {
            const u = i / 30, px = x - 20 * s + (line.width + 40 * s) * u, py = baseline + (30 + k * 10) * s - Math.sin(u * Math.PI) * 22 * s - u * 8 * s;
            if (i) g.lineTo(px, py); else g.moveTo(px, py);
          }
          g.stroke();
        }
      }
      line.words.forEach((w, i) => {
        const p = out((local - w.order * step) / 0.32);
        if (p > 0) {
          g.save();
          g.globalAlpha = p;
          if (p < 0.98) g.filter = `blur(${(1 - p) * 10 * s}px)`;
          g.font = font(line.kind, line.size); g.letterSpacing = line.kind === 'bold' ? `${-line.size * 0.03}px` : '0px';
          const dy = (1 - p) * 26 * s;
          if (!onCard) { g.shadowColor = 'rgba(0,0,0,.6)'; g.shadowBlur = 18 * s; g.shadowOffsetY = 3 * s; }
          else if (line.key) { g.shadowColor = 'rgba(0,0,0,.28)'; g.shadowBlur = 20 * s; g.shadowOffsetX = 8 * s; g.shadowOffsetY = 14 * s; }
          if (layout === 'angka' && line.key) {
            // 3D bold: stacked layers
            g.fillStyle = '#5c0109';
            for (let d = 10; d > 0; d--) g.fillText(w.text, x + d * s, baseline + dy + d * s);
            g.shadowColor = 'transparent';
            const gr = g.createLinearGradient(0, baseline - line.size * 0.75, 0, baseline);
            gr.addColorStop(0, '#ff3b47'); gr.addColorStop(1, accent);
            g.fillStyle = gr;
          } else if (line.box) g.fillStyle = '#ffffff';
          else if (onCard && line.kind === 'script') g.fillStyle = accent;
          else g.fillStyle = ink;
          g.fillText(w.text, x, baseline + dy);
          g.restore();
        }
        x += line.widths[i] + line.space;
      });
      y += line.height;
    }
    g.restore();
  }

  const ready = () => Promise.all([...['light', 'mid', 'bold', 'script'].map((k) => document.fonts.load(font(k, 40))), Gaya.ready()]);
  return { LAYOUTS, parse, compose, pickLayout, introTime, draw, ready, usePro };
})();
