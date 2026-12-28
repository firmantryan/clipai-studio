# Third-party credits & licenses

ClipAI is built on the work of many people. Thank you to all of the creators and contributors.

## Bundled with the app

| Component | Used for | License |
|---|---|---|
| [Tauri](https://tauri.app) and the Rust crates listed in `src-tauri/Cargo.lock` | Desktop app framework and app code | MIT / Apache-2.0 |
| [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) | App window (part of Windows) | Microsoft software license |
| [FFmpeg](https://ffmpeg.org) ([gyan.dev](https://www.gyan.dev/ffmpeg/builds/) 6.1.1 essentials build) | Reading, cutting, and exporting video | GPL v3. ClipAI runs it as a separate program. Source: [ffmpeg.org](https://ffmpeg.org/download.html) |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | Offline per-word speech-to-text | MIT |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (via [sherpa-rs](https://github.com/thewh1teagle/sherpa-rs)) | Recognizing who is speaking | Apache-2.0 / MIT |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | Runs the speaker models | MIT |
| [pyannote segmentation 3.0](https://huggingface.co/pyannote/segmentation-3.0) | Speaker segmentation model (`segmentasi.onnx`) | MIT |
| [3D-Speaker CAM++](https://github.com/modelscope/3D-Speaker) | Speaker embedding model (`suara.onnx`) | Apache-2.0 |
| [OpenCV](https://opencv.org) frontal face Haar cascade (`haarcascade_frontalface_default.xml`) | Face detection model, run by ClipAI's own Rust code | Intel License Agreement (BSD-style, in the file header) |
| [GL Transitions](https://gl-transitions.com) | GL transitions; the author and license of each one are listed in `src/ui/LISENSI-TRANSISI.txt` | MIT / BSD |
| Montserrat, Anton, Playfair Display, Great Vibes fonts (via [Fontsource](https://fontsource.org)) | Kinetic text | SIL Open Font License 1.1 (`src/ui/fonts/LICENSE-OFL.txt`) |

## Downloaded on first use

| Component | Used for | License |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | Downloading videos from links | Unlicense |
| [Deno](https://github.com/denoland/deno) | Needed by yt-dlp for some sites | MIT |
| [Whisper models (ggml)](https://huggingface.co/ggerganov/whisper.cpp) | Speech recognition models | MIT |
| whisper.cpp CUDA build ("Speed Pack") | Faster transcription on NVIDIA graphics cards | MIT |

## AI services (optional, using the user's own key)

- [DattioAI](https://dattioai.com) (or any OpenAI-compatible API) for text: picking clips, titles, captions.
- [Google Gemini](https://aistudio.google.com) for watching footage.

ClipAI can still pick clips without online AI (offline mode).
