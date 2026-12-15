# Cryo

**English** · [Français](README.fr.md)

Free and open-source software for the LCD screen of AIO liquid coolers, written in Rust to
use as few resources as possible. A replacement for TRCC. Interface in English or French.

<p>
  <a href="https://ko-fi.com/hexa_dev"><img alt="Support on Ko-fi" src="https://img.shields.io/badge/Ko--fi-support%20Cryo-ff5c8a?logo=ko-fi&logoColor=white"></a>
  <img alt="License GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-blue">
</p>

## What it shows

- CPU and GPU temperature and load, RAM, fans, pump
- **Now playing** (Spotify, Deezer, YouTube Music…) with album art, and a background that
  takes the colors of the album art
- **Current video** (YouTube, Netflix, VLC…) with its thumbnail
- Your **Discord voice channel**: avatars, with a green ring around whoever is speaking
- GIFs, images and videos as backgrounds (built-in GIF search)

About twenty built-in themes (sensors, music, Discord, terminal style…), a drag-and-drop
**theme editor** (layers, color palettes, eyedropper, custom CSS for the window) and theme
sharing as a single `.cryo` file. No account, no ads, nothing sent anywhere.

## Supported screens

For now: Thermalright HID 320×240 screens (Frozen Warframe, Trofeo Vision, Assassin Spirit
120 Vision…). More models (NZXT Kraken, Lian Li…) will come one family at a time. The full
list is in **Settings › Compatible screens**.

## Install

Download `Cryo-<version>-installation.exe` from the
[Releases](https://github.com/finshgame3d-ship-it/cryo/releases) page and run it. It installs
for you only (no administrator rights) or for the whole PC, adds a Start menu shortcut, and can
be removed from "Installed apps". Your themes and settings (`%APPDATA%\Cryo`) are kept.

CPU temperatures and fans need administrator rights: **Settings › Always open as
administrator** asks once, then never again.

## Build from source (Windows)

1. Install Rust: <https://rustup.rs> (with the Visual Studio Build Tools).
2. In this folder:
   ```
   cargo build --release
   target\release\cryo.exe
   ```
3. Sensor helper (temperatures, fans), once, in an **administrator** PowerShell — install the
   [PawnIO](https://pawnio.eu) driver first:
   ```
   powershell -ExecutionPolicy Bypass -File outils\capteurs\construire.ps1
   ```
4. Installer:
   ```
   powershell -ExecutionPolicy Bypass -File installateur\construire.ps1
   ```
   It closes Cryo, builds it, builds the sensor helper if needed, installs Inno Setup with
   winget if needed, and writes `installateur\sortie\Cryo-<version>-installation.exe`.

GIF search uses KLIPY with a key embedded at build time: put it alone in a `cle-klipy.txt`
file at the project root (ignored by git) or in the `CRYO_CLE_KLIPY` environment variable.
Without a key, importing a local GIF still works.

## Project layout

- `crates/cryo-core` — screen protocol (HID 0416:5302), RGB565 encoding, known screens
- `crates/cryo-rendu` — renderer: JSON themes, layers, gauges, text, clock, animated backgrounds
- `crates/cryo` — `cryo.exe`: the service (sensors, music, Discord, screen) and the Slint interface
- `crates/cryo-test` — hardware test tool (test patterns, themes, video conversion)
- `outils/capteurs` — `cryo-capteurs.exe` helper (C#, LibreHardwareMonitor)
- `installateur` — Inno Setup script and build script

The code and its comments are in French. The English translation lives in
`crates/cryo/translations/en/LC_MESSAGES/cryo.po` (French `msgid`, English `msgstr`;
`{}` marks an inserted value). Corrections are welcome!

## Support

Cryo is a side project. Donations mostly go toward buying more AIO screens to support them:
<https://ko-fi.com/hexa_dev>. Donating doesn't unlock anything — Cryo stays free for everyone.

## License

GPL-3.0-or-later. Screen identifiers and protocols come from the thermalright-trcc-linux
project (GPL-3).
