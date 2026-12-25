<div align="center">

<img src="docs/readme/hero-en.jpg" alt="ASTRA — a living island at the top of your screen" width="100%">

<p><b>English</b> · <a href="README.es.md">Español</a></p>

<a href="https://github.com/jgr-ry/Astra/releases/latest"><img src="https://img.shields.io/github/v/release/jgr-ry/Astra?style=for-the-badge&label=release&color=5a4cf0" alt="Latest release"></a>
<a href="https://github.com/jgr-ry/Astra/releases"><img src="https://img.shields.io/github/downloads/jgr-ry/Astra/total?style=for-the-badge&color=2bd2ff" alt="Downloads"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-34c759?style=for-the-badge" alt="MIT License"></a>
<a href="https://github.com/jgr-ry/Astra/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/jgr-ry/Astra/ci.yml?branch=main&style=for-the-badge&label=CI" alt="CI"></a>
<br>
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows 10 and 11">
<img src="https://img.shields.io/badge/Linux-beta-FCC624?style=flat-square&logo=linux&logoColor=black" alt="Linux beta">
<img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2">
<img src="https://img.shields.io/badge/Rust-1.90+-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust">
<img src="https://img.shields.io/badge/SolidJS-1-2C4F7C?style=flat-square&logo=solid&logoColor=white" alt="SolidJS">
<img src="https://img.shields.io/badge/languages-EN%20%C2%B7%20ES%20%C2%B7%20CA-8a7dff?style=flat-square" alt="English, Spanish, Catalan">

<br><br>

<a href="https://github.com/jgr-ry/Astra/releases/latest"><img src="https://img.shields.io/badge/Download_for_Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows" height="44"></a>

<p>
<a href="#highlights">Highlights</a> ·
<a href="#install">Install</a> ·
<a href="#features">Every feature</a> ·
<a href="#privacy">Privacy</a> ·
<a href="#build">Build from source</a> ·
<a href="#contributing">Contributing</a>
</p>

</div>

---

**ASTRA** turns the top edge of your screen into a small, living island. It rests as a black pill, a notch or a drop that follows the pointer, and opens on its own when something needs you — or with one click when you need it: the music that is playing, what your coding agents are doing, a chat with the AI you choose, your notifications, the weather and your day, your iPhone and AirPods, Steam downloads, your local dev servers and builds.

