<p align="center">
  <img src="docs/echo.svg" width="100%" alt="ECHO — Yandex Music, local files and radio in Windows Terminal">
</p>

<p align="center">
  <a href="https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Setup.exe"><img src="docs/setup.svg" height="46" alt="Windows x64 · Setup.exe"></a>&nbsp;
  <a href="https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Windows-x64.zip"><img src="docs/portable.svg" height="46" alt="Portable.zip"></a>
</p>

<p align="center">
  <a href="README.md">Русский</a> · <b>English</b>　 /　 <a href="#start">Get started</a> · <a href="#controls">Controls</a> · <a href="#remote">Remote</a> · <a href="#credits">Credits</a>
</p>

# ECHO 4.0

A Windows terminal player for Yandex Music, local audio and internet radio. Start My Wave from a track, queue a song from disk, then use your phone to control playback while the PC handles audio.

ECHO is an independent fork of [music-cli](https://github.com/noobsera13-hash/music-cli) with a layout inspired by [navo](https://github.com/DIY0R/navo). **The player UI is in Russian.** ECHO is unaffiliated with Yandex. Full tracks require access through your own account, subscription and region.

<a id="start"></a>
## Get started

1. Download [Setup.exe](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Setup.exe) or extract the [entire portable archive](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Windows-x64.zip) and launch `ECHO.exe` next to `runtime`. Windows Terminal at 120 × 32 cells or larger works well. The binaries include Python.
2. Choose **1** for local files, **2** for Yandex Music or **3** for radio. The local library checks `Downloads\music` first, then `Downloads`. Change the folder with **1 → C**.
3. For Yandex Music press **2 → F6** and follow the QR prompt. Enter the one-time code only on the Yandex website. Press **F4** for liked songs or **F7** for My Wave.

<a id="controls"></a>
## Controls

| Keys | Action |
|---|---|
| **Ctrl+K** or **6 → Команды** | Search commands. Use **Esc** to go back. |
| **/** · **F1–F4** | Search, or prefix with `@` for artists. Home, charts, library and liked tracks. |
| **W · F7 · F8** | Configure My Wave, start a personal station or seed one from a track. |
| **L / D** · **F5** | Like or dislike the current track. Press again to undo. Open actions on the selected item with F5. |
| **Space · N / P · + / −** | Pause, skip, go back or adjust volume. Up and down select songs in a list and change volume on the cover screen. |
| **F9 / F10 · T** | Play next, append or open the queue. Use Tab to focus, Shift+arrows to move and Del to remove. |
| **F · G · X** | Cover view, ASCII / Pixel / HD artwork and 31 fullscreen scenes. Inside X, try V for vinyl, G for the tunnel or F for karaoke. |
| **U · Shift+M** | Studio and floating mini player. Studio has a 10-band EQ, 3–5 second crossfade, listening stats and optional Discord Rich Presence. Only a public Application ID is needed. |
| **6 · 7 · 8** | Settings, listening history and sleep timer. Configure smart queue, cover colors, normalization or low-power mode. |
| **0 · Ctrl+Alt+0 · Q** | Hide in the tray, restore or quit. Use a separate Terminal window. Quitting with Q saves position and queue for a paused restart. |

**Audio.** Auto quality attempts a compatible raw FLAC stream when available, with MP3 fallback. Encrypted streams and FLAC in MP4 are skipped. There is no offline download mode. For buffering issues try **U → Слабая сеть**. If the catalog works but audio times out, check VPN routing for the exact path to `ECHO.exe`.

<a id="remote"></a>
## Control playback from your phone

<img src="docs/remote.png" width="290" align="right" alt="Player and library on the ECHO web remote">

Connect both devices to the same trusted network. Press **9** on the PC, then **N** if the selected address belongs to a VPN or virtual adapter. Scan the QR code, verify your phone’s address and confirm with **Enter** within two minutes. Use **9 → D** to disconnect.

The remote uses unencrypted local HTTP and WebSocket connections. Keep pairing codes private and never expose the port to the internet.

<br clear="both">

## Updates and removal

Use **6 → Обновления** to check for releases. Verify a download with `Get-FileHash .\ECHO-4.0.0-Setup.exe -Algorithm SHA256` and [SHA256SUMS.txt](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/SHA256SUMS.txt). Users of the previous private 4.0.0 R4 build should run the public installer once.

Quit with **Q**, then use Windows Installed Apps or `Uninstall.exe`. The uninstaller keeps music, settings, history and your saved login. To remove the login, sign out through **O → Выйти** first. [Standalone uninstaller](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Uninstall.zip).

<a id="credits"></a>
## Credits and license

- [noobsera13-hash/music-cli](https://github.com/noobsera13-hash/music-cli) · [MIT](licenses/music-cli-MIT.txt). The original engine, terminal player, artwork, radio and local library. ECHO development started from 0.3.0.
- [DIY0R/navo](https://github.com/DIY0R/navo) · [MIT](licenses/navo-MIT.txt). The sidebar, wide catalog and lyrics layouts inspired ECHO’s interface.
- [MarshalX/yandex-music-api](https://github.com/MarshalX/yandex-music-api) · LGPL-3.0. The Python client is bundled with its sources in the Windows runtime.

ECHO modifications by [Dosllin](https://github.com/Dosllin) are licensed under [MIT](LICENSE). See `THIRD-PARTY.txt` and the runtime for dependency notices.

[Build instructions](docs/build.md) · [Full guide in Russian](docs/manual.md) · [Releases](https://github.com/Dosllin/Yandex-terminal/releases)
