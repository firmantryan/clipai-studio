// Downloads the helper programs (ffmpeg, whisper.cpp, speaker models) into bin/.
// They are too large to keep in the repo, so they live in GitHub Releases.
// Usage: npm run setup   (also run automatically by npm run dist)
const fs = require('fs');
const path = require('path');
const os = require('os');
const { execFileSync } = require('child_process');

const URL = process.env.CLIPAI_BIN_URL ||
  'https://github.com/firmantryan/clipai-studio/releases/download/bin-v1/clipai-bin-win64.zip';
const ROOT = path.join(__dirname, '..');
const BIN = path.join(ROOT, 'bin');
const NEED = ['ffmpeg.exe', 'whisper/whisper-cli.exe', 'speaker/segmentasi.onnx', 'speaker/suara.onnx'];

const ready = () => NEED.every((f) => fs.existsSync(path.join(BIN, f)));

(async () => {
  if (ready()) return console.log('bin/ is complete, nothing to download.');
  console.log('Downloading helper programs from', URL);
  const res = await fetch(URL, { redirect: 'follow' });
  if (!res.ok) throw new Error(`Download failed (HTTP ${res.status}). Check that the "bin-v1" release exists.`);
  const zip = path.join(os.tmpdir(), `clipai-bin-${Date.now()}.zip`);
  fs.writeFileSync(zip, Buffer.from(await res.arrayBuffer()));
  console.log(`Downloaded ${(fs.statSync(zip).size / 1048576).toFixed(1)} MB, extracting...`);
  // Windows 10+ ships tar, which can open zip files; on Linux/macOS use unzip
  if (process.platform === 'win32') execFileSync('tar', ['-xf', zip, '-C', ROOT], { stdio: 'inherit' });
  else execFileSync('unzip', ['-oq', zip, '-d', ROOT], { stdio: 'inherit' });
  fs.rmSync(zip, { force: true });
  if (!ready()) throw new Error('The zip contents are incomplete.');
  console.log('Done. bin/ is ready.');
})().catch((e) => { console.error(e.message); process.exit(1); });
