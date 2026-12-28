// ClipAI's own icon set, drawn to match the logo: a soft rounded-square layer
// in the back (class "b"), a solid/thick-line shape in front.
// 24x24 grid. Class "s" = stroke, "bs" = back-layer stroke, "n" = contrasting color cut.
const Ikon = (() => {
  const tile = (x, y, w, h, r = 3.5) => `<rect class="b" x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/>`;
  const dot = (x, y, r) => `<circle cx="${x}" cy="${y}" r="${r}"/>`;
  const box = (x, y, w, h, r = 2) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/>`;
  const line = (d) => `<path class="s" d="${d}"/>`;
  const fill = (d) => `<path class="f" d="${d}"/>`;
  const play = (x, y, w, h) => `<path class="f" d="M${x} ${y}L${x + w} ${y + h / 2}L${x} ${y + h}Z"/>`;
  const spark = (x, y, r) => fill(`M${x} ${y - r}Q${x} ${y} ${x + r} ${y}Q${x} ${y} ${x} ${y + r}Q${x} ${y} ${x - r} ${y}Q${x} ${y} ${x} ${y - r}Z`);

  const SET = {
    // left tabs
    media: tile(2, 2, 14, 14, 4) + box(8, 8, 14, 14, 4) + '<path class="n" d="M13 11.800000000000001L18.200000000000003 15L13 18.200000000000003Z"/>',
    klip: tile(2, 5, 20, 14, 5) + line('M5.500000000000001 10v4M9 7.500000000000001v9') + line('M12.5 10v4') + play(15, 8, 6, 8),
    audio: tile(9, 2, 13, 13, 4) + dot(7, 18, 3.4) + dot(17.5, 16, 3.4) + line('M9.4 18V6.500000000000001L19.9 4.5V16'),
    teks: tile(2, 2, 15, 15, 4) + fill('M8 8h13a1.5 1.5 0 010 3h-5v9.500000000000002a1.5 1.5 0 01-3 0V11H8a1.5 1.5 0 010-3Z'),
    transisi: tile(2, 3, 12, 14, 3.5) + box(10, 7, 12, 14, 3.5) + '<path class="ns" d="M13 14h6M16.500000000000004 11.5L19 14l-2.5 2.5"/>',
    efek: tile(3, 8, 13, 13, 4) + spark(14, 10, 8) + spark(6, 6, 3.5),
    bentuk: tile(2, 2, 12, 12, 3.5) + dot(16, 16, 6) + '<path class="n" d="M16 11.8L19.6 18.3H12.4Z"/>',
    folder: tile(2, 4, 20, 16, 4) + fill('M5 9.5a1.5 1.5 0 011.5-1.5h3.2l1.6 1.8h6.2a1.5 1.5 0 011.5 1.5v5.2a1.5 1.5 0 01-1.5 1.5h-11A1.5 1.5 0 015 16.5Z'),
    unggah: tile(3, 11, 18, 11, 4) + line('M12 15V4.5M7.5 9L12 4.5L16.5 9'),
    unduh: tile(3, 3, 18, 18, 5) + line('M12 5v10.5M7.5 11L12 15.5L16.5 11') + line('M6 19.5h12'),
    putar: tile(4, 4, 16, 16, 5) + line('M17 7.5A6.5 6.5 0 1018.5 13') + fill('M15 4.5h4.5V9Z'),
    kunci: tile(3, 10, 18, 12, 4) + line('M8 10.5V8a4 4 0 018 0v2.5') + dot(12, 16, 1.6),
    mata: tile(2, 6, 20, 12, 6) + line('M3.5 12S7 6.5 12 6.5 20.5 12 20.5 12 17 17.5 12 17.5 3.5 12 3.5 12Z') + dot(12, 12, 2.6),
    suara: tile(11, 4, 11, 16, 4) + fill('M4 9.5h3.5L12 5.5v13L7.5 14.5H4Z') + line('M15.5 9a4 4 0 010 6M18 6.5a7.5 7.5 0 010 11'),
    // header
    baru: tile(2, 2, 14, 14, 4) + box(8, 8, 14, 14, 4) + '<path class="ns" d="M15 11.500000000000002v7M11.500000000000002 15h7"/>',
    pengaturan: tile(2, 2, 20, 20, 6) + line('M5.500000000000001 8h13M5.500000000000001 16h13') + dot(9, 8, 2.8) + dot(15, 16, 2.8),
    tema: tile(9, 2, 13, 13, 4) + fill('M11.500000000000002 4.500000000000001A9 9 0 1019.500000000000004 16.5A7.5 7.500000000000001 0 0111.500000000000002 4.500000000000001Z'),
    export: tile(3, 11, 18, 11, 4) + line('M12 15V4.500000000000001M7.500000000000001 8.5L12 4l4.500000000000001 4.500000000000001') + line('M7 18h10'),
    // media & audio
    impor: tile(3, 11, 18, 11, 4) + line('M12 3v11M7.500000000000001 10L12 14.500000000000002L16.5 10') + line('M7 18h10'),
    tambah: tile(3, 3, 14, 14, 4) + line('M13 7v12M7 13h12'),
    tutup: tile(3, 3, 14, 14, 4) + line('M8.5 8.5l9 9M17.5 8.5l-9 9'),
    // transport
    awal: box(4, 5.5, 3.2, 13, 1.4) + '<path class="f" d="M20 6L10 12L20 18Z"/>',
    akhir: box(16.8, 5.5, 3.2, 13, 1.4) + play(4, 6, 10, 12),
    mundur: '<path class="f" d="M14 6L5 12L14 18Z"/>' + box(16.4, 6, 3, 12, 1.4),
    maju: play(10, 6, 9, 12) + box(4.6, 6, 3, 12, 1.4),
    play: play(8, 5, 11.5, 14),
    jeda: box(6.5, 5, 4, 14, 1.6) + box(13.5, 5, 4, 14, 1.6),
    // timeline toolbar
    undo: tile(8, 9, 14, 13, 4) + line('M8.5 5L4 9.500000000000002L8.5 14M4 9.500000000000002h10a5 5 0 015 5V18'),
    redo: tile(2, 9, 14, 13, 4) + line('M15.500000000000002 5L20 9.500000000000002L15.500000000000002 14M20 9.500000000000002H10a5 5 0 00-5 5V18'),
    belah: tile(2, 6, 8.5, 12, 2.5) + box(13.500000000000002, 6, 8.5, 12, 2.5) + line('M12 2.5v19'),
    buangKiri: tile(2, 6, 9, 12, 2.5) + box(14, 6, 8, 12, 2.5) + line('M12 2.5v19') + line('M4 9.500000000000002l5 5M9 9.500000000000002l-5 5'),
    buangKanan: tile(13, 6, 9, 12, 2.5) + box(2, 6, 8, 12, 2.5) + line('M12 2.5v19') + line('M15 9.500000000000002l5 5M20 9.500000000000002l-5 5'),
    gandakan: tile(3, 3, 13, 13, 3.5) + box(8, 8, 13, 13, 3.5) + '<path class="ns" d="M14.500000000000002 11.500000000000002v6M11.500000000000002 14.500000000000002h6"/>',
    hapus: tile(5, 8, 14, 14, 3.5) + line('M4 6h16M9.500000000000002 3h5') + line('M10 11.500000000000002v6M14 11.500000000000002v6'),
    pilihSemua: tile(2, 2, 14, 14, 4) + box(8, 8, 14, 14, 4) + '<path class="ns" d="M11.500000000000002 15l2.5 2.5l4.500000000000001-5"/>',
    tempel: tile(8, 2, 8, 20, 3) + line('M3 8v8M21 8v8') + play(6, 9, 4, 6) + '<path class="f" d="M18 9l-4 3l4 3Z"/>',
    pas: tile(7, 7, 10, 10, 3) + line('M3 8V5a2 2 0 012-2h3M16 3h3a2 2 0 012 2v3M21 16v3a2 2 0 01-2 2h-3M8 21H5a2 2 0 01-2-2v-3'),
    kecilkan: tile(2, 2, 20, 20, 7) + line('M7 12h10'),
    besarkan: tile(2, 2, 20, 20, 7) + line('M7 12h10M12 7v10'),
    // timeline tracks & block markers
    jalurVideo: tile(2, 3, 14, 13, 3.5) + box(6, 7, 16, 14, 3.5) + '<path class="n" d="M11.500000000000002 10.5L17.5 14l-6 3.5Z"/>',
    vo: tile(5, 2, 14, 14, 5) + box(9, 3, 6, 11, 3) + line('M5.500000000000001 11a6.500000000000001 6.500000000000001 0 0013 0M12 17.5V21'),
    kamera: tile(2, 4, 13, 13, 3.5) + box(3, 8, 12, 11, 3) + fill('M16 11.500000000000002l6-3.5v11l-6-3.5Z'),
    markTransisi: fill('M3 5l9 7l-9 7ZM21 5l-9 7l9 7Z'),
    markFilter: tile(2, 2, 20, 20, 7) + fill('M12 4a8 8 0 010 16Z'),
    markGerak: line('M5 19L19 5M11 5h8v8M5 11v8h8'),
    // AI buttons
    ai: tile(2, 7, 15, 15, 4.5) + play(6, 10, 9, 9) + spark(17.5, 6.500000000000001, 5),
    otomatis: tile(3, 3, 18, 18, 6) + fill('M13.500000000000002 2L5 13.5h5.5L9.5 22L19 10h-5.800000000000001Z'),
    montase: tile(2, 3, 14, 8, 2.5) + box(3, 10, 18, 11, 3) + line('M4 8.500000000000002L19 4.500000000000001') + '<path class="n" d="M10 12.500000000000002l5 3l-5 3Z"/>',
    beat: tile(2, 4, 20, 16, 5) + line('M4 12h2.5l2-5l3.5 11l3-9l1.5 3H20'),
    rapikan: tile(2, 14, 20, 7, 3) + line('M4 6h10M4 11h7') + line('M5 17.5h14') + spark(18, 7, 5),
    hening: tile(2, 6, 20, 12, 4) + line('M5 10v4M8 8v8') + line('M11 12h2') + line('M16 8v8M19 10v4'),
    acak: tile(3, 3, 18, 18, 6) + line('M5 8h3c5 0 4.500000000000001 8 9.500000000000002 8H19M5 16h3c1.5 0 2.5-.7 3.200000000000001-1.6M13 9.600000000000001c.8-1 1.8-1.6 3.200000000000001-1.6H19') + line('M17 5.800000000000001L19.500000000000004 8L17 10.200000000000001M17 13.8L19.500000000000004 16L17 18.200000000000003'),
    // results & status
    sukses: tile(2, 2, 14, 14, 4) + box(6, 6, 16, 16, 5) + '<path class="ns" d="M9.500000000000002 14l3.2 3.2l5.800000000000001-6.200000000000001"/>',
    nilai: play(5, 7, 10, 12) + spark(17, 7, 5.5),
    proyek: tile(2, 3, 13, 9, 3) + box(4, 8, 18, 13, 3.5) + '<path class="n" d="M10.5 11.5L15.5 14.5L10.5 17.5Z"/>',
  };

  const svg = (name, size = 18) => `<svg class="ic" width="${size}" height="${size}" viewBox="0 0 24 24" aria-hidden="true">${SET[name] || ''}</svg>`;
  const el = (name, size) => {
    const t = document.createElement('template');
    t.innerHTML = svg(name, size);
    return t.content.firstChild;
  };
  // replace every <i data-ic="name" data-size="18"> in the HTML with its icon
  const pasang = (root = document) => {
    for (const i of root.querySelectorAll('i[data-ic]')) i.replaceWith(el(i.dataset.ic, Number(i.dataset.size) || 18));
  };
  return { svg, el, pasang, NAMES: Object.keys(SET) };
})();
