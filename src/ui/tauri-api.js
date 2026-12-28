// Bridge between the interface and the Rust side of ClipAI (Tauri).
// Keeps the same window.api shape the interface was written for.
(function () {
  const T = window.__TAURI__;
  const C = window.__CLIPAI || {};
  const { invoke } = T.core;
  const { listen } = T.event;
  const on = (ev, fn) => listen(ev, (e) => fn(e.payload));
  // large binary data goes as a plain POST to the app's own clipai: address (much faster than invoke)
  const FAST = /Windows/i.test(navigator.userAgent) ? 'http://clipai.localhost' : 'clipai://localhost';
  let fastOk = true;
  const raw = async (path, body, count) => {
    if (fastOk) {
      try {
        const r = await fetch(FAST + path, { method: 'POST', body });
        return r.ok ? { ok: true, data: null } : { ok: false, error: await r.text() };
      } catch (e) { fastOk = false; } // this webview can't POST to it: use the normal channel
    }
    return invoke('overlay_raw', body, { headers: { 'x-count': String(count) } }).then(() => ({ ok: true, data: null }), (e) => ({ ok: false, error: String(e) }));
  };
  window.api = {
    lang: C.lang || 'en',
    version: C.version || '',
    call: (name, ...args) => {
      // text-layer frames go as raw bytes, not JSON
      if (name === 'overlay:raw') {
        const d = args[0];
        const bytes = d ? new Uint8Array(d.buffer, d.byteOffset, d.byteLength) : new Uint8Array(0);
        const n = Math.max(1, Math.round(args[1] || 1));
        return raw('/overlay?count=' + n, bytes, n);
      }
      return invoke('call', { name, args: args.map((a) => (a === undefined ? null : a)) }).catch((e) => ({ ok: false, error: String(e) }));
    },
    onStatus: (fn) => on('status', fn),
    onDl: (fn) => on('dl', fn),
    onMedia: (fn) => on('media', fn),
    filePath: () => null,
  };
  // files dropped from Explorer
  on('drop-files', ({ paths }) => window.addDroppedFiles && window.addDroppedFiles(paths));
  on('drop-hover', (v) => document.getElementById('left')?.classList.toggle('drag', !!v));
  // the export asks the window to draw 3D-transition frames
  on('glframe', async ({ id, args }) => {
    let out = '';
    try { out = await window.glFrame(...args); } catch (e) { out = 'error:' + (e && e.message ? e.message : e); }
    invoke('glframe_done', out, { headers: { 'x-id': String(id) } }).catch(() => {});
  });
  // links inside the app open in the browser, never inside the window
  document.addEventListener('click', (e) => {
    const a = e.target.closest && e.target.closest('a[href^="http"]');
    if (a) { e.preventDefault(); invoke('call', { name: 'openUrl', args: [a.href] }); }
  });
})();
