// Shapes: rectangle, circle, star, arrow, bubble... with color, gradient, transparency, outline, shadow.
// Drawn on the same canvas as the text, so preview = export.
const Bentuk = (() => {
  const TYPES = [
    ['kotak', _t("Rectangle")], ['bulat', _t("Rounded rectangle")], ['kapsul', _t("Capsule")], ['lingkaran', _t("Circle")], ['segitiga', _t("Triangle")],
    ['ketupat', _t("Diamond")], ['segilima', _t("Pentagon")], ['segienam', _t("Hexagon")], ['bintang', _t("Star")], ['hati', _t("Heart")],
    ['panah', _t("Arrow")], ['garis', _t("Line")], ['plus', 'Plus'], ['gelembung', _t("Chat bubble")], ['cincin', _t("Ring")],
  ];
  const NAMES = Object.fromEntries(TYPES);
  // starting values for each shape from the menu
  const PRESET = {
    kotak: { w: 60, h: 34, fill: { mode: 'solid', c1: '#7c5cff', a1: 100 } },
    bulat: { w: 70, h: 18, radius: 40, fill: { mode: 'solid', c1: '#000000', a1: 55 } },
    kapsul: { w: 56, h: 11, fill: { mode: 'linear', c1: '#ff5a36', a1: 100, c2: '#ffd21f', a2: 100, angle: 0 } },
    lingkaran: { w: 36, h: 36, fill: { mode: 'radial', c1: '#ffffff', a1: 90, c2: '#7c5cff', a2: 100 } },
    segitiga: { w: 34, h: 30, fill: { mode: 'solid', c1: '#ffd21f', a1: 100 } },
    ketupat: { w: 30, h: 36, fill: { mode: 'solid', c1: '#35e08a', a1: 100 } },
    segilima: { w: 34, h: 34, fill: { mode: 'solid', c1: '#3df5ff', a1: 100 } },
    segienam: { w: 34, h: 34, fill: { mode: 'linear', c1: '#6842f5', a1: 100, c2: '#ff8fb1', a2: 100, angle: 45 } },
    bintang: { w: 34, h: 34, fill: { mode: 'solid', c1: '#ffd21f', a1: 100 } },
    hati: { w: 32, h: 30, fill: { mode: 'solid', c1: '#ff3b5c', a1: 100 } },
    panah: { w: 40, h: 22, fill: { mode: 'solid', c1: '#ffffff', a1: 100 } },
    garis: { w: 60, h: 1.2, fill: { mode: 'solid', c1: '#ffffff', a1: 100 } },
    plus: { w: 26, h: 26, fill: { mode: 'solid', c1: '#ffffff', a1: 100 } },
    gelembung: { w: 64, h: 28, radius: 30, fill: { mode: 'solid', c1: '#ffffff', a1: 100 }, stroke: { color: '#000000', alpha: 100, width: 0 } },
    cincin: { w: 36, h: 36, fill: { mode: 'none', c1: '#ffffff', a1: 100 }, stroke: { color: '#ffffff', alpha: 100, width: 14 } },
  };
  // ready-made gradients, including ones that fade to transparent
  const GRADIENTS = [
    [_t("Sunset"), { mode: 'linear', c1: '#ff5a36', a1: 100, c2: '#ffd21f', a2: 100, angle: 0 }],
    [_t("Purple"), { mode: 'linear', c1: '#6842f5', a1: 100, c2: '#ff8fb1', a2: 100, angle: 45 }],
    [_t("Ocean"), { mode: 'linear', c1: '#0ea5e9', a1: 100, c2: '#35e08a', a2: 100, angle: 90 }],
    [_t("Night"), { mode: 'linear', c1: '#111827', a1: 100, c2: '#4338ca', a2: 100, angle: 90 }],
    [_t("Black fade"), { mode: 'linear', c1: '#000000', a1: 0, c2: '#000000', a2: 85, angle: 90 }],
    [_t("White fade"), { mode: 'linear', c1: '#ffffff', a1: 0, c2: '#ffffff', a2: 90, angle: 90 }],
    [_t("Highlight"), { mode: 'radial', c1: '#ffffff', a1: 70, c2: '#ffffff', a2: 0 }],
    [_t("Dark glass"), { mode: 'solid', c1: '#000000', a1: 45 }],
  ];
  const ANIM_IN = [['none', _t("None")], ['fade', _t("Fade in")], ['pop', 'Pop'], ['geser', _t("Slide up from bottom")], ['lebar', _t("Expand")]];
  const ANIM_OUT = [['none', _t("None")], ['fade', _t("Fade out")], ['pop', _t("Shrink")]];
  const IN = 0.35, OUT = 0.3;

  function make(type, start, end) {
    const p = PRESET[type] || PRESET.kotak;
    return {
      id: 's' + Date.now().toString(36) + Math.random().toString(36).slice(2, 5), type, start, end, x: 50, y: 50, rot: 0, opacity: 100, radius: p.radius ?? 20, lock: type === 'lingkaran' || type === 'bintang' || type === 'cincin',
      w: p.w, h: p.h, fill: { mode: 'solid', c1: '#ffffff', a1: 100, c2: '#7c5cff', a2: 100, angle: 90, ...p.fill },
      stroke: { color: '#ffffff', alpha: 100, width: 0, ...p.stroke }, shadow: { on: false, color: '#000000', alpha: 50, blur: 24, dy: 10 }, in: 'pop', out: 'fade',
    };
  }

  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const ease = (k) => 1 - Math.pow(1 - k, 3);
  function rgba(hex, a) {
    const h = String(hex || '#000000').replace('#', '');
    const n = parseInt(h.length === 3 ? h.split('').map((c) => c + c).join('') : h, 16) || 0;
    return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${clamp(a ?? 100, 0, 100) / 100})`;
  }

  function polygon(g, n, w, h, inner) {
    const pts = inner ? n * 2 : n;
    for (let i = 0; i < pts; i++) {
      const a = -Math.PI / 2 + (i * Math.PI * 2) / pts, r = inner && i % 2 ? inner : 1;
      const x = Math.cos(a) * r * w / 2, y = Math.sin(a) * r * h / 2;
      if (i) g.lineTo(x, y); else g.moveTo(x, y);
    }
    g.closePath();
  }
  // shape path centered at (0,0)
  function path(g, s, w, h) {
    const r = Math.min(w, h) * clamp(s.radius ?? 20, 0, 100) / 200;
    g.beginPath();
    switch (s.type) {
      case 'bulat': g.roundRect(-w / 2, -h / 2, w, h, r); break;
      case 'kapsul': g.roundRect(-w / 2, -h / 2, w, h, Math.min(w, h) / 2); break;
      case 'lingkaran': case 'cincin': g.ellipse(0, 0, w / 2, h / 2, 0, 0, Math.PI * 2); break;
      case 'segitiga': g.moveTo(0, -h / 2); g.lineTo(w / 2, h / 2); g.lineTo(-w / 2, h / 2); g.closePath(); break;
      case 'ketupat': polygon(g, 4, w, h); break;
      case 'segilima': polygon(g, 5, w, h); break;
      case 'segienam': polygon(g, 6, w, h); break;
      case 'bintang': polygon(g, 5, w, h, 0.45); break;
      case 'hati':
        g.moveTo(0, h * 0.5);
        g.bezierCurveTo(-w * 0.6, h * 0.05, -w * 0.5, -h * 0.55, 0, -h * 0.22);
        g.bezierCurveTo(w * 0.5, -h * 0.55, w * 0.6, h * 0.05, 0, h * 0.5); g.closePath(); break;
      case 'panah': {
        const sh = h * 0.38, hx = w / 2 - Math.min(w * 0.45, h * 0.9);
        g.moveTo(-w / 2, -sh / 2); g.lineTo(hx, -sh / 2); g.lineTo(hx, -h / 2); g.lineTo(w / 2, 0); g.lineTo(hx, h / 2); g.lineTo(hx, sh / 2); g.lineTo(-w / 2, sh / 2); g.closePath(); break;
      }
      case 'plus': {
        const t = Math.min(w, h) / 3;
        g.moveTo(-t / 2, -h / 2); g.lineTo(t / 2, -h / 2); g.lineTo(t / 2, -t / 2); g.lineTo(w / 2, -t / 2); g.lineTo(w / 2, t / 2); g.lineTo(t / 2, t / 2);
        g.lineTo(t / 2, h / 2); g.lineTo(-t / 2, h / 2); g.lineTo(-t / 2, t / 2); g.lineTo(-w / 2, t / 2); g.lineTo(-w / 2, -t / 2); g.lineTo(-t / 2, -t / 2); g.closePath(); break;
      }
      case 'gelembung': {
        const bh = h * 0.8, top = -h / 2;
        g.roundRect(-w / 2, top, w, bh, Math.min(r, bh / 2));
        g.moveTo(-w * 0.28, top + bh - 1); g.lineTo(-w * 0.36, h / 2); g.lineTo(-w * 0.12, top + bh - 1); g.closePath(); break;
      }
      default: g.rect(-w / 2, -h / 2, w, h);
    }
  }

  function paint(g, s, w, h) {
    const f = s.fill || {};
    if (f.mode === 'linear') {
      const a = ((f.angle ?? 90) * Math.PI) / 180, len = (Math.abs(Math.cos(a)) * w + Math.abs(Math.sin(a)) * h) / 2;
      const gr = g.createLinearGradient(-Math.cos(a) * len, -Math.sin(a) * len, Math.cos(a) * len, Math.sin(a) * len);
      gr.addColorStop(0, rgba(f.c1, f.a1)); gr.addColorStop(1, rgba(f.c2, f.a2));
      return gr;
    }
    if (f.mode === 'radial') {
      const gr = g.createRadialGradient(0, 0, 0, 0, 0, Math.max(w, h) / 2);
      gr.addColorStop(0, rgba(f.c1, f.a1)); gr.addColorStop(1, rgba(f.c2, f.a2));
      return gr;
    }
    return f.mode === 'none' ? null : rgba(f.c1, f.a1);
  }

  // size in pixels: width & height are both a percentage of the video width, so circles stay round
  function box(s, W, H) {
    return { cx: (s.x / 100) * W, cy: (s.y / 100) * H, w: Math.max(1, (s.w / 100) * W), h: Math.max(1, (s.h / 100) * W) };
  }

  function draw(g, W, H, s, t) {
    if (t < s.start || t >= s.end) return;
    const k = Math.min(W, H) / 1080;
    const a = s.in && s.in !== 'none' ? ease(clamp((t - s.start) / IN, 0, 1)) : 1;
    const b = s.out && s.out !== 'none' ? ease(clamp((s.end - t) / OUT, 0, 1)) : 1;
    let { cx, cy, w, h } = box(s, W, H);
    let alpha = clamp(s.opacity ?? 100, 0, 100) / 100, sx = 1, sy = 1;
    if (s.in === 'fade') alpha *= a;
    if (s.in === 'pop') { const p = a < 1 ? 0.6 + 0.4 * a + Math.sin(a * Math.PI) * 0.12 : 1; sx *= p; sy *= p; alpha *= Math.min(1, a * 2); }
    if (s.in === 'geser') { cy += (1 - a) * H * 0.08; alpha *= a; }
    if (s.in === 'lebar') sx *= Math.max(0.001, a);
    if (s.out === 'fade') alpha *= b;
    if (s.out === 'pop') { sx *= 0.6 + 0.4 * b; sy *= 0.6 + 0.4 * b; alpha *= b; }
    if (alpha <= 0.002) return;
    g.save();
    g.globalAlpha = alpha;
    g.translate(cx, cy);
    g.rotate(((s.rot || 0) * Math.PI) / 180);
    g.scale(sx, sy);
    if (s.shadow?.on) {
      g.shadowColor = rgba(s.shadow.color, s.shadow.alpha);
      g.shadowBlur = (s.shadow.blur ?? 24) * k;
      g.shadowOffsetY = (s.shadow.dy ?? 10) * k;
    }
    path(g, s, w, h);
    const fill = paint(g, s, w, h);
    if (fill) { g.fillStyle = fill; g.fill(); g.shadowColor = 'transparent'; }
    const st = s.stroke || {};
    if (st.width > 0) {
      g.lineWidth = st.width * k; g.lineJoin = 'round';
      g.strokeStyle = rgba(st.color, st.alpha);
      g.stroke();
    }
    g.restore();
  }

  // is it animating? (if not, the export frame can just be repeated)
  const moving = (s, t) => (s.in && s.in !== 'none' && t - s.start < IN) || (s.out && s.out !== 'none' && s.end - t < OUT);

  // sample drawing for the menu button
  function icon(type, size = 56) {
    const cv = document.createElement('canvas');
    cv.width = cv.height = size * 2;
    const s = make(type, 0, 10);
    const g = cv.getContext('2d');
    const k = 1.6 / Math.max(s.w, s.h * (type === 'garis' ? 6 : 1));
    Object.assign(s, { in: 'none', out: 'none', w: s.w * k * 50, h: Math.max(s.h * k * 50, type === 'garis' ? 4 : 0) });
    if (s.fill.mode === 'solid' && s.fill.a1 < 80) s.fill.a1 = 80;
    if (type === 'gelembung') s.stroke = { color: '#000000', alpha: 30, width: 6 };
    draw(g, cv.width, cv.height, s, 5);
    cv.style.width = cv.style.height = size + 'px';
    return cv;
  }

  return { TYPES, NAMES, PRESET, GRADIENTS, ANIM_IN, ANIM_OUT, make, draw, moving, box, icon, rgba };
})();
