# Cryo

**English** · [Français](README.fr.md)

Free and open-source software for the LCD screen of AIO liquid coolers, written in Rust to
use as few resources as possible. A replacement for TRCC. Interface in English or French.

<p>
  <a href="https://ko-fi.com/hexa_dev"><img alt="Support on Ko-fi" src="https://img.shields.io/badge/Ko--fi-support%20Cryo-ff5c8a?logo=ko-fi&logoColor=white"></a>
  <img alt="License GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-blue">
</p>

<p align="center">
  <img src="assets/captures/accueil-en.png" width="49%" alt="Home: live preview of the AIO screen and sensors">
  <img src="assets/captures/rgb-en.png" width="49%" alt="RGB page: canvas with every device and its LEDs">
</p>
<p align="center">
  <img src="assets/captures/bibliotheque-en.png" width="32%" alt="Theme library">
  <img src="assets/captures/editeur-en.png" width="32%" alt="Theme editor">
  <img src="assets/captures/themes-rgb-en.png" width="32%" alt="Screen themes that follow the PC lighting">
</p>
<p align="center">
  <img src="assets/captures/ventilateurs-en.png" width="49%" alt="Fans page: temperature curve editor">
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

| Family | Models | Source of the protocol |
|---|---|---|
| **AIO** | Thermalright (every LCD family: HID, HID "type 3", USB bulk, SCSI), Lian Li HydroShift LCD, Galahad II LCD / Vision, HydroShift II LCD Circle / Square / OLED Curve, Corsair iCUE Elite LCD cap, XC7 Elite LCD, Nautilus LCD | thermalright-trcc-linux, lian-li-linux, OpenLinkHub |
| **Fans with a screen** | Lian Li UNI FAN TL LCD, SL V3 LCD, TL V2 LCD, TL Flex LCD, SL Infinity Flex LCD | lian-li-linux |
| **Case and USB screens** | Thermalright Trofeo Vision 9.16 (LY), Lian Li Universal Screen 8.8", Vision 9.2", Lancool 207 Digital, Turing Smart Screen 3.5" / UsbMonitor 3.5" 5" 7", XuanFang 3.5" | lian-li-linux, turing-smart-screen-python |

Only the Thermalright Frozen Warframe (0416:5302) has been tested on real hardware; the
others are marked "Testing" until someone confirms them (open an issue!). NZXT Kraken is
listed but not supported yet: the open projects only know how to write to its flash memory,
which would wear it out with live frames. The full list is in **Settings › Compatible screens**.

## RGB lighting

Cryo can drive the RGB of your whole PC (motherboard, RAM, GPU, fans, keyboard, mouse…) through [OpenRGB](https://openrgb.org).

1. Nothing to install: the Cryo installer ships the RGB engine (OpenRGB, GPL-2, unmodified) and runs it in the background with no window. It can also install the PawnIO driver, needed for RAM and some motherboards.
2. Open the **RGB** page and turn it on.
3. Drag your devices on the canvas to match where they sit in your case, then pick an effect: solid, breathing, rainbow cycle or wave, gradient, spiral, stars, fire, ripple, scanner, aurora, plasma, rain, neon, CPU temperature, screen ambience (Ambilight-style) or album art colour.

Like SignalRGB, the effect fills the whole canvas and each device shows as a silhouette
(fan, AIO pump, RAM stick, GPU, keyboard, mouse…) with its LEDs lit live. Each ARGB header of
the motherboard is its own item: choose its shape, how many fans are chained on it and its
LED count (the AIO and case fans plugged on the motherboard show up this way). A mouse seen
twice (wired + wireless dongle) is merged into one device. Turn any device off, or keep only
one lit with **Solo**. The **RGB** screen themes reuse the live effect on the AIO screen.

Some devices the RGB engine does not know are driven by Cryo itself: the Corsair K65 RGB MINI (every revision, including 1B1C:1BBD; protocol from OpenLinkHub, GPL-3; "Testing") and QMK / VIA keyboards plugged in by cable, such as the Royal Kludge R75 (one colour for the whole keyboard; "Testing").

**Startup colour.** In the colour panel, the **Startup** tab picks the colour devices keep when Cryo is not running. **Save to devices** writes it into the devices that have onboard memory (motherboard and its ARGB headers when supported, VIA keyboards…), so the PC lights up in that colour as soon as it is powered on. With **Automatic**, Cryo saves it again whenever it changes and puts every device back on it when Cryo closes. Cryo tells you which devices kept it and which can't.

## Fans

The **Fans** page works like Fan Control: **curves** (graph with draggable points, linear, fixed, mix of several curves with max/min/average/sum, sync with another fan) turn a temperature into a speed, with hysteresis and response time; each **control** (a fan LibreHardwareMonitor can drive: motherboard headers, GPU fan…) follows a curve with its own step up/down rate, minimum speed (or stop), start speed and offset. Cryo checks the hardware really applies the speed and tells you when it doesn't (BIOS header mode, AMD GPU fans). Safety: above 90 °C (CPU or GPU) every controlled fan goes to 100 %, a pump never goes below 60 %, and when Cryo closes or stops answering for 30 s the motherboard takes over again. Needs Cryo running as administrator with the PawnIO driver. Fan Control itself isn't open source: nothing is copied from it.

## Keyboard (QMK / VIA)

The **Keyboard** page remaps the keys of a QMK / VIA keyboard plugged in by cable (Royal Kludge R75…), on every layer. The Royal Kludge R75 layouts (ISO 342D:E483, ANSI 342D:E484, Pro 342D:E485) ship with Cryo, so it works right away; for other keyboards, load their VIA file (.json, from the maker's website) once. Changes are written straight into the keyboard and work on any PC. "Testing".

With the community "VIA + SignalRGB/OpenRGB" firmware for the R75, Cryo drives every key's colour separately instead of one colour for the whole keyboard; it detects it by itself. R75 layouts and LED table: [snakkarike/Royal-Kludge-R75](https://github.com/snakkarike/Royal-Kludge-R75) (GPL-3).

Cryo talks to OpenRGB only through its documented network protocol; none of its code is copied into Cryo. OpenRGB keeps its own GPL-2 licence and source link in the `openrgb` folder.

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
