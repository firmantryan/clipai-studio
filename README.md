<div align="center">

<img src="src/ui/icon.png" width="96" alt="ClipAI logo">

# ClipAI Studio

**A free, open-source AI video editor for Windows.**
Cut footage with a prompt, turn long podcasts into TikTok-ready clips in one click, and get kinetic captions, a speaker-following camera, and eye-catching transitions, all in a CapCut-style editor.

[![Download](https://img.shields.io/github/v/release/firmantryan/clipai-studio?label=Download&color=7c5cff)](https://github.com/firmantryan/clipai-studio/releases/latest)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri-dea584)
[![MIT License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

[Download](#download--install) · [Features](#features) · [How to use](#how-to-use) · [Build from source](#build-from-source) · [Contributing](#contributing)

<img src="docs/screenshots/editor.jpg" alt="ClipAI editor">

</div>

---

## Why ClipAI?

- **Free forever, open source.** No watermark, no subscription, no export limits.
- **Runs on your own computer.** Transcription, face tracking, editing, and export happen on your PC, with no account and no tracking. Online AI features are optional; see [Privacy](#privacy).
- **Made for short-form video.** TikTok, Reels, and Shorts: 9:16 output, a TikTok safe zone, kinetic captions, and covers.
- **Light and fast.** Version 2 is written in Rust (Tauri): a small installer, low memory use, and no bundled browser.
- **Works with any language.** Speech recognition auto-detects the video's language, and AI titles and captions are written in that same language. The app itself is available in English and Bahasa Indonesia.

---

## Features

### Podcast to clips, in one click

Drop in a podcast or talking video (30 minutes, an hour, or longer) and ClipAI will:

1. Listen to the whole video and transcribe it word by word (whisper.cpp, offline).
2. Find the most engaging parts and give each clip a **score from 1 to 10**.
3. Remove pauses and filler words, then add an opening title, kinetic captions, and a post caption.

You choose the clip length (for example 15–60 seconds), take every clip or just the best ones, and pick a **clip type**: comedy, motivation, education, story, hot take, emotional, surprising facts, or business.

<img src="docs/screenshots/clip-options.jpg" alt="Podcast clip settings">
<img src="docs/screenshots/clip-results.jpg" alt="Clip results with scores">

### A camera that follows the speaker

Landscape video becomes 9:16 portrait automatically:

- **Recognizes who is talking** (speaker diarization) and moves the camera to their face.
- **Top & bottom split** when two people talk at once.
- **Follows angle changes** when the source video already switches between cameras.
- Fix any cut by hand: left person, right person, top & bottom, center, or full frame on a blurred background.

### My Projects

Every clip you approve becomes its own project, transcript included. Edit them one by one, change the text theme of many projects at once, and export them all in a single click.

<img src="docs/screenshots/projects.jpg" alt="My Projects">

### Transcript & kinetic text themes

Fix misheard words right in the Transcript panel and the on-screen text updates too. Wrap key words in `*asterisks*` to highlight them. Switch themes in one click: Bold podcast, Elegant, Energetic, Night neon, Clean & simple, Education, Story, or a mix of all 20 styles.

<img src="docs/screenshots/transcript.jpg" alt="Transcript panel and themes">

### Kinetic Pro text, 20 styles

Not ordinary subtitles. Letter sizes change, key words grow, and every line animates in and out. Choose **Mix** to alternate styles, or pick one of the 20 styles for all text. Templates are grouped by category, and you can drag and resize text directly on the preview.

<img src="docs/screenshots/kinetic-text.jpg" alt="Kinetic Pro styles">

### Edit with a prompt (AI)

Just describe what you want, for example *"a 45-second promo for our café, open with the best shot, end with a call to visit"*. ClipAI picks and arranges the cuts from all of your footage. You also get:

- **Best-moments montage**: picks the smoothest motion.
- **Snap cuts to the music beat.**
- **Edit brain**: transitions, zooms, and lighting fixes applied automatically.
- **Cut silent pauses** and **automatic b-roll** from your other footage.

The text AI works with [DattioAI](https://dattioai.com) or any OpenAI-compatible API, using your own key. Without a key, podcast clip picking still works offline.

### 3D, glitch, and ripple transitions

Over a hundred GL transitions in categories such as Basic, ClipAI Signature, 3D (cube, book flip), Doors & Reveals, Glitch, Ripple & Water, and Zoom & Blur. Every transition has a small animated preview, and one click applies it, to one cut or to all of them.

<img src="docs/screenshots/transitions.jpg" alt="Transitions tab">

### A full shape tool

15 shape types (rectangle, capsule, circle, star, arrow, chat bubble, and more) with color, linear/radial gradients, transparency, outline, rounded corners, shadow, and animation. Ready-made shapes include a dark text background and a bottom fade.

<img src="docs/screenshots/shapes.jpg" alt="Shape tool">

### Ready for TikTok

- **TikTok safe zone**: shows the areas covered by TikTok's buttons and captions.
- **Progress bar**: a bar moving along the edge of the video that keeps viewers watching to the end.
- **Auto sound effects**: a whoosh on transitions, a pop on key words, a ding on the title. The sounds are generated by ClipAI itself, so they're free of copyright claims.
- **TikTok cover maker**: the title is always centered so TikTok won't crop it; saves as PNG.

<img src="docs/screenshots/safe-zone.jpg" alt="TikTok safe zone and progress bar">
<img src="docs/screenshots/cover.jpg" alt="TikTok cover maker">

### CapCut-style export

Choose resolution (up to 4K), quality, codec (H.264/HEVC), format, and frame rate. NVIDIA, Intel, and AMD graphics cards are used automatically for faster exports. You can also create 16:9 and 1:1 versions at the same time, plus an `.srt` subtitle file.

<img src="docs/screenshots/export.jpg" alt="Export window">

### Get videos from a YouTube link

Paste a link, choose a resolution and format (codec and file size shown), and the download runs in the background over multiple connections. Progress shows on the download icon in the header, so you can keep editing. Powered by [yt-dlp](https://github.com/yt-dlp/yt-dlp).

<img src="docs/screenshots/youtube.jpg" alt="Download from YouTube">

> Only download videos you own, or videos you have permission to cut and reuse.

### And more

- **Imports as fast as copy-paste**: regular MP4s are used directly; heavy formats are prepared in the background.
- **AVCHD support** (`.mts`/`.m2ts`): drag in a whole camera card folder; 1080i video is deinterlaced automatically. Also `.mov`, `.mkv`, `.webm`, `.ts`, `.mpg`, `.wmv`, `.flv`, and photos.
- **A CapCut-style timeline**: drag, split, multi-select delete, undo/redo, and tracks for text, shapes, video, voice-over, and music.
- **Preview** in Light/Medium/Sharp quality; zoom and move the video right in the preview.
- **Color filters**, camera motion (zoom in/out), clip speed, logo & outro.
- **Light & dark mode**, English and Bahasa Indonesia interface.
- **Speed Pack (optional)**: much faster transcription on NVIDIA graphics cards.

<img src="docs/screenshots/light-mode.jpg" alt="Light mode">

---

## Privacy

**Always stays on your computer:** your original video files, speech-to-text (whisper.cpp), face tracking and speaker recognition, clip picking in Offline mode, editing and export, and your API keys (encrypted by Windows).

**Leaves your computer only when you use it:**

- **Online AI clip picking:** the transcript text (not the video) is sent to the AI provider you configured, such as DattioAI.
- **Edit with a prompt:** your request, still frames from your footage, and your notes are sent to that AI provider.
- **Gemini (optional key):** a small preview copy of the video or audio is uploaded to Google so it can watch or listen, then deleted.
- **YouTube links:** ClipAI connects to YouTube to download the video.
- **First use:** speech models and tools are downloaded from GitHub and Hugging Face.

For sensitive footage, choose **Offline** mode in the Clips tab and leave the AI keys empty: your footage and transcripts then never leave your PC.

---

## Download & install

1. Open the [**Releases**](https://github.com/firmantryan/clipai-studio/releases/latest) page.
2. Download one of these:
   - `ClipAI_x.y.z_x64-setup.exe`: the installer (recommended). It installs for your Windows user only, so no admin rights are needed, and adds a Start menu shortcut.
   - `ClipAI-x.y.z-portable-win64.zip`: no installation. Extract it anywhere and run `ClipAI.exe`.

If Windows SmartScreen shows a warning, click **More info → Run anyway**. It appears because the app isn't signed with a paid certificate.

**Upgrading from 1.x:** just install 2.x. Your API keys, projects, clip results, and download history are read from the same place, so nothing is lost. You can delete the old `ClipAI-1.x.exe` afterwards.

ClipAI uses Microsoft Edge WebView2 for its window. It's already part of Windows 10 and 11; if it's missing, the installer downloads it for you.

**Requirements**

| | |
|---|---|
| Operating system | Windows 10 or 11, 64-bit |
| Processor | 64-bit, 4 cores or more recommended |
| Memory | 8 GB RAM minimum, 16 GB recommended for videos over an hour |
| Graphics card | Optional; speeds up export (NVIDIA, Intel, AMD) and transcription (NVIDIA Speed Pack) |
| Storage | App about 150 MB, speech model 60 / 190 / 550 MB (downloaded once), YouTube tools about 150 MB and Speed Pack 300–700 MB (both optional). We recommend 3 GB free plus room for your videos. |

---

## How to use

**Podcast to clips**
1. **Media** tab → Import video (or **From YouTube link**).
2. **Clips** tab → set the clip length, clip type, video language, and number of speakers → **Analyze & find clips**.
3. Tick the clips you like → **Make projects**.
4. Open **My Projects** → edit if needed → **Export selected**.

**Edit with a prompt**
1. Import all your footage, plus a voice-over and music if you have them.
2. **AI Prompt** panel → describe the video you want → **Create video from prompt**.
3. Polish it on the timeline → **Export**.

**Text AI (optional):** open **Settings → AI** and add your API key. Keys are stored encrypted on your computer.

**Language:** open **Settings → Language** to switch the interface between English and Bahasa Indonesia.

<img src="docs/screenshots/settings.jpg" alt="Settings">

---

## Build from source

You need [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 20 or newer, and Git. On Windows, install the "Desktop development with C++" workload from Visual Studio Build Tools.

```bash
git clone https://github.com/firmantryan/clipai-studio.git
cd clipai-studio
npm install         # installs the Tauri command-line tool
npm run setup       # downloads ffmpeg, whisper.cpp, and the speaker models into bin/
npm run dev         # runs ClipAI in development mode
npm run build       # builds the installer in src-tauri/target/release/bundle/
```

The helper programs (ffmpeg, whisper.cpp, speaker models) are too large for the repo, so they're downloaded from the [`bin-v1`](https://github.com/firmantryan/clipai-studio/releases/tag/bin-v1) release. The speaker-recognition library (sherpa-onnx) is downloaded automatically during the Rust build.

Every new version tag (for example `v2.0.0`) is built by GitHub Actions on Windows, and the installer and portable zip appear on the Releases page.

### Project structure

```
src-tauri/            Rust side of the app (Tauri)
  src/dispatch.rs     every request from the window, by name
  src/media.rs        ffmpeg: probing, previews, filmstrips, waveforms, scenes
  src/render.rs       export: cuts, transitions, audio mix, text layer, encoders
  src/transcribe.rs   whisper.cpp speech-to-text
  src/podcast.rs      podcast to clips: sentences, picks, cuts, captions, b-roll
  src/lokal.rs        offline clip picking
  src/face.rs         face detection (Haar cascade, pure Rust)
  src/speaker.rs      speaker recognition and the speaker-following camera
  src/smart.rs        motion scoring, music beat and mood
  src/brain.rs        automatic transitions, zooms, and lighting
  src/ai.rs           DattioAI / OpenAI-compatible and Gemini
  src/alat.rs         YouTube downloads (yt-dlp) and the Speed Pack
  src/secret.rs       API keys encrypted with Windows (DPAPI)
src/ui/               interface: editor, timeline, kinetic text, transitions, shapes, export
src/ui/tauri-api.js   bridge between the interface and Rust
src/ui/i18n.js        interface language (English source strings + Indonesian translation)
src/core/plan.js      shared editing logic used by the interface
scripts/              helper download script
docs/screenshots/     README images
```

Some internal file and variable names are still in Indonesian (for example `klip.js`, `bentuk.js`), since the project started there. All interface text, comments, and documentation are in English.

---

## Contributing

Bug reports, feature ideas, and pull requests are very welcome.

- Found a bug? Open an [Issue](https://github.com/firmantryan/clipai-studio/issues) with your ClipAI version, the steps, and a screenshot.
- Want to add a feature? Fork the repo, create a branch, and open a pull request.
- **Translations:** interface strings are written in English and wrapped in `_t('...')`. To add a language, add a dictionary next to `ID` in `src/ui/i18n.js` and register it in `LANGS`.

If ClipAI is useful to you, give the repo a ⭐ so more creators can find it.

---

## Credits & license

ClipAI's code is released under the [MIT](LICENSE) license. © 2026 Firman Trian Hidayat, [PT Arimbi Technology Indonesia](https://arimbitech.id).

ClipAI uses many great open-source projects, including Tauri, FFmpeg, whisper.cpp, sherpa-onnx, the OpenCV face model, GL Transitions, and yt-dlp. The full list and licenses are in [THIRD_PARTY.md](THIRD_PARTY.md).
