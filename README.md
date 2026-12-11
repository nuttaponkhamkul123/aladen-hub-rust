# Aladen Hub (Rust)

Native Rust rewrite of `aladen-hub-main` using `eframe`/`egui`, `sysinfo`, `arboard`, and `ureq`.

## Modules Included
- **Launcher** (List/Grid view switcher + custom actions)
- **Monitor** (Native `sysinfo` CPU/RAM/Uptime + `TtlCache`)
- **Clipboard** (Native `arboard` watcher + pin/search/copy)
- **Calculator**, **Timer**, **Color Picker**
- **Notes**, **Dev Scratch** (JSON pretty/minify), **Ports** (netstat + Kill PID)
- **Media**, **OCR**, **AI Ask** (Ollama/LM Studio detection + chat)
- **Agent HUD** (Claude Code & Antigravity log watcher + inline reply & file attachments)
- **Bluetooth** (Paired/Connected/Battery inspector + WinRT radio toggle)
- **Settings** (Always-on-top + Mini Bar mode)

## Run
```bash
cargo run --release
```
