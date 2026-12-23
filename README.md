<div align="center">

# OBS Auto-Config Pro

<img src="https://count.getloli.com/@marek-codex.obs-autoconfig?theme=booru-lewd" alt="README image loads — anime counter" width="480" />

<br />

[![Latest Release](https://img.shields.io/github/v/release/Marek-Codex/obs-autoconfig?style=flat-square&color=3CA0FF&label=Release)](https://github.com/Marek-Codex/obs-autoconfig/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Marek-Codex/obs-autoconfig/total?style=flat-square&color=A03CFF&label=Downloads)](https://github.com/Marek-Codex/obs-autoconfig/releases)
[![Stars](https://img.shields.io/github/stars/Marek-Codex/obs-autoconfig?style=flat-square&color=F0B35A&label=Stars)](https://github.com/Marek-Codex/obs-autoconfig/stargazers)
![OBS Studio 33+](https://img.shields.io/badge/OBS%20Studio-33%2B-3CA0FF?style=flat-square&logo=obsstudio&logoColor=white)
![Rust + C++17](https://img.shields.io/badge/Rust%20%2B%20C%2B%2B17-Core-A03CFF?style=flat-square&logo=rust&logoColor=white)
![NVENC / AMF / QSV](https://img.shields.io/badge/Encoders-NVENC%20%7C%20AMF%20%7C%20QSV%20%7C%20x264-4ED6A7?style=flat-square)
![Windows x64](https://img.shields.io/badge/Windows-x64-07111C?style=flat-square&logo=windows&logoColor=white)
[![License: MIT](https://img.shields.io/badge/license-MIT-4ED6A7?style=flat-square)](LICENSE)
[![Twitch](https://img.shields.io/badge/Twitch-marekcodex-A03CFF?style=flat-square&logo=twitch&logoColor=white)](https://twitch.tv/marekcodex)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20Plexus%20Forge-3CA0FF?style=flat-square&logo=kofi&logoColor=white)](https://ko-fi.com/marekcodex)

</div>

A smart **Advanced Mode** auto-configuration & quick hardware/upload benchmark wizard for **OBS Studio 33+** — built in Rust + C++17 by **Plexus Forge** (**MarekCodex**).

> OBS's stock Auto-Configuration Wizard dumps you straight into **Simple Mode**, ignores encoder tuning, doesn't account for Twitch's dual-track VOD audio overhead, and can happily tell a fiber connection to throw way too many kilobits at a platform that caps out around 8 Mbps. This replaces that with a near 2-click wizard that writes clean, safe **Advanced Mode** settings — with a live Before → After diff and 1-click backup/restore.

---

## What It Does

Set your destination in OBS first, open **`Tools → Auto-Config Wizard (Advanced)`**, run the ~6-second benchmark, check the diff, and click **Apply**:

- **Writes real Advanced Mode settings (not Simple)** — Configures `basic.ini`, `streamEncoder.json`, and `recordEncoder.json` directly using your installed OBS 33 encoder's actual live property schema (`preset2` vs `preset`, `adaptive_quantization` vs `psycho_aq`, `ffmpeg_opts` & `HQCBR` on AMD AMF, `ICQ`/`CQP` on Intel QSV, `bf` vs `bframes`).
- **Tuned for NVIDIA, AMD, Intel & x264** — Uses 64-bit DXGI adapter probing to pick discrete high-VRAM GPUs over iGPUs and classifies generation tiers:
  - **NVIDIA NVENC**: RTX 40/50 (Blackwell/Ada AV1), RTX 20/30/GTX 16, legacy (`p4–p6`, `hq`, `qres`, AQ, smart Look-Ahead)
  - **AMD AMF**: RX 7000/9000 RDNA3+ (`HQCBR` when exposed by OBS 33, B-frames, `ffmpeg_opts` with VBAQ/HighMotion/FillerData) & older RDNA2/Polaris
  - **Intel QSV**: Arc A/B & Core Ultra (`TU3`, `ICQ`/`CQP` recording) & modern iGPU QSV (`TU4/TU5`)
  - **WHIP / WebRTC**: automatically disables B-frames, multipass & look-ahead and switches audio to **Opus**
- **Real Twitch muxed bitrate math (VOD-track aware)** — Twitch's hard ingest cutoff is **~`8,500 Kbps` total muxed RTMP traffic** (`video + live audio + VOD audio + CBR scene-cut spikes + FLV headers`). Enabling **Ignore platform bitrate caps** never blindly cranks to `8,000` (or `50,000` on gigabit!):
  - **VOD Track OFF** (`1 × 160 Kbps` audio): **`7,800 Kbps`** video (`7,960 Kbps` muxed avg)
  - **VOD Track ON** (`2 × 160 = 320 Kbps` dual audio): **`7,700 Kbps`** video (`8,020 Kbps` muxed avg)
  - **VOD Track ON** (`2 × 320 = 640 Kbps` dual audio): **`7,400 Kbps`** video (`8,040 Kbps` muxed avg)
- **Configurable Twitch VOD Track & audio routing** — Pick any **VOD Track (`Track 2`–`Track 6` / `Track 1`)** right inline next to the checkbox, plus **Stream audio track** & **Record format** (`MKV`, `Hybrid MP4`, `MP4`) under **Fine-tune overrides**. Your recording track bitmask automatically includes both Live + VOD tracks.
- **BPP motion-aware resolution ladder** — Picks `1080p`, `936p` (`1664×936`), `864p`, `720p`, or `1440p/4K` (YouTube AV1/HEVC) based on content style (`Fast-Paced FPS`, `Balanced Gaming`, `Chill / Just Chatting`), while using `[AdvOut] UseRescale` so local **CQP/ICQ recordings stay at your native canvas**!
- **~6s local & upload benchmark (never goes live)** — Tests your actual planned encoder settings against OBS's `null_output` (with automatic lighter-preset retry if frames skip), plus a TLS-warmed Cloudflare HTTPS upload/jitter probe using the **15th-percentile sustained floor** and **25–38% jitter-scaled headroom**.
- **Isolated targets** — Choose **Stream + Recording**, **Streaming Only**, or **Recording Only**; each mode only touches and diffs its own settings and encoder JSON.
- **1-click atomic backup & live reload** — Saves a versioned backup of `basic.ini`, `streamEncoder.json`, and `recordEncoder.json` before every Apply, reloads changes live into OBS without restarting, and restores cleanly anytime.
- **Optional `OBS Multistream` awareness** — Detects enabled secondary destinations and offers zero-copy H.264 compatibility plus fair upload bandwidth splitting automatically.
- **Plexus Forge Signature UI** — Matches the rest of the Plexus Forge OBS plugin suite (`obs-captions`, `obs-multistream`) with crisp compiled SVG icons and **zero `Qt6Svg.dll`**.

---

## Installation

### Option A: Windows Installer (Recommended)
1. Download **`obs-autoconfig-1.0.3-windows-x64-installer.exe`** from [Releases](https://github.com/Marek-Codex/obs-autoconfig/releases).
2. Close OBS Studio and run the installer.
   - Checks if OBS is running, detects existing installs cleanly, and registers in Windows **Installed Apps** for easy updates/uninstall.

### Option B: Portable ZIP
1. Download **`obs-autoconfig-1.0.3-windows-x64.zip`** from [Releases](https://github.com/Marek-Codex/obs-autoconfig/releases).
2. Close OBS Studio and extract the `obs-autoconfig` folder into:
   - **Standard Windows OBS:** `C:\ProgramData\obs-studio\plugins\` → `C:\ProgramData\obs-studio\plugins\obs-autoconfig\obs-autoconfig.dll` + `data\`
   - **Portable OBS (`portable_mode` / `--portable`):** `<OBS root>\plugins\` *(portable OBS ignores `ProgramData`)*
3. If upgrading via ZIP from an older release, delete any legacy `obs-autoconfig\bin\64bit\` folder after extracting so OBS loads only the new flattened DLL without a legacy warning.
4. Reopen OBS Studio.

---

## Quick Usage

1. Set your streaming destination first in OBS (**Settings → Stream**).
2. Open **`Tools → Auto-Config Wizard (Advanced)`**.
3. Pick your **Content style**, **Optimize target**, **Recording mode**, and optional **VOD Track**.
4. Click **`Run Quick Benchmark (~6s)`** (or enter a manual upload Mbps).
5. Review the **Before → After** table and click **`Apply Advanced Settings`**.

> Changed your mind? Click **`Restore Previous Backup`** anytime to roll back `basic.ini`, `streamEncoder.json`, and `recordEncoder.json` to your exact pre-wizard state.

---

## Under the Hood

- **Pure-Rust core (`crates/autoconfig-core`)**: DXGI GPU vendor/tier classifier, P15 upload & jitter headroom analyzer, platform bitrate/codec matrix with Twitch muxed-VOD math, BPP motion optimizer using live OBS encoder property introspection, atomic `.tmp` profile backup store, and compiled SVG icon paths.
- **C ABI staticlib (`crates/obs-autoconfig-ffi`)**: thin JSON boundary linked statically into the plugin DLL.
- **Native C++17 / Qt6 shell (`ui/`)**: 64-bit DXGI & OBS encoder property probe (`sanitize_encoder_json` with bidirectional OBS 31–33 key bridging), `null_output` local stress bench + TLS-warmed WinHTTP upload/jitter probe, live profile-bounce applier, and Plexus Forge Signature UI.
- **Zero extra runtime DLLs**: links only against `obs.dll`, `obs-frontend-api.dll`, `Qt6Core`/`Gui`/`Widgets`, `dxgi`, `WINHTTP`, and stock Windows/MSVC runtimes.

### Workspace Layout

```text
crates/
  autoconfig-core/     # Pure-Rust GPU tiers, P15 upload math, platform caps, optimizer, atomic backups, SVG
  obs-autoconfig-ffi/  # Static C ABI bridge
include/               # C ABI header (autoconfig_ffi.h)
ui/                    # Native OBS 33 Qt6 wizard dialog, DXGI/OBS probe, benchmark runner, profile applier
data/locale/           # OBS locale strings (en-US.ini)
installer/             # Inno Setup 6 Windows installer script
scripts/               # bootstrap-deps.ps1 and build.ps1
```

---

## Building & Packaging from Source

Requires Windows x64, Visual Studio 2022 Build Tools (C++ + CMake + Ninja), Rust (`x86_64-pc-windows-msvc`), and optionally [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the `.exe` installer.

```powershell
# 1. Bootstrap OBS 33 headers/libs & Qt 6.11.1 into .deps\
.\scripts\bootstrap-deps.ps1

# 2. Lint, test & build obs-autoconfig.dll
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
.\scripts\build.ps1

# 3. Package portable ZIP + installer + SHA256SUMS.txt in dist\
.\package.ps1 -SkipBuild

# 4. Optional local install (close OBS first)
.\install.ps1 -SkipBuild
```

---

## Stats & Star History

<div align="center">
<a href="https://star-history.com/#Marek-Codex/obs-autoconfig&Date">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Marek-Codex/obs-autoconfig&type=Date&theme=dark" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=Marek-Codex/obs-autoconfig&type=Date" />
    <img alt="OBS Auto-Config Pro Star History Chart" src="https://api.star-history.com/svg?repos=Marek-Codex/obs-autoconfig&type=Date" width="600" />
  </picture>
</a>

<br />

![Last Commit](https://img.shields.io/github/last-commit/Marek-Codex/obs-autoconfig?style=flat-square&color=3CA0FF&label=Last%20Commit)
![Repo Size](https://img.shields.io/github/repo-size/Marek-Codex/obs-autoconfig?style=flat-square&color=A03CFF&label=Repo%20Size)
![Commit Activity](https://img.shields.io/github/commit-activity/m/Marek-Codex/obs-autoconfig?style=flat-square&color=4ED6A7&label=Commits%2Fmo)

</div>

> The README badges and anime counter are external images served by Shields.io and Moe Counter; the counter tracks image loads, not unique installs.

---

## Community & Support

Built by **MarekCodex** under **Plexus Forge** for the **Codex Plexus** community (*Guardians of Codex*).

- **Twitch:** [twitch.tv/marekcodex](https://twitch.tv/marekcodex)
- **Hub:** [marekcodex.tv](https://marekcodex.tv)
- **Ko-fi:** [ko-fi.com/marekcodex](https://ko-fi.com/marekcodex)

Licensed under the [MIT License](LICENSE).
