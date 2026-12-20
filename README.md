<div align="center">

<img src="assets/icon.png" alt="CineSort Logo" width="128" height="128" />

# CineSort Desktop

**Portable, Single-File Movie & TV Series Library Organizer — Built in Pure Rust**

[![Build Portable Windows EXE](https://github.com/PishiKuchulu/CineSort-Desktop/actions/workflows/build.yml/badge.svg)](https://github.com/PishiKuchulu/CineSort-Desktop/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/PishiKuchulu/CineSort-Desktop?color=FF8A3D&label=Release)](https://github.com/PishiKuchulu/CineSort-Desktop/releases)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![GUI](https://img.shields.io/badge/UI-Iced%200.13-3B82F6)](https://iced.rs/)
[![License: MIT](https://img.shields.io/badge/License-MIT-47C98F.svg)](LICENSE)

*Offline-first · Zero Installer · Zero External DLLs · Full Undo Journal · Bilingual Persian (RTL) & English (LTR)*

---

**نسخه دسکتاپ پورتابل و تک‌فایل سینه‌سورت** — بازنویسی کامل با زبان **Rust** برای مرتب‌سازی خودکار، ایمن و بدون تغییر نام فایل‌های فیلم، سریال و زیرنویس‌ها با قابلیت بازگشت کامل (**Undo**)، پشتیبانی دوزبانه (**فارسی RTL / انگلیسی LTR**) و سه‌تم رنگی.

</div>

---

## Why CineSort Desktop?

Messy download folders filled with release-style filenames (`Fall.2.Deadpoint.2026.1080p.10bit.WEB-DL.x265.PSA.Farsi.Sub.mkv`, `Dexter.Resurrection.S02E01.1080p...mkv`) are scanned, parsed, previewed, and **moved cleanly without ever renaming your video files** into a structured library:

```text
Library/
├── Movie/
│   ├── Fall 2 Deadpoint (2026) (Adventure, Drama, Thriller) 5.3/
│   │   ├── Fall.2.Deadpoint.2026.1080p.10bit.WEB-DL.x265.PSA.Farsi.Sub.mkv
│   │   ├── Fall.2.Deadpoint.2026.1080p.10bit.WEB-DL.x265.PSA.Farsi.Sub.fa.srt
│   │   └── poster.jpg
│   └── Dune Part Two (2024)/
│       └── Dune.Part.Two.2024.2160p.UHD.BluRay.x265.mkv
└── Tv series/
    └── Dexter Resurrection/
        ├── poster.jpg
        └── S02/
            ├── Dexter.Resurrection.S02E01.1080p.WEB-DL.mkv
            └── Dexter.Resurrection.S02E01.1080p.WEB-DL.fa.srt
```

---

## Key Features

| Category | Highlights |
|---|---|
| **True Single-File Portable `.exe`** | Pure Rust binary with embedded SQLite, embedded **Vazirmatn** fonts, and embedded icon. No JVM, no WebView2, no VC++ Redistributable, no installer. |
| **Portable Data Storage** | Automatically stores `cinesort.db`, `settings.json`, `.secret-key`, and `updates/` in `cinesort-data/` next to `CineSort.exe` (falls back to `%APPDATA%\CineSort` if run from a read-only folder). |
| **Bilingual & RTL-Native** | Instant switching between **Persian (RTL)** and **English (LTR)** with automatic navigation rail mirroring and full Persian shaping. |
| **3 Crafted Themes** | **Atelier Dark** (warm deep ink & amber), **Standard Dark** (neutral soft gray), and **Warm Paper Light**. |
| **Anchor-Based Release Parser** | Extracts movie titles, years, Roman numerals, series titles, seasons, multi-episodes (`S01E01E02`, `S01E01-05`, `1x05`), dotted acronyms (`S.W.A.T`), and folder context (`Season 1`, `فصل ۲`). |
| **Safe & Verified Moves** | Same-volume atomic rename; cross-volume streaming copy via `.cinesort-part` with **SHA-256 verification** before deleting the source. Companion subtitles move automatically alongside their video. |
| **SQLite Journal & Full Undo** | Every move, created folder, and downloaded poster is journaled in SQLite. Roll back any run completely, recover interrupted runs, or retry failed items. |
| **Interactive Preview & Inspector** | Search, status filter chips, bulk select, free-space shortfall check, conflict resolution (`Keep Both` / `Skip`), manual parse editing with **persistent SQLite overrides**, and live **TMDB / OMDb candidate search**. |
| **Optional Metadata & Posters** | Bring your own **TMDB** / **OMDb** API keys (encrypted at rest with **AES-256-GCM**) to decorate folder names with genres & IMDb/TMDB ratings, cache results persistently in SQLite, and optionally save `poster.jpg`. |
| **Desktop Ergonomics** | Native Windows folder picker (`rfd`), drag & drop folders onto the window, Reveal in Explorer everywhere, GPU rendering (`wgpu`) with automatic `tiny-skia` software fallback, and SHA-256 verified GitHub updater. |

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + 1` | Go to **Setup** |
| `Ctrl + 2` | Go to **Preview** (when a plan is loaded) |
| `Ctrl + 3` | Go to **History & Undo** |
| `Ctrl + 4` | Go to **Settings** |
| `Ctrl + T` | Cycle color theme (**Atelier Dark → Standard Gray Dark → Light**) |
| `Ctrl + L` | Toggle language (**فارسی ↔ English**) |
| `Esc` | Cancel confirmation dialogs |

---

## Quick Start (Windows)

1. Download the latest `CineSort-<version>.exe` from [**Releases**](https://github.com/PishiKuchulu/CineSort-Desktop/releases) (or from the latest [GitHub Actions artifact](https://github.com/PishiKuchulu/CineSort-Desktop/actions/workflows/build.yml)).
2. Place `CineSort.exe` anywhere you like (Desktop, a tools folder, or a USB drive) and double-click it.
3. Add one or more source folders (or drag & drop them onto the window), pick your destination library folder, and click **Scan & Preview**.

---

## Architecture

```text
src/
├── main.rs              # Window configuration, embedded Vazirmatn fonts & wgpu/tiny-skia entry
├── i18n.rs              # Bilingual localization (Persian RTL & English LTR)
├── theme.rs             # Atelier Dark, Standard Gray Dark, and Warm Paper Light palettes
├── parser/              # Pure anchor-based filename parser, noise vocabulary, NFKD/Persian key folding
├── domain/              # Scan rules, folder naming & sanitization, pure planner, executor & undo engine
├── data/                # Portable path resolver, Windows file store & SHA-256 copy, SQLite DB,
│                        # AES-256-GCM settings store, TMDB/OMDb client, poster downloader, SHA-256 updater
└── ui/                  # Iced 0.13 desktop screens (Setup, Preview + Inspector, Running, Report, History, Settings)
```

---

## Building from Source

Requires **Rust (stable)** on Windows (MSVC or MinGW-w64):

```bash
# Run the full unit test suite (parser corpus, planner, real filesystem move/undo, SQLite, AES-GCM, metadata)
cargo test --locked

# Build a single-file portable Windows executable
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked
```

Output binary: `target/release/CineSort.exe`

---

## Related Project

- **CineSort for Android:** [PishiKuchulu/CineSort](https://github.com/PishiKuchulu/CineSort)

## License

Licensed under the [MIT License](LICENSE).
