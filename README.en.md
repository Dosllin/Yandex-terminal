<p align="center">
  <img src="docs/echo.svg" width="100%" alt="ECHO — Yandex Music, local files and radio in Windows Terminal">
</p>

<p align="center">
  <a href="https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Setup.exe"><img src="docs/setup.svg" height="46" alt="Windows x64 · Setup.exe"></a>&nbsp;
  <a href="https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Windows-x64.zip"><img src="docs/portable.svg" height="46" alt="Portable.zip"></a>
</p>

<p align="center">
  <a href="README.md">Русский</a> · <strong>English</strong> &nbsp; / &nbsp;
  <a href="https://github.com/Dosllin/Yandex-terminal/releases/latest">Latest release</a> · <a href="docs/manual.md">Manual (RU)</a> · <a href="docs/build.md">Build</a> · <a href="LICENSE">MIT</a>
</p>

<h1 align="center">ECHO · Music in Windows Terminal</h1>

<p align="center">
  <b>Yandex Music, local tracks and internet radio in one player.</b><br>
  Start My Wave from a track, queue a song from disk and control playback from your phone.
</p>

<p align="center">
  <a href="#start">Get started</a> &nbsp;·&nbsp; <a href="#controls">Controls</a> &nbsp;·&nbsp;
  <a href="#scenes">Visuals</a> &nbsp;·&nbsp; <a href="#remote">Remote</a> &nbsp;·&nbsp;
  <a href="#studio">Settings</a> &nbsp;·&nbsp; <a href="#help">Help</a> &nbsp;·&nbsp; <a href="#credits">Credits</a>
</p>

[![ECHO showing liked tracks, a queue and playback controls](docs/player.png)](docs/player.png)

<p align="center"><sub>Neon layout · compact catalog · queue · Pixel artwork. The screen uses sample tracks. The UI is in Russian.</sub></p>

<a id="start"></a>
## Get started

Use the [Windows x64 installer](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Setup.exe) for shortcuts and an optional Windows Terminal profile. For [Portable](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Windows-x64.zip), extract the whole archive and run `ECHO.exe` next to the `runtime` folder. Both packages include Python.

| Source | First steps |
| --- | --- |
| <kbd>1</kbd> Files | Put tracks in `%USERPROFILE%\Downloads\music` or press **C** to choose a folder. |
| <kbd>2</kbd> Yandex Music | Press **F6** and follow the QR code or URL. Enter the one-time code **only on the Yandex website**. Use **F4** for likes or **F7** for My Wave. |
| <kbd>3</kbd> Radio | Select a station and press **Enter**. Press **B** to add it to or remove it from favorites. |

Files and radio work without a Yandex login. Full tracks on Yandex Music depend on your account, subscription and region. ECHO is an independent client, unaffiliated with Yandex.

> [!TIP]
> Press **Ctrl+K** to find a command. If the terminal captures the shortcut, open **6 → Команды**. Try `пульт` for the remote or `таймер` for the sleep timer.

<a id="controls"></a>
## Controls

| Keys | In the main window |
| --- | --- |
| <kbd>/</kbd> · <kbd>Ё</kbd> | Search the catalog or search across local files and Yandex. Use `@Кино` for artists only. |
| **F1 – F4** | Home, charts, library and liked tracks. Library search prioritizes your likes. |
| **Space · N / P** | Pause or resume, next or previous track. |
| **↑ ↓ · + / −** | Arrows select songs in a list and change volume on the cover screen. Plus and minus adjust it in 5% steps. |
| **L / D · F5** | Like or dislike the playing track. Press again to undo. F5 opens actions for the selected track or playlist. |
| **F9 / F10 · T** | Play next, append to queue or open the queue. Press Tab for focus, Shift+arrows to reorder and Del to remove. |
| **F · G** | Open the player and cycle ASCII, Pixel and HD artwork. Seek with ← and → on the cover screen. |
| **Esc · 0 · Q** | Go back, hide in the tray or quit. Quitting with Q saves position and queue for a paused restart. |