It is **free and open source** (MIT), made by [JoseGR](https://github.com/jgr-ry), for **Windows 10 and 11** and, as a **beta, Linux**. No account, no cloud of its own, no telemetry: everything it keeps stays on your PC.

> *Don't show information — make information appear.*

<a id="highlights"></a>

## ✨ Highlights

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/island-en.jpg" alt="The island's alerts">
<h3>🏝️ An island that comes alive</h3>
Volume, Caps Lock, AirPods connecting, a build that finished, a call — each alert springs out of the island and folds back. <b>Every one has its own switch</b>, with ▶ to preview it.
</td>
<td width="50%" valign="top">
<img src="docs/readme/music-en.jpg" alt="Music and synced lyrics">
<h3>🎵 Music and synced lyrics</h3>
Whatever plays on Windows — Spotify, Apple Music, YouTube, VLC — with cover, seek bar, the equalizer and <b>karaoke lyrics</b>, also as one line in the closed island.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/readme/today-en.jpg" alt="Today and notifications">
<h3>☀️ Your day at a glance</h3>
Weather painted like the sky outside, hourly and 10-day forecast, your calendars with <b>Join</b> for Meet, Teams and Zoom, and Windows notifications that never get lost.
</td>
<td valign="top">
<img src="docs/readme/ai-en.jpg" alt="AI chat">
<h3>🤖 The AI you choose</h3>
Claude, OpenAI, Gemini, OpenRouter, Ollama or LM Studio — with fallback when one fails, files and screenshots, dictation with a local Whisper, and actions on your PC that always ask first.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/readme/dev-en.jpg" alt="Programming: servers and builds">
<h3>💻 Made for developers</h3>
Claude Code, Codex and Cursor permissions and questions answered from the island; your <b>local servers</b> (“Your site is at localhost:5173”) and <b>builds</b> with ✓/✗, and <code>astra run</code> to jump to the error in VS Code.
</td>
<td valign="top">
<img src="docs/readme/now-en.jpg" alt="In progress: Steam and Continue watching">
<h3>🎮 Games, series and what's in progress</h3>
Tap what is going on — a Steam download, a deploy, the screen recording — and its card opens with live progress. <b>Continue watching</b> remembers the episode and minute of every series.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/readme/apple-en.jpg" alt="AirPods, iPhone and calls">
<h3>🍏 iPhone and AirPods, like on a Mac</h3>
AirPods battery for each bud and the case, ear detection, sound that follows them; iPhone notifications, clipboard both ways, Siri and Apple Watch shortcuts, Find my iPhone and iCloud.
</td>
<td valign="top">
<img src="docs/readme/settings-en.jpg" alt="Settings">
<h3>🎛️ Every detail is yours</h3>
Settings in the style of macOS: drop, notch or island, themes and accent, what shows at the top, sounds, shortcuts, modes (Game, Work, Night) — everything can be switched off, and everything animates.
</td>
</tr>
</table>

<a id="install"></a>

## 📥 Install

1. Download **`ASTRA_<version>_x64-setup.exe`** from the [latest release](https://github.com/jgr-ry/Astra/releases/latest).
2. Open it. It installs for your user only (no administrator) in `%LOCALAPPDATA%\ASTRA`, and adds WebView2 first if your PC lacks it.
3. On first start ASTRA explains, in plain words, what it does with your data and waits for you; then a one-minute setup (drop, notch or island, features, theme, an AI if you want one).

> [!NOTE]
> The installer is not code-signed yet, so Windows SmartScreen may warn the first time: choose **More info → Run anyway**.

**Updates are automatic.** ASTRA checks this repository's releases at start and every 6 hours and needs nothing set up. When a new version is out it downloads it in the background and installs it by itself the next time you're not using the PC — never during a full-screen game, a call or a recording — then restarts on it and shows what's new. It only installs from this repository's releases, and checks each download against the SHA-256 GitHub gives for it. *Settings › Updates* lets you install right away, or turn either part off.

**Linux (beta):** the AppImage, `.deb` and `.rpm` are attached to each release. See [Linux support](#linux-beta) below.

<a id="features"></a>

## 🧭 Every feature

<details>
<summary><b>The complete list, area by area</b></summary>
<br>

| Area | What it does |
|---|---|
| **Drop and notch** | A drop on the top edge of any monitor that follows the pointer, falls towards it as it comes up and draws back into a bead at the edge, swings and stretches with springs, and opens where you click. Closed, it only takes the click near the top edge (6, 14 or 22 px, 14 by default, in *Settings › At the top*), so tabs and title bars below stay clickable, and it never covers a maximised window's minimise/maximise/close buttons. Or a **notch**: a black tab fixed at the top centre that shows a tiny view of what is going on. When a full-screen app comes to the front it **fades away** (and comes back the same way when it is gone); the volume alert still shows over it. **Every island alert has its own switch** (*Settings › Top*: the quick ones, and the iPhone’s, the AirPods’, “Welcome back”, “You left off at…”, Programming’s, modes and achievements), each with **▶** to see it in the island now. **Tap what is going on** (Steam downloading a game, a download, a CI run or a deploy, a parcel, the screen recording, a device low on battery) and the island opens its **In progress** card: its cover or icon, a live bar, what is downloaded, the speed and what is left, and what can be done (*View in Steam*, *Open*, *Stop*…); calls, agents, the timer, the weather and the rest open their own page. |
| **Panel** | Views with page dots: permission requests and questions always first, then the pages you choose, in your order (notifications, coding agents, music, integrations, today, timer, sound, files, system, chat). The closed notch shows what you choose too (alerts, agents, the timer, the next event, music, the time). A click on the closed drop opens the music while it plays (or the first page, in *Settings › Panel*). The drop can float a few pixels below the top edge. In notch mode it can live on the main screen, on the pointer's, or on **the screens you choose** (the others show the resting notch). |
| **Today** | The time and date, **your city's weather** (Open-Meteo; only the city's coordinates are sent) and **your next events** from up to 3 calendars (their private iCal link, kept in the system's secret store), with a notice a few minutes before. With the weather on, the page fits whole: **Forecast** and **Up next** share one card in tabs (your events first when one is within the hour). **Countdowns** to the dates you choose. |
| **Timer** | 5/10/15/25 minutes or a length of your own, with the countdown in the notch; it keeps running with the drop closed and rings when it ends. **Reminders in words** (“call Ana at 17:00”, “in 20 min”, in English, Spanish or Catalan) and a **quick note**, kept on the PC. |
| **Join meetings** | Google Meet, Teams, Zoom and Webex calls in your calendar get a **Join** button from a quarter of an hour before (Today, the event's notice, Good morning). The link stays in ASTRA: the drop only asks to join an event. |
| **While you were away** | Back after 10 minutes or more without a key or the mouse, the drop shows what arrived meanwhile (notifications, agents, downloads, reminders…), only if something did. **Good morning**: the first time back each day from 5:00, the weather, today's events and reminders, and what came overnight. Only the idle time is read, never which keys. |
| **Sound** | The main volume, the microphone (mute) and **each app's volume** and mute. **Sound output**: speakers, headphones or AirPods in one touch, from the Sound page or the palette (“Sound through…”). |
| **Camera and microphone** | A **green dot** in the notch and the island while an app uses the camera, a **yellow** one for the microphone alone, as on a phone; click it to see which apps (what Windows records for its own indicator; PulseAudio and `/proc` on Linux). During a call that view is one more page: you can still swipe to every other one. |
| **Dictation** | A microphone in the chat and the palette: speak and the words appear, to check before sending. **Whisper runs on your PC** (Rust, no service); the model (151 or 290 MB) is downloaded once, when you choose it, and checked. Your voice is never kept or sent. |
| **Files** | **Drop files on the island** and they stay on the **tray**, also after a restart; then **drag them into any app**, one by one or all at once (*Windows*). Below, the latest from Downloads, your screenshots and the folders you choose, by day, with filters, **Pinned** and a **search** that goes on through your folders. Copy, rename, move, compress and extract, send to the phone, copy a screenshot's text (read on the PC, *Windows*) or ask the AI. Deleting always means the Recycle Bin, with **Undo**, and nothing is ever replaced. Programs are only shown in their folder. |
| **Phone** | **Phone ↔ PC with [LocalSend](https://localsend.org)** (free, iPhone and Android), over your Wi-Fi: receive photos, files and messages (you Accept or Decline each one; optional PIN) and send files from the Files page. Off by default. |
| **Music** | What is playing (Windows media sessions / Linux MPRIS): title, artist, cover, progress you can drag to another point of the track (when the player allows it), play/pause/next/previous, colour taken from the cover. A new track crossfades its cover; pausing lets the level meter settle. **Synced lyrics** (LRCLIB, off until you turn them on with the button in Music; they are found even for “Remastered”, “feat.” or YouTube titles, are tried again when the connection comes back, and a song without words says so): karaoke in Music (click a line to go there) and the current line in the closed notch or island; a line too long to fit glides sideways once so it is read whole. **Swipe** on the island to change songs. **Te quedaste en…** (off until you turn it on, needs Music): where you left each series and film from what Windows says is playing (Netflix, Prime Video, Disney+, Max, Apple TV, Crunchyroll, Movistar+, Filmin, SkyShowtime, VLC and other players; YouTube videos on their own switch): season, episode and minute. With nothing playing, Music becomes **Seguir viendo** («T2 · E5 · 18 min left», the next episode once one is finished) and **Seguir** opens the service's search or the file again in VLC at that minute; starting the same show from earlier brings «Te quedaste en T2E5 · 31:20» to the island. Honest limits: services only say what they put in the window or media title (Netflix in a browser does not always say the series, and then nothing is kept), private windows of Chrome and Firefox are not seen, and a service is opened at its search, never at the exact second. |
| **Coding agents** | **Claude Code**, **Codex** and **Cursor** through one small relay (`astra-hook`): sessions and steps, live diffs per file (`+N −M`), permission requests you answer from the drop (Allow / **Always** for that exact command / Deny), Claude's multiple-choice questions answered from the drop, and a button to bring the session's terminal or open the project in VS Code. If ASTRA is closed or doesn't answer, the agent asks in the terminal exactly as it would without ASTRA. Hooks are never written without a preview, a fingerprint check and a backup. **Programming** (Settings › Coding agents, each off until you turn it on): **Your servers** — “Your site is at localhost:5173” when a dev server starts (vite, next, astro, uvicorn, flask, rails, a cargo-built binary…), a list in the island with Open, Copy and Stop (it asks first, and ends only that very process), and a red alert if one stops by itself with an error; **Builds and tests** — any cargo, npm/pnpm/yarn/bun, tsc, vitest, jest, pytest, dotnet, go, gradle, maven or make run shows as “cargo (astra) · 0:42”, then “✓ Done” or “✗ Failed” from the process’s real exit code (Windows; on Linux only that it ended), and with **`astra run <command>`** in front ASTRA also reads its output: cargo’s progress and each error with its file and line, a tap opening VS Code right there (*Add to the terminal* puts `astra` on your user PATH). |
| **AI chat** | Ask from the drop. Answers come with light formatting (bold, lists, code with a copy button, links); copy an answer, ask again (or ask another AI), edit your last question. Attach files (paperclip or drop them on it — you see what they are, with thumbnails, before letting go — up to 5 per question, in any turn) or **a screenshot of the drop's screen** (without ASTRA in it, previewed before sending). **Claude**, **OpenAI**, **Google Gemini**, **OpenRouter**, **Ollama** and **LM Studio** (local, no key). You pick the AI in Settings or in the chat; if it can't answer (no credit, rate limit, network, no key…), the next one in your order answers, and if none can, the chat says why for each one, with the fix at hand. A model that is missing or retired is replaced from the provider's own list. Cloud AIs are used through their APIs, which are paid separately from ChatGPT or Claude Pro/Max plans; Gemini and OpenRouter's `:free` models have free tiers. The conversation is kept, even across restarts, until you end it or leave it unused for the time you choose (30 min by default). |
| **Actions on your PC** | Ask the chat to *open Spotify*, *open the Bluetooth settings*, *find my October invoice*, *open it*, *pause the music*, *turn the volume down*… Each action is a card in the chat: **Allow**, **Always** (for that kind of action) or **No**; *Settings › Artificial intelligence* lists every kind as Ask / Always / Never. Apps from the Start menu (or the applications menu), Windows Settings pages, web pages and app links (Spotify, Steam, Discord, WhatsApp, Teams…), your own folders searched by name; only files a search found (or that you attached) are opened or read, and programs never. No commands. |
| **Integrations** | Stripe, Vercel, GitHub (your open PRs with their CI and review, review requests, your repositories' default-branch CI and your contribution calendar, on a page of its own; alerts when CI finishes or breaks), Cal.com, n8n, Resend and Notion: small tiles in the drop and an alert when something happens. **Live on the island**: GitHub Actions runs, Vercel deployments, Stripe payments and Cal.com bookings. Connecting is **Connect**: the page where the key is made opens (GitHub's already filled in), you paste it and ASTRA checks it with the service before keeping it (“Connected as …”, or exactly what is wrong). Switched off or without a key, nothing is requested. |
| **Command palette** | A global shortcut (default **Ctrl+Alt+Space**; if another app owns it, **Alt+Shift+Space**, and Settings tells you) opens the drop with a search box: actions, apps, files, Windows Settings pages and ASTRA's own, a **calculator and converter**, clipboard history (in memory only, shown only when you search), “Send to phone” or a question for the AI. With **text selected in any app**, it offers to summarise, translate, correct and improve or explain it, or a question about it (nothing is sent until you choose); the answer can **replace the selection** (Windows) or be copied. On Linux, put `astra --palette` on a key of your desktop. |
| **Windows notifications** | Optional, with Windows' permission: the drop opens on the one that just arrived (or on the list, or not at all), the list is grouped by app, tapping one opens its app, and an app can be muted from its card; each app shows its own logo (from its package, the Start menu or its program). ASTRA can hide Windows' own banners for those apps and puts them back when you switch it off or quit. *(Windows)* |
| **System and game mode** | CPU, memory, disk and battery (read only while the view is open). With a full-screen app, agent requests go back to the terminal, alerts wait and sounds keep quiet; the volume alert still shows over it (notch and island), and while you present Windows' own pop-up shows instead. |
| **Automations** | WHEN / IF / THEN rules: time and days, music, coding agents, full screen, battery, integrations → Do not disturb, music, open the drop on a view, a note, open an https link. Templates and "Try it now". |
| **Backups** | `.astra-backup` files (readable JSON) with all settings and **no secrets**; restore with a preview; the current settings are saved first. |
| **Updates** | *Settings › Updates*: check, download with progress and install (Windows installer, Linux AppImage); a note in the drop when there is a new version, and **what's new** once after updating. It looks by itself at start and every 6 hours (switch off). Versions are [the Releases of this repository](https://github.com/jgr-ry/Astra/releases) ([`tools/release/README.md`](tools/release/README.md)). |
| **Calls** | WhatsApp, Teams, Discord… ringing on the PC: a big card with **Open**, a green pill that shakes, a red one for a missed call. Never in Do not disturb or over a full-screen app. **During a call**, iPhone style: the app, how long, **Mute** (that app's microphone), **Open** and **Hang up** (Teams and Zoom, which have a shortcut for it; others don't let anyone hang up from outside), every button animated. Switch in *Settings › At the top*. *(Windows)* |
| **Notifications, smarter** | **Verification codes** with a private Copy (not in the clipboard history, cleared after 2 minutes), **parcels** on their way, **internet and VPN** changes, **Caps/Num Lock**, and, with an AI, **summarise** a pile of notifications (only when you press it, never from muted apps). Countdowns to the dates you choose. |
| **Games and your PC** | **Steam**: downloads with cover and speed, “Ready” with **Play**, how long you played and the week's play time (Steam's files on your PC, no account). **Printer** queue, **screen time** per app (only in Settings), **screenshots** with actions and **screen recording** (MP4 with the PC's sound and your microphone, which you can switch off). **Presentation mode**: while you present or share the screen (PowerPoint, Teams, Zoom, Meet), ASTRA hides and turns Do not disturb on. *(Windows)* |
| **“Hey ASTRA”** | Off by default: say the phrase and give an order, Siri-style and without any AI (instant, even with the chat off): “Open Spotify” (several matches are shown to tap), “Find the budget file” (the palette), “Open Bluetooth settings”, “Open the music”, “Turn it up”, “Lock the computer”, “Take a screenshot”, “Record the screen”, “What time is it?”, timers, reminders, modes, your home. Anything else goes to the AI (can be turned off), which also opens apps and pages for you without asking; files, links and the screen still ask in the island. “What's on screen?” only when you ask. Listening for the phrase happens on your PC and nothing is kept. |
| **Home** | Your **Home Assistant** (address and token you give): tiles in the palette and by voice. Off by default. |
| **Apple** | **AirPods** like on an iPhone (case and buds battery, from their Bluetooth announcements, the last known kept with its age), **“AirPods connected”** (a pill in the island with each bud's and the case's battery), **automatic ear detection** (one out pauses, back in plays on what ASTRA paused), **noise control** (Noise Cancellation, Transparency, Adaptive; experimental, Linux only: Windows would need a driver), **switch to the PC automatically** (put your AirPods in while they're connected to this PC and the sound moves to them, with “Sound on your AirPods” and a tap to undo; it never overrides an output you picked in the last 3 minutes, and can go back to the previous output once both are out for a few minutes), a **loud audio warning** like the iPhone's (an *estimate* of the week's exposure through the AirPods from Windows' volume and peak meter against the WHO's 80 dB / 40 h, optionally lowering the volume; Windows only, not calibrated as Apple's is), **“Forgot your AirPods”** (the PC locked and your AirPods still heard next to it over Bluetooth, said when you're back and in “While you were away”; Windows only), files to the iPhone, **iPhone Shortcuts** to the island (a server on your home network with a secret key), and on the same key: **your iPhone's Focus** turns on Do not disturb or an ASTRA mode (and only what it did goes back when it ends), **Open on the PC** from the iPhone's share sheet (a link waits for your click, text to copy), **Send to PC** from the iPhone's share sheet (photos, videos and files over your home Wi-Fi into Downloads\ASTRA del iPhone or a folder you pick, HEIC kept as is, a card in the island with Open, Show in folder and drag-out, tagged «Del iPhone» in Files; programs are kept but never opened) and **your iPhone's battery** next to the PC's with a low-battery alert, **“Hey Siri” and the Apple Watch control the PC** (one Shortcut per phrase, from a fixed list you choose: lock, screen off, music, volume, Do not disturb, modes, screenshot, palette, recording; never free commands), **the clipboard both ways** (“Copy to PC” from the share sheet, text or a PNG; “Paste from PC”, never while locked nor a private copy), **your iPhone's Reminders** in Today and the palette (sent by an iPhone automation: Apple has no public API for them) and **notes for the iPhone's Notes** queued from the palette, **lock the PC when you walk away** with your paired iPhone (ASTRA checks every 15 s whether it's in range; no data exchanged), **turn the screen on when you come back** with it (two answers in a row, so walking past the door does not count; Windows still asks for your PIN or password: no app can unlock it) and **«Welcome back»** in the island right after you unlock (how long you were away and what arrived meanwhile: notifications, missed calls, agents waiting or finished, downloads finished; «all quiet» if nothing). Each one off until you turn it on. |
| **iPhone notifications with their app** | What Windows' **Phone Link** mirrors from your iPhone shows as its app's — WhatsApp, Messages, Phone, Mail, Calendar… with its own logo and an **iPhone** badge, grouped by app; calls to the iPhone get the big call card (**Open** opens Phone Link; you answer in Windows' banner), missed ones the red pill, SMS codes the big code with **Copy**. Read on the PC from the notification's text, nothing leaves it. Off by default (*Settings › iPhone and AirPods*). *(Windows)* |
| **iCloud** | **iCloud Calendar on Today** (CalDAV): *Connect* opens account.apple.com, you make an app-specific password, paste it with your Apple ID and tick the calendars to show; recurring events, reminders and video-call buttons as with the other calendars. **iPhone photos in Files**: with iCloud for Windows (Photos on), new photos and screenshots from the iPhone appear next to the PC's (“From the iPhone”), draggable, HEIC included (a generic thumbnail without Microsoft's HEIF extension); an optional “New photo from the iPhone” alert. **Contact photos**: with iCloud connected, your iCloud contacts (CardDAV) are kept on the PC as names, numbers and 96 px photos, so the big call card (Phone Link, WhatsApp, Teams…) and iPhone messages show the person's photo and name, found by number (E.164 with your region, e.g. +34) or name; refreshed daily or on demand. **Favorite in Apple Music**: a ♥ in Music while Apple Music for Windows plays, pressing the app's own Favorite button through UI Automation (Windows' media controls have no “like”); hidden when the button cannot be found. All off by default, in *Settings › iPhone and AirPods*. |
| **The island on your phone** | A page on your home network (QR in *Settings › iPhone and AirPods*, kept on the Home Screen): music and volume, coding agents with **Allow / Deny**, the PC's latest notifications (codes never) and the **clipboard** both ways, only when you ask (“Send to phone” in the palette). Its own secret link; optional **HTTPS** with an authority of ASTRA's the iPhone trusts once. Off by default. |
| **PC alerts on the iPhone** | With the island on your phone over HTTPS and on the Home Screen (iOS 16.4+): the alerts you tick — a code agent waiting for permission, a timer or reminder ending, a download finishing, a call missed on the PC, low PC battery — arrive as real iPhone notifications through **Web Push**, even with the page closed. **Find my iPhone** in the palette sends one with sound (“Your PC is looking for you”); it only rings if the iPhone isn't silenced, so **Open Find My** (icloud.com/find) is right there. **Live activity**: with the page open, the PC's timer, download, agent at work or screen recording at its top (a real Live Activity needs a native app). Each off by default. |
| **Personality** | **The orb**: a sphere of light at the far left of the resting notch and island (switch it off in *Settings › At the top*, Home or Personality), Siri-like, that sleeps, listens, speaks, celebrates and warns. **Modes** Work, Game and Night in one touch, and small **achievements**. Each one can be switched off. |
| **Settings** | In the style of macOS: a **Home** page with a live preview and quick switches, a search that takes you to the exact row and **‹ Back** to where you were (also Alt+← and the mouse's back button). Features in five groups (music and screen, AI and voice, alerts, connections, desktop), everything reachable with the keyboard. General and Features (each part on or off, in one place); *The drop*: At the top, Panel, Today, Appearance, Personality; *Alerts*: Alerts and quiet, Sounds (what makes a sound, each one to hear and switch off); *AI and agents*: Artificial intelligence, Coding agents, Dictation and voice, Automations; *Connections*: Integrations, Phone, **iPhone and AirPods** (in four tabs: AirPods, iPhone, iCloud, Shortcuts; the search opens the tab a setting is in), Home; *Keyboard and accessibility*: Keyboard and clipboard, Accessibility (text size, contrast, transparency, motion); *Your PC*: Usage and battery, Privacy & security, Backups, Updates, Developer; About. English, Spanish and Catalan, switched live. |
| **Appearance** | Light or dark theme, a black or white drop, and the accent colour: **Windows'**, **ASTRA's blue** or **your wallpaper's** (its main colour, softened so text on it reads, followed when the wallpaper changes, slideshows too). **Liquid Glass** (off by default): the island, the drop, the panel and Settings as tinted glass with a lit rim; Settings blurs what is behind it for real (Windows 11 22H2+ Acrylic), the island's glass is a tint that darkens over a light wallpaper so text always reads, and the closed notch stays black. Solid again with *Reduce transparency*; stronger edges with *Increase contrast*; changes fade in, at once with reduced motion. |
| **Laptops** | Battery saver (fewer animation frames) only on portable PCs, following Windows' energy saver or low battery. |
| **Smooth and light** | Nothing appears or vanishes abruptly: what was in the island shrinks away as it closes, what you dismiss slides off and folds, options unfold as you switch them on — and nothing moves with *Reduce motion* (ASTRA's or Windows'). At rest WebView2 keeps less in memory, a single Whisper is shared by dictation and “Hey ASTRA”, and sound is suspended between alerts (`tools\dev\perf.cmd` shows the memory per process). |
</details>

<a id="linux-beta"></a>
<details>
<summary><b>Linux (beta) support</b></summary>
<br>

| | X11 | Wayland (KDE, wlroots, COSMIC) | Wayland on GNOME |
|---|---|---|---|
| Drop that follows the pointer | yes | no (notch only) | no (notch only) |
| Notch | yes | layer-shell, anchored at the top | through XWayland |
| Click-through outside the shape | yes | yes | yes |
| Full-screen detection | yes | no | no |

Music via MPRIS, keys in the Secret Service (GNOME Keyring, KWallet), battery from `/sys`, start with the session via `~/.config/autostart`. Not available yet on Linux: notifications, global shortcuts (the palette opens with `astra --palette`), clipboard history, bringing a session's terminal forward, pasting an answer over the selection. Details: [`docs/adr/0009-linux-beta.md`](docs/adr/0009-linux-beta.md).
</details>

<a id="privacy"></a>

## 🔒 Privacy

- **No server, no account, no telemetry, no ads.** Nothing is ever sent to the author. Before anything starts, ASTRA shows what it does with your data and waits for you to accept it.
- **Your data stays on your PC.** Settings and state live in `%LOCALAPPDATA%\ASTRA\` (Linux: `~/.local/share/astra/`); keys and tokens go to the system's secret store (Windows Credential Manager, Linux Secret Service), never to a file or a backup.
- **Something leaves only when you use a feature that needs it**, and only to that service: the AI you choose, your integrations, the weather for your chosen city, your calendars, lyrics (off by default), and the update check here on GitHub.
- **Off until you turn it on:** iPhone, AirPods, iCloud, the phone link, “Hey ASTRA”, lyrics, *Continue watching*, Programming and more.

<details>
<summary><b>Every detail: what is read, what is kept, what leaves and where to</b></summary>
<br>

- **No server, no accounts, no telemetry, no ads.** Nothing is sent to JoseGR. Before anything starts, ASTRA shows what it does with your data and waits for you to accept it (*Settings › Privacy & security* has every detail: what leaves the PC, where to, what and when).
- What leaves your computer, only when you use the feature: the chat to the AI you choose (and the next one you switched on if it fails), integrations to their services, the weather to Open-Meteo, calendars to their links, the playing song's title, artist, album and length to LRCLIB for its lyrics (off until you turn them on), the dictation model's one-time download from huggingface.co (never your voice), your own Home Assistant at the address you give, and a look for updates at github.com/jgr-ry/Astra (Releases) at start and every 6 hours (switch off in *Settings › Updates*).
- Everything stays on your computer: settings in `%LOCALAPPDATA%\ASTRA\` (Windows) or `~/.local/share/astra/` (Linux, folder `0700`).
- API keys and tokens go to the system's secret store (Windows Credential Manager, Linux Secret Service), never to a file, and are masked in logs.
- Nothing is sent to an AI without you asking: only what you type, the files you attach, the screenshot you take with its button (shown before it goes) and what an action shares once you allow it (the names a search finds, a file it reads), which its card says first. The conversation is kept on this computer (`state/chat.json`, not in backups) until you end it or the time you chose passes; screenshots are deleted once sent.
- The agents' pipe (Windows) or socket (Linux) is per user; the relay checks the other end is you and never lets it act as you.
- Each window gets only the commands it needs; of the settings, the drop can only change Do not disturb and the chat's AI ("Always" on an action card is saved by ASTRA itself, answering that card).
- The weather is asked with your chosen city's coordinates only, never your location; calendar links are secrets (system store), only https.
- iCloud Calendar (off until you connect it): only your calendar requests go to Apple (caldav.icloud.com), with your Apple ID and an app-specific password kept in the system store (never in a file or a backup), over https and only to icloud.com servers. iPhone photos (off by default) are read from iCloud for Windows' folder on the PC; nothing is sent.
- Contact photos (off by default): your contacts are only read from Apple (contacts.icloud.com) with the same credentials, once a day; they are kept on this PC only (`state\contacts.json`, never in backups) and deleted when you turn it off or disconnect iCloud. A photo behind a link is fetched only from icloud.com. Nothing is ever uploaded. Favorite in Apple Music (off by default) reads only the buttons of Apple Music's playback bar, on the PC. «Te quedaste en…» (off by default) keeps what you watched only on this PC (`state\watching.json`, at most 50 titles, never in backups) and sends nothing anywhere. Programming (off by default) reads only your PC’s list of processes and listening ports and the command line of programming tools, asks `127.0.0.1` once for a new server’s page title (never the network), keeps nothing, and `astra run` talks to ASTRA over a channel only your user can open.
- The phone (LocalSend) is off until you turn it on; on, ASTRA listens on port 53317 of your home network, takes nothing without your Accept (and the PIN, if you set one), saves to *Downloads › ASTRA* and never opens what arrives (on Windows it is marked as downloaded from the internet). Before sending, the phone's certificate is checked against the one it announced.
- iPhone Shortcuts, the island on your phone and each of the iPhone's own (Focus, Open on the PC, battery, Send to PC, “Hey Siri”, the clipboard, Reminders, notes) are off until you turn them on; on, ASTRA listens only for addresses of your home network, each with its own secret (system store). From the phone you can only press music buttons, allow or deny the permission on screen (never “Always”) and pass text between clipboards when you ask; a notification with a verification code shows none of its text. “Paste from PC” gives a Shortcut only the text you copied, never while the PC is locked nor a private copy (password managers, ASTRA's codes); Siri can only ask for the actions you leave on; the iPhone's reminders (the latest set), the notes waiting for it, its latest battery level and the Focus being followed are kept in ASTRA's state folder until you switch them off. With HTTPS on, plain HTTP only serves the page that explains it and the authority's certificate. Send to PC only writes into the folder you chose, never over another file, at most the size you set; Windows marks each file as downloaded from the internet and ASTRA never opens a program that arrives that way.
- PC alerts on the iPhone and Find my iPhone (off by default) are the one thing the island on your phone sends outside your home: each alert goes to Apple's push service (web.push.apple.com, only that host, no redirects), encrypted for your iPhone (RFC 8291) so Apple delivers it without reading it; it sees when and how big. ASTRA's signing key (VAPID) and the iPhones' subscriptions stay in the system store. Verification codes and keys are never sent; a few alerts a minute at most; an iPhone Apple says is gone is forgotten. A new phone link forgets every iPhone.
- “Hey ASTRA”, presentation mode, screen time and the AirPods' battery are read on the PC: no audio is kept (a screen recording keeps the microphone only in its video, only while it records, with the microphone switch on; Windows shows the microphone in use meanwhile), windows are read by class and title (never their content, titles never logged), Bluetooth is only listened to, never connected (but for noise control on Linux, which opens a link to your own AirPods; with “Lock when you walk away” on, ASTRA also asks every 15 s whether your paired iPhone is in range, and every 5 s while the PC is locked by it with “Turn the screen on when you come back”; no data is exchanged). “Welcome back” reads your Windows account's name on the PC (unless you write another) and counts what the drop already holds; nothing leaves the PC. With the loud audio warning on, only the output's volume and peak meter are read (a number once a second while the AirPods play, never the sound), and only each day's estimated exposure is kept, seven days, in `state/hearing.json`.
</details>

*Settings › Privacy & security* shows all of this inside the app, always up to date. Found a security issue? Please read [SECURITY.md](SECURITY.md).

<a id="build"></a>

## 🛠️ Build from source

<details open>
<summary><b>Requirements</b></summary>
<br>

**Windows 10 / 11**

- [Rust](https://rustup.rs) 1.90 or newer (MSVC toolchain, the `rustup` default on Windows)
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++**
- [Node.js](https://nodejs.org) 20 or newer (CI uses 22) and Git
- WebView2 (included in Windows 11)

**Linux (beta)** — Ubuntu 22.04 or newer, or the equivalent packages:

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libssl-dev libdbus-1-dev libxdo-dev build-essential curl git
# optional: the notch as a real top layer on Wayland (KDE, wlroots, COSMIC)
sudo apt-get install -y libgtk-layer-shell0
```

</details>

```bash
git clone https://github.com/jgr-ry/Astra.git
cd Astra
npm ci                      # UI dependencies
cargo build -p astra-hook   # the coding agents' relay (Claude Code, Codex, Cursor)
npm run tauri dev           # run ASTRA with hot reload
```

The island appears at the top of the screen and an ASTRA icon in the tray (right-click it for Settings and Quit). The first build takes a few minutes.

| Task | Command |
|---|---|
| Release build | `npx tauri build --no-bundle` → `target/release/astra(.exe)` |
| Windows installer (NSIS) | `npm run installer` |
| Linux packages (AppImage, .deb, .rpm) | `npm run tauri build -- --config crates/astra-app/bundle/linux.json` |
| UI only, in a browser (no Rust) | `npm run dev` → `http://localhost:1420/?island&media&open=media` |
| Rust tests | `cargo test --workspace` |
| UI tests and types | `npm test` · `npx tsc --noEmit` |
| Format and lint | `cargo fmt --all --check` · `cargo clippy --workspace --all-targets -- -D warnings` |

CI ([`ci.yml`](.github/workflows/ci.yml)) runs all of them on Windows and Ubuntu on every push. On Windows, `tools\dev\` has double-click helpers: `check.cmd` (everything above, log in `.astra-dev\check.log`), `run.cmd`, `settings.cmd`, `installer.cmd` and `sim-claude.cmd` (a simulated Claude Code session through the real relay).

<details>
<summary><b>Project layout</b></summary>
<br>

```text
crates/astra-core       pure logic: settings, event bus, agents, AI streams, diffs, automations, parsers,
                        i18n, the island's physics (no Tauri, no OS calls — heavily tested)
crates/astra-platform   Windows (Win32/WinRT) and Linux (X11, Wayland, D-Bus, /sys): monitors, windows,
                        media, notifications, audio, Bluetooth, secrets, processes and ports
crates/astra-hook       the coding agents' relay and the `astra` command-line helper (`astra run`)
crates/astra-voice      local speech recognition (Whisper on candle, pure Rust)
crates/astra-app        the astra binary (Tauri 2): start-up, tray, windows, services, commands
ui/src                  SolidJS: the island and its views, state stores, Settings, setup
locales/                texts shared by Rust and the UI (en-US, es-ES, ca-ES)
docs/                   architecture decisions (adr/), status and QA (dev/), brand
tools/                  dev helpers (dev/) and release tooling (release/)
```

Design decisions are recorded in [`docs/adr/`](docs/adr/); the architecture overview is [`ASTRA_ARCHITECTURE.md`](ASTRA_ARCHITECTURE.md).

</details>

<details>
<summary><b>First steps and troubleshooting</b></summary>
<br>

- **Settings**: the first start walks you through the basics; later, tray icon → *Settings* (or `astra --settings`). *Features* switches off whatever you don't use.
- **Coding agents**: *Settings › Coding agents* → *Connect Claude Code…* (or Codex, or Cursor). You see the exact change to the agent's config before anything is written, and a backup is kept.
- **AI**: *Settings › Artificial intelligence* → connect the AIs you use and set their order. *Sign in with OpenRouter* needs no key; keys in environment variables and a running Ollama / LM Studio show up under *On this PC*.
- **Palette**: press **Ctrl+Alt+Space** from any app (if another app owns it, ASTRA uses Alt+Shift+Space and *Settings › Keyboard* says so).
- **Agents don't show up**: check *Settings › Coding agents* says *Connected*, and that `astra-hook` was built when running from source.
- **Linux, Wayland**: the drop can't follow the pointer there, so the notch is used; without `libgtk-layer-shell0` it is a normal always-on-top window (`ASTRA_LAYER_SHELL=0` turns layer-shell off).
- **Logs**: `%LOCALAPPDATA%\ASTRA\logs` or `~/.local/share/astra/logs` (*Settings › Developer* for more detail).

</details>

<a id="contributing"></a>

## 🤝 Contributing

Contributions are welcome — bug reports, ideas, translations and pull requests. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first: it explains how to set up the project, the checks a change must pass and the few house rules (every feature can be switched off, everything that appears or disappears animates, and privacy claims are checked against the code).

If ASTRA is useful to you, a ⭐ on the repository helps others find it.

## 📄 License

ASTRA is released under the [MIT License](LICENSE) © 2026 JoseGR. The open-source components it is built with keep their own licences — see *Settings › About › Open-source components* or [`crates/astra-app/licenses/open-source.txt`](crates/astra-app/licenses/open-source.txt). Weather data by [Open-Meteo.com](https://open-meteo.com) (CC BY 4.0).

<div align="center">
<br>
<img src="docs/brand/astra-logo.svg" width="56" alt="">
<br>
<sub>Made with care by <a href="https://github.com/jgr-ry">JoseGR</a> · Apple, AirPods, iPhone, Steam and other names belong to their owners; ASTRA is not affiliated with them.</sub>
</div>