<details>
<summary><b>My Wave, artists and playlists</b></summary>

- **M** or **F8** starts a station from the selected track. For your regular My Wave, open **W**, adjust filters, press **Enter** and start with **F7**.
- **A** opens the selected artist, **Shift+A** opens the playing artist. Press **S** on the artist page to sort by popularity.
- **F5 → Добавить выбранный трек…** adds a song to your playlist. **F5 → Поставить лайк плейлисту** saves a playlist to **F3**.
- For automatic continuation, turn off repeat with **R** and choose **6 → Умная очередь**. Use the last track, three tracks or My Wave as the source.

Likes and playlist edits affect your Yandex account. ECHO does not send play or skip events to Yandex.

</details>

<a id="scenes"></a>
## 31 fullscreen scenes

[![Six ECHO scenes rendered from a test signal](docs/scenes.jpg)](docs/scenes.jpg)

<p align="center"><sub>Neon Sunset · Vinyl · Neon Tunnel · Phosphor · Spectrum 2000 · Particle Orbits. Rendered by the player from a test signal.</sub></p>

Press <kbd>X</kbd>, then cycle scenes with <kbd>←</kbd> and <kbd>→</kbd>. Press <kbd>R</kbd> to rotate every 20 seconds. Inside the visualizer these shortcuts take over.

| Keys in X | Scenes |
| --- | --- |
| **V · G · B** | Vinyl, neon tunnel, particle orbits |
| **O · S · A** | Stereo oscilloscope, star field, ambient cover colors |
| **0** | First of ten MilkDrop-inspired scenes |
| **F · K** | Karaoke or lyrics overlay. Scroll untimed lyrics with **PgUp / PgDn**. |

<a id="remote"></a>
## Phone remote

<table>
<tr>
<td width="42%"><img src="docs/remote.png" width="100%" alt="Player and library in the ECHO browser remote"></td>
<td valign="middle">

**Audio stays on the PC.** Search, browse playlists and control your queue in a phone browser.

1. Connect the phone and PC to the same home network.
2. Press **9** on the PC and scan the QR code.
3. Check your phone’s address on the PC and press **Enter** within two minutes.

Use **9 → D** to disconnect. If a VPN or virtual adapter is selected, press **N** to switch, then rescan.

</td>
</tr>
</table>

> [!IMPORTANT]
> **F6** signs you into Yandex. **9** pairs a phone. The remote uses unencrypted HTTP and WebSocket connections. Use only a trusted network, keep the QR code private and never expose the port to the internet.

<a id="studio"></a>
## Settings

<details>
<summary><b>Audio · FLAC, EQ and crossfade</b></summary>

- **6 → Аудио** selects quality. Auto tries raw FLAC when available, with MP3 fallback. Encrypted streams and FLAC in MP4 are skipped. Changes apply when opening the next stream.
- **U → Эквалайзер** opens ten bands from 31 Hz to 16 kHz. Up and down select a band. Left and right adjust gain by up to ±12 dB. Use **0** to reset or **1 / 2 / 3** for bass, rock or electronic presets.
- **U → Плавный переход** selects a 3, 4 or 5 second crossfade, or disables it. Automatic transitions need known durations and a buffered next track.
- **6 → Нормализация** enables volume normalization. **U → Слабая сеть** enables prebuffering and catalog caching. There is no offline download mode.

</details>

<details>
<summary><b>Appearance · themes, panels and artwork</b></summary>

**4** switches between Neon and Classic. **5** changes the catalog layout. Try a terminal window of at least 120 × 32 cells. Under **6 → Оформление и панели**, choose a palette or a custom HEX color, then press **S** to save. Enable dynamic accents in **U → Цвета обложки**. With the queue closed, use **Tab** to cycle artwork and lyric layouts. Pixel artwork is the fallback when HD is unavailable.

</details>

<details>
<summary><b>Windows · mini player, tray, media keys and Discord</b></summary>

- **Shift+M** opens a floating mini player. Click the timeline to seek or scroll to adjust volume.
- Click the tray icon or use **Ctrl+Alt+0** to restore the window. Run ECHO in its own Terminal window to avoid hiding other tabs.
- **I** checks media key status. **Ctrl+Alt+Page Down / Page Up** skips tracks in the background. **Ctrl+Alt+Home** toggles pause.
- **6** includes game mode, reduced idle rendering, notifications and pause on device disconnect.
- Discord Rich Presence is off by default. Create an app in the [Discord Developer Portal](https://discord.com/developers/applications), enter its public **Application ID** under **U** and enable the integration. Track and artist names are shared with Discord, including local tracks. No bot token or client secret is needed.

</details>

<details>
<summary><b>History · stats, sleep timer and data</b></summary>

- **7** opens listening history. Search with **/**. **U → Моя статистика** shows monthly listening time and top songs and artists.
- **8** opens the sleep timer. Stop after a duration, a track count, the current song or the queue. A timed countdown fades volume over the final minute.
- Settings, history and cache live in `%LOCALAPPDATA%\music-yandex`. Windows protects saved login data with DPAPI. Sign out via **O → Выйти** before uninstalling to remove the saved login.

</details>

<a id="help"></a>
## Troubleshooting

| Symptom | Try this |
| --- | --- |
| Local library is empty | Select a folder with **1 → C**. The default scan checks `Downloads\music`, then `Downloads`. |
| Likes are missing | Check the account ID under **O**. Press **F6** to switch profiles. |
| Catalog loads but audio times out | Run **6 → Диагностика сети**. For VPN split tunneling check the exact path to `ECHO.exe`. |
| Remote won’t connect | Use **9 → N** to select the LAN adapter. Check private network access and router client isolation. |

<details>
<summary><b>Updates, SHA-256 and uninstallation</b></summary>

Use **6 → Обновления** to check for releases. ECHO checks the repository ID and installer digest and asks before launching setup. Users of the previous private 4.0.0 R4 build should run the public installer once. Verify the download with `Get-FileHash .\ECHO-4.0.0-Setup.exe -Algorithm SHA256` and [SHA256SUMS.txt](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/SHA256SUMS.txt).

Quit with **Q**, then use Windows Installed Apps or `Uninstall.exe`. Music, settings, history and login are preserved. Cache cleanup is optional. [Standalone uninstaller for 3.1 and 4.0](https://github.com/Dosllin/Yandex-terminal/releases/download/v4.0.0/ECHO-4.0.0-Uninstall.zip).

</details>

## Development

Rust handles audio, the terminal and Windows integration. The [Python adapter](src/core/ytm/bridge.py) is embedded at compile time. Rebuild ECHO after editing it. See [build instructions and tests](docs/build.md).

<a id="credits"></a>
## Credits and license

[Dosllin](https://github.com/Dosllin) started ECHO as a fork of [music-cli 0.3.0](https://github.com/noobsera13-hash/music-cli/commit/f0e58d43fcd3d0ff1d747a97ac81a6a2ca8066c5).

| Project | Contribution |
| --- | --- |
| [noobsera13-hash/music-cli](https://github.com/noobsera13-hash/music-cli) · [MIT](licenses/music-cli-MIT.txt) | Original audio engine, terminal player, artwork, radio and local library. |
| [DIY0R/navo](https://github.com/DIY0R/navo) · [MIT](licenses/navo-MIT.txt) | Inspiration for the sidebar, wide catalog and lyrics layouts. |
| [MarshalX/yandex-music-api](https://github.com/MarshalX/yandex-music-api) · LGPL-3.0 | Unofficial Python client. Version 3.2.2 ships with source in the Windows runtime. |

ECHO modifications are licensed under [MIT](LICENSE). See `THIRD-PARTY.txt` and the runtime for dependency notices.

<p align="center"><a href="#start">Get started</a> &nbsp;·&nbsp; <a href="docs/manual.md">Russian manual</a> &nbsp;·&nbsp; <a href="https://github.com/Dosllin/Yandex-terminal/releases">All releases</a></p>
