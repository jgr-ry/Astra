# ASTRA

**[English](#english) · [Español](#español)**

---

## English

*Don't show information: make information appear.*

ASTRA is a small, always-there layer for the desktop. It lives on the top edge of the screen as a black **drop** that follows the pointer (or as a fixed **notch** at the top centre) and opens into a panel when something needs you or when you ask for it: the music that is playing, what your coding agents are doing and asking, your services, a chat with the AI you prefer, a command palette, your system's load. When nothing is going on, it stays out of the way and lets clicks through.

Made by **JoseGR**. It runs on **Windows 10 and 11** (version **0.5.1**) and, as a **beta, on Linux**. It is built with [Tauri 2](https://tauri.app), Rust and SolidJS. No account, no cloud, no telemetry. Download: [github.com/jgr-ry/ASTRA-UPDATES](https://github.com/jgr-ry/ASTRA-UPDATES).

> Status: **M2**. What was measured and how: [`docs/dev/M2.md`](docs/dev/M2.md). Latest full review and tests: [`docs/dev/QA.md`](docs/dev/QA.md). Architecture: [`ASTRA_ARCHITECTURE.md`](ASTRA_ARCHITECTURE.md). Decisions: [`docs/adr/`](docs/adr/).

### Features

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
| **Files** | Your latest **screenshots** and **finished downloads**: copy a screenshot's text (read on the PC, *Windows*), ask the AI about it, open it, or **drag it to any app**. Programs are only shown in their folder. |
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
| **Updates** | *Settings › Updates*: check, download with progress, verify the signature and install (Windows installer, Linux AppImage); a note in the drop when there is a new version, and **what's new** once after updating. It looks by itself at start and every 6 hours (switch off). Every package is signed by JoseGR and nothing unsigned is installed. Versions are published in [`jgr-ry/ASTRA-UPDATES`](https://github.com/jgr-ry/ASTRA-UPDATES) ([`tools/release/README.md`](tools/release/README.md)). |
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

#### Linux (beta)

| | X11 | Wayland (KDE, wlroots, COSMIC) | Wayland on GNOME |
|---|---|---|---|
| Drop that follows the pointer | yes | no (notch only) | no (notch only) |
| Notch | yes | layer-shell, anchored at the top | through XWayland |
| Click-through outside the shape | yes | yes | yes |
| Full-screen detection | yes | no | no |

Music via MPRIS, keys in the Secret Service (GNOME Keyring, KWallet), battery from `/sys`, start with the session via `~/.config/autostart`. Not available yet on Linux: notifications, global shortcuts (the palette opens with `astra --palette`), clipboard history, bringing a session's terminal forward, pasting an answer over the selection. Details: [`docs/adr/0009-linux-beta.md`](docs/adr/0009-linux-beta.md).

### Privacy and security

- **No server, no accounts, no telemetry, no ads.** Nothing is sent to JoseGR. Before anything starts, ASTRA shows what it does with your data and waits for you to accept it (*Settings › Privacy & security* has every detail: what leaves the PC, where to, what and when).
- What leaves your computer, only when you use the feature: the chat to the AI you choose (and the next one you switched on if it fails), integrations to their services, the weather to Open-Meteo, calendars to their links, the playing song's title, artist, album and length to LRCLIB for its lyrics (off until you turn them on), the dictation model's one-time download from huggingface.co (never your voice), your own Home Assistant at the address you give, and a look for updates at github.com/jgr-ry/ASTRA-UPDATES at start and every 6 hours (switch off in *Settings › Updates*).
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

### Install (Windows)

Download `ASTRA_<version>_x64-setup.exe` from [github.com/jgr-ry/ASTRA-UPDATES](https://github.com/jgr-ry/ASTRA-UPDATES) and run it. It shows ASTRA's licence to accept and installs for your user only (no administrator), in `%LOCALAPPDATA%\ASTRA`, in English or Spanish:

- **What it needs comes first**: WebView2 (part of Windows 11) is installed before ASTRA only if it is missing, with Microsoft's installer carried inside (it then needs internet). The C++ runtime is inside ASTRA's programs. Nothing else is installed.
- The installer is not signed yet: downloaded from the internet, Windows SmartScreen warns the first time (*More info* → *Run anyway*).
- **First start**: the language (Windows' own is recommended), then the notice of what ASTRA does with your data (nothing starts until you accept it; closing it closes ASTRA), then a short setup — drop or notch, which features to use, start with Windows and theme, and an AI to connect (optional). *Skip setup* leaves the defaults; everything is in Settings afterwards, and *Settings › General › First-run setup* shows it again. Someone updating from an earlier version only sees the notice.
- **Uninstall** from *Settings › Apps › Installed apps*. Your settings and keys stay unless you tick *Delete the application data*: then ASTRA's keys (Credential Manager), settings, state, logs and backups go too. The Claude Code / Codex / Cursor relay stays while one of them still uses it (remove it in *Settings › Coding agents* first).

### Requirements

**Windows 11**

1. [Rust](https://rustup.rs) 1.90 or newer, MSVC toolchain (the `rustup` default on Windows).
2. [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++**.
3. [Node.js](https://nodejs.org) 20 or newer (CI uses 22).
4. WebView2 (comes with Windows 11).
5. Git.

**Linux (beta)** — Ubuntu 22.04 or newer, or the equivalent packages:

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libssl-dev libdbus-1-dev libxdo-dev build-essential curl git
# optional: the notch as a real top layer on Wayland (KDE, wlroots, COSMIC)
sudo apt-get install -y libgtk-layer-shell0
```

Plus Rust (`curl https://sh.rustup.rs -sSf | sh`) and Node.js 20 or newer.

### Install and run locally

1. **Get the code**

   ```bash
   git clone https://github.com/jgr-ry/Astra.git
   cd Astra
   ```

2. **Install the UI dependencies**

   ```bash
   npm ci
   ```

3. **Build the agents' relay** (needed for Claude Code, Codex and Cursor; ASTRA copies it to its own folder at start)

   ```bash
   cargo build -p astra-hook
   ```

4. **Run ASTRA in development** (hot reload for the UI, Rust rebuilt on change)

   ```bash
   npm run tauri dev
   ```

   The drop appears on the top edge of the screen and an ASTRA icon in the tray (right-click it for Settings and Quit). The first build takes a few minutes.

5. **Or build a release and run it**

   ```bash
   npx tauri build --no-bundle
   # Windows: target\release\astra.exe     Linux: target/release/astra
   ```

6. **Build an installer** (optional)

   ```bash
   npm run tauri build -- --config crates/astra-app/bundle/windows.json   # Windows: NSIS installer
   npm run tauri build -- --config crates/astra-app/bundle/linux.json     # Linux: AppImage, .deb and .rpm
   ```

   Output in `target/release/bundle/`. GitHub Actions builds both (workflow `Installers`, on a `v*` tag or by hand).

On Windows, `tools\dev\` has double-click shortcuts: `check.cmd` (format, lint, tests and release build, log in `.astra-dev\check.log`), `installer.cmd` (a test installer and its generated NSIS script in `.astra-dev\installer`), `run.cmd` (start the release build), `settings.cmd` (open Settings) and `sim-claude.cmd` (a simulated Claude Code session through the real relay).

To iterate on the look only, `npm run dev` serves the UI in a browser without Rust (`?agent`, `?approval`, `?question`, `?notifications` fake some states).

### First steps

1. **Settings**: the first start walks you through the basics (above); later, tray icon → *Settings*, or run `astra --settings`. The drop or the notch is in *Drop*, and *Features* switches off whatever you don't use.
2. **Coding agents**: *Settings › Coding agents* → *Connect Claude Code…* (or Codex, or Cursor). You see the exact change to `~/.claude/settings.json`, `~/.codex/hooks.json` or `~/.cursor/hooks.json` before anything is written; a backup is kept. Codex asks you to trust new hooks with `/hooks`.
3. **AI chat**: *Settings › Artificial intelligence* → connect the AIs you use and set their order. *Create a key* opens the right page and, on Windows, the key you copy there is recognised when you come back; *Sign in with OpenRouter* needs no key at all; keys already in environment variables (`OPENAI_API_KEY`…) and a running Ollama / LM Studio show up under *On this PC*.
4. **Integrations**: *Settings › Integrations* → switch one on and connect it the same way (GitHub's key page already asks for read-only access, and a signed-in GitHub CLI can be used directly).
5. **Palette**: press **Ctrl+Alt+Space** from any app.

### Tests

```bash
cargo test --workspace     # Rust: core, platform, and the relay as a real process
npm test                   # UI (vitest)
npx tsc --noEmit           # UI types
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

CI (`.github/workflows/ci.yml`) runs all of them on Windows and Ubuntu 22.04 on every push.

### Project layout

```text
crates/astra-core       pure logic: versioned settings, event bus, agents, AI streams, diffs, automations,
                        backups, integrations parsing, i18n, drop physics (no Tauri, no OS calls)
crates/astra-platform   Windows (Win32/WinRT) and Linux (X11, D-Bus, /sys): monitors, cursor, windows,
                        media, notifications, power, secrets, autostart
crates/astra-hook       the coding agents' relay (stdin → pipe/socket → stdout)
crates/astra-app        the astra binary (Tauri 2): start-up, tray, windows, services, commands
ui/src                  SolidJS: drop/notch body, panel views, state stores, Settings, i18n
locales/                texts shared by Rust and the UI (en-US, es-ES, ca-ES)
docs/                   decisions (adr/) and status, measurements and QA (dev/)
tools/dev/              Windows helper scripts
tools/release/          update signing key (made on your PC) and the update manifest
```

### Troubleshooting

- **The palette shortcut does nothing**: another app owns it; *Settings › Keyboard shortcuts* shows what was registered and lets you change it.
- **Coding agents don't show up**: check *Settings › Coding agents* says *Connected*, and that `astra-hook` was built (step 3) when running from source.
- **Linux, Wayland**: the drop can't follow the pointer there (Wayland doesn't allow it); the notch is used. Without `libgtk-layer-shell0`, it is a normal always-on-top window. `ASTRA_LAYER_SHELL=0` turns layer-shell off.
- **Linux, keys**: a locked keyring may ask to be unlocked the first time ASTRA reads a key.
- Logs: `%LOCALAPPDATA%\ASTRA\logs` or `~/.local/share/astra/logs` (*Settings › Developer* for more detail).

### Licence

© 2026 JoseGR. All rights reserved. ASTRA is free to install and use for personal purposes under the terms in [`LICENSE`](LICENSE); copying, modifying, selling or redistributing it requires JoseGR's permission. The open-source components ASTRA is built with keep their own licences: *Settings › About › Open-source components*.

---

## Español

*No mostrar información: hacer que la información aparezca.*

ASTRA es una capa pequeña y siempre presente en el escritorio. Vive en el borde superior de la pantalla como una **gota** negra que sigue al puntero (o como un **notch** fijo arriba en el centro) y se abre en un panel cuando algo te necesita o cuando tú lo pides: la música que suena, lo que hacen y preguntan tus agentes de código, tus servicios, un chat con la IA que prefieras, una paleta de comandos, la carga del sistema. Cuando no pasa nada, no estorba y deja pasar los clics.

Hecho por **JoseGR**. Funciona en **Windows 10 y 11** (versión **0.5.1**) y, en **beta, en Linux**. Está hecho con [Tauri 2](https://tauri.app), Rust y SolidJS. Sin cuenta, sin nube, sin telemetría. Descarga: [github.com/jgr-ry/ASTRA-UPDATES](https://github.com/jgr-ry/ASTRA-UPDATES).

> Estado: **M2**. Qué se midió y cómo: [`docs/dev/M2.md`](docs/dev/M2.md). Última revisión completa y pruebas: [`docs/dev/QA.md`](docs/dev/QA.md). Arquitectura: [`ASTRA_ARCHITECTURE.md`](ASTRA_ARCHITECTURE.md). Decisiones: [`docs/adr/`](docs/adr/).

### Funcionalidades

| Área | Qué hace |
|---|---|
| **Gota y notch** | Una gota en el borde superior de cualquier monitor que sigue al puntero, cae hacia él al acercarse y se recoge en una gotita en el borde, se balancea y se estira con muelles, y se abre donde haces clic. Cerrada, solo toma el clic cerca del borde (6, 14 o 22 px, 14 por defecto, en *Ajustes › Arriba*), así que las pestañas y barras de título de debajo siguen respondiendo, y nunca tapa los botones minimizar/maximizar/cerrar de una ventana maximizada. O un **notch**: una pestaña negra fija arriba en el centro que muestra en pequeño lo que está pasando. Cuando una app se pone a pantalla completa **se desvanece** (y vuelve igual al quitarla); el aviso de volumen sigue saliendo encima. **Cada aviso de la isla tiene su interruptor** (*Ajustes › Arriba*: los rápidos y los del iPhone, los AirPods, «Hola de nuevo», «Te quedaste en…», Programación, modos y logros), con **▶** para verlo en la isla al momento. **Pulsa lo que está en marcha** (Steam descargando un juego, una descarga, un CI o un despliegue, un paquete, la grabación de pantalla, un dispositivo con poca batería) y la isla abre su tarjeta **En curso**: su portada o icono, una barra en vivo, lo descargado, la velocidad y lo que queda, y qué puedes hacer (*Ver en Steam*, *Abrir*, *Detener*…); las llamadas, los agentes, el temporizador, el tiempo y lo demás abren su propia página. |
| **Panel** | Vistas con puntos de página: los permisos y preguntas siempre primero, después las páginas que elijas, en tu orden (notificaciones, agentes de código, música, integraciones, hoy, temporizador, sonido, archivos, sistema, chat). El notch cerrado también enseña lo que elijas (avisos, agentes, el temporizador, el próximo evento, música, la hora). Un clic en la gota cerrada abre la música si suena (o la primera página, en *Ajustes › Panel*). La gota puede flotar unos píxeles por debajo del borde. En modo notch puede vivir en la pantalla principal, en la del ratón o en **las pantallas que elijas** (en las demás espera el notch en reposo). |
| **Hoy** | La hora y la fecha, **el tiempo de tu ciudad** (Open-Meteo; solo se envían las coordenadas de la ciudad) y **tus próximos eventos** de hasta 3 calendarios (su enlace iCal privado, guardado en el almacén de secretos del sistema), con un aviso unos minutos antes. Con el tiempo encendido, la página cabe entera: **Previsión** y **Agenda** comparten una tarjeta con pestañas (tus eventos primero si hay uno en menos de una hora). **Cuentas atrás** a las fechas que elijas. |
| **Temporizador** | 5/10/15/25 minutos o el tiempo que quieras, con la cuenta atrás en el notch; sigue con la gota cerrada y suena al acabar. **Recordatorios con palabras** («llamar a Ana a las 17:00», «en 20 min», en español, inglés o catalán) y una **nota rápida**, guardados en el PC. |
| **Unirse a reuniones** | Las videollamadas de Meet, Teams, Zoom y Webex de tu calendario tienen botón **Unirse** desde un cuarto de hora antes (Hoy, el aviso del evento, Buenos días). El enlace se queda en ASTRA: la gota solo pide unirse a un evento. |
| **Mientras no estabas** | De vuelta tras 10 minutos o más sin tocar el teclado ni el ratón, la gota te enseña lo que llegó mientras tanto (notificaciones, agentes, descargas, recordatorios…), solo si llegó algo. **Buenos días**: la primera vuelta de cada día desde las 5:00, el tiempo, los eventos y recordatorios de hoy y lo de la noche. Solo se lee el tiempo sin actividad, nunca qué teclas. |
| **Sonido** | El volumen general, el micrófono (silenciar) y **el volumen de cada app** con su silencio. **Salida de sonido**: altavoces, cascos o AirPods en un toque, desde la página Sonido o la paleta («Sonido por…»). |
| **Cámara y micro** | Un **punto verde** en el notch y la isla mientras una app usa la cámara y uno **amarillo** si solo usa el micrófono, como en el móvil; al pulsarlo, qué apps (lo que Windows apunta para su propio indicador; PulseAudio y `/proc` en Linux). En una llamada esa vista es una página más: puedes seguir pasando a todas las demás. |
| **Dictado** | Un micro en el chat y la paleta: hablas y aparece el texto, para revisarlo antes de enviar. **Whisper funciona en tu PC** (Rust, sin servicio); el modelo (151 o 290 MB) se descarga una vez, al elegirlo, y se comprueba. Tu voz nunca se guarda ni se envía. |
| **Archivos** | Tus **capturas** y **descargas terminadas** más recientes: copia el texto de una captura (se lee en el PC, *Windows*), pregúntale a la IA por ella, ábrela o **arrástrala a cualquier app**. Los programas solo se muestran en su carpeta. |
| **Móvil** | **Móvil ↔ PC con [LocalSend](https://localsend.org)** (gratis, iPhone y Android), por tu wifi: recibe fotos, archivos y mensajes (aceptas o rechazas cada envío; PIN opcional) y envía archivos desde la página Archivos. Apagado de serie. |
| **Música** | Lo que suena (sesiones multimedia de Windows / MPRIS en Linux): título, artista, carátula, progreso que puedes arrastrar a otro punto de la canción (si el reproductor lo permite), reproducir/pausa/siguiente/anterior, color tomado de la carátula. Al cambiar de canción la carátula se funde; al pausar, el ecualizador se recoge suave. **Letras sincronizadas** (LRCLIB, apagadas hasta que las enciendes con el botón de Música; las encuentra aunque el título diga «Remastered», «feat.» o venga de YouTube, vuelve a probar cuando vuelve la conexión y, si una canción no tiene letra, lo dice): karaoke en Música (clic en una línea para ir a ella) y la línea de ahora en el notch o la isla cerrados; una línea que no cabe se desliza una vez para leerse entera. **Desliza** en la isla para cambiar de canción. **Te quedaste en…** (apagado hasta que lo enciendes, necesita Música): dónde dejaste cada serie y película, de lo que Windows dice que suena (Netflix, Prime Video, Disney+, Max, Apple TV, Crunchyroll, Movistar+, Filmin, SkyShowtime, VLC y otros reproductores; los vídeos de YouTube con su propio interruptor): temporada, episodio y minuto. Sin nada sonando, Música pasa a **Seguir viendo** («T2 · E5 · quedan 18 min», el siguiente episodio cuando acabas uno) y **Seguir** abre la búsqueda del servicio o el archivo otra vez en VLC en ese minuto; si vuelves a poner la misma serie desde antes, la isla dice «Te quedaste en T2E5 · 31:20». Límites, tal cual: los servicios solo dicen lo que ponen en el título de la ventana o del reproductor (Netflix en el navegador no siempre dice la serie y entonces no se apunta), las ventanas privadas de Chrome y Firefox no se ven, y un servicio se abre en su búsqueda, nunca en el segundo exacto. |
| **Agentes de código** | **Claude Code**, **Codex** y **Cursor** a través de un único relé pequeño (`astra-hook`): sesiones y pasos, diffs en vivo por archivo (`+N −M`), permisos que respondes desde la gota (Permitir / **Siempre** para ese comando exacto / Denegar), preguntas de opción múltiple de Claude respondidas desde la gota, y un botón para traer la terminal de la sesión o abrir el proyecto en VS Code. Si ASTRA está cerrado o no responde, el agente pregunta en la terminal igual que sin ASTRA. Los hooks nunca se escriben sin vista previa, comprobación de huella y copia de seguridad. **Programación** (Ajustes › Agentes de código, cada parte apagada hasta que la enciendes): **Tus servidores** — «Tu web está en localhost:5173» al arrancar un servidor de desarrollo (vite, next, astro, uvicorn, flask, rails, un programa de cargo…), una lista en la isla con Abrir, Copiar y Parar (pregunta antes y solo cierra ese proceso) y un aviso en rojo si uno se para solo con un error; **Compilaciones y tests** — cualquier cargo, npm/pnpm/yarn/bun, tsc, vitest, jest, pytest, dotnet, go, gradle, maven o make sale como «cargo (astra) · 0:42» y luego «✓ Listo» o «✗ Falló» con el código de salida real del proceso (Windows; en Linux solo que terminó), y con **`astra run <comando>`** delante ASTRA también lee su salida: el progreso de cargo y cada error con su archivo y línea; al tocarlo se abre VS Code justo ahí (*Añadir a la terminal* pone `astra` en tu PATH de usuario). |
| **Chat con IA** | Pregunta desde la gota. Las respuestas llegan con formato ligero (negritas, listas, código con botón de copiar, enlaces); puedes copiar una respuesta, pedirla otra vez (o a otra IA) y editar tu última pregunta. Adjunta archivos (con el clip o soltándolos en ella —ves qué son, con miniaturas, antes de soltarlos—, hasta 5 por pregunta, en cualquier turno) o **una captura de la pantalla de la gota** (sin ASTRA, la ves antes de enviarla). **Claude**, **OpenAI**, **Google Gemini**, **OpenRouter**, **Ollama** y **LM Studio** (locales, sin clave). Eliges la IA en Ajustes o en el propio chat; si no puede responder (sin saldo, límite, red, sin clave…), responde la siguiente de tu orden, y si ninguna puede, el chat dice por qué en cada una y cómo arreglarlo. Un modelo que falta o está retirado se cambia por otro de la lista del propio proveedor. Las IAs en la nube se usan por su API, que se paga aparte de los planes de ChatGPT o Claude Pro/Max; Gemini y los modelos `:free` de OpenRouter tienen plan gratis. La conversación se guarda, también al cerrar ASTRA, hasta que la terminas o pasa el tiempo que elijas sin usarla (30 min por defecto). |
| **Acciones en tu PC** | Pídele al chat *ábreme Spotify*, *abre los ajustes de Bluetooth*, *búscame la factura de octubre*, *ábrela*, *pausa la música*, *baja el volumen*… Cada acción es una tarjeta en el chat: **Permitir**, **Siempre** (para ese tipo de acción) o **No**; *Ajustes › Inteligencia artificial* enseña cada tipo como Preguntar / Siempre / Nunca. Apps del menú Inicio (o del menú de aplicaciones), páginas de Configuración de Windows, webs y enlaces de apps (Spotify, Steam, Discord, WhatsApp, Teams…), tus carpetas buscadas por nombre; solo se abren o leen archivos que encontró una búsqueda (o que adjuntaste), y nunca programas. Sin comandos. |
| **Integraciones** | Stripe, Vercel, GitHub (tus PRs abiertas con su CI y su revisión, las que te piden revisar, la CI de la rama principal de tus repos y tu calendario de contribuciones, en una página propia; avisos cuando una CI termina o se rompe), Cal.com, n8n, Resend y Notion: pequeñas fichas en la gota y un aviso cuando pasa algo. **En vivo en la isla**: la CI de GitHub Actions, los despliegues de Vercel, los pagos de Stripe y las reservas de Cal.com. Conectar es **Conectar**: se abre la página donde se crea la clave (la de GitHub ya rellenada), la pegas y ASTRA la comprueba con el servicio antes de guardarla («Conectado como …», o qué falla exactamente). Apagadas o sin clave, no se hace ninguna petición. |
| **Paleta de comandos** | Un atajo global (por defecto **Ctrl+Alt+Espacio**; si otra app lo tiene, **Alt+Mayús+Espacio**, y Ajustes lo dice) abre la gota con un buscador: acciones, apps, archivos, páginas de Configuración de Windows y de ASTRA, una **calculadora y conversor**, historial del portapapeles (solo en memoria y solo al buscar), «Mandar al móvil» o una pregunta a la IA. Con **texto seleccionado en cualquier app**, ofrece resumirlo, traducirlo, corregirlo y mejorarlo, explicarlo o preguntar sobre él (nada se envía hasta que eliges); la respuesta puede **reemplazar la selección** (Windows) o copiarse. En Linux, pon `astra --palette` en una tecla de tu escritorio. |
| **Notificaciones de Windows** | Opcionales, con el permiso de Windows: la gota se abre en la que acaba de llegar (o en la lista, o no se abre), la lista va agrupada por app, al pulsar una se abre su app y desde su tarjeta puedes silenciar una app; cada app sale con su propio logo (de su paquete, del menú Inicio o de su programa). ASTRA puede ocultar los banners de Windows de esas apps y los devuelve al apagarlo o al salir. *(Windows)* |
| **Sistema y modo juego** | CPU, memoria, disco y batería (solo se leen con la vista abierta). Con una app a pantalla completa, las peticiones de los agentes vuelven a la terminal, los avisos esperan y los sonidos callan; el aviso de volumen sigue saliendo encima (notch e isla), y mientras presentas sale el de Windows. |
| **Automatizaciones** | Reglas CUANDO / SI / ENTONCES: hora y días, música, agentes de código, pantalla completa, batería, integraciones → No molestar, música, abrir la gota en una vista, una nota, abrir un enlace https. Plantillas y "Probar ahora". |
| **Copias de seguridad** | Archivos `.astra-backup` (JSON legible) con todos los ajustes y **sin secretos**; restaurar con vista previa; antes se guarda una copia de lo actual. |
| **Actualizaciones** | *Ajustes › Actualizaciones*: buscar, descargar con progreso, verificar la firma e instalar (instalador de Windows, AppImage en Linux); aviso en la gota si hay versión nueva y **qué hay de nuevo** una vez tras actualizar. Busca sola al arrancar y cada 6 horas (se apaga). Cada paquete va firmado por JoseGR y nada sin firma se instala. Las versiones se publican en [`jgr-ry/ASTRA-UPDATES`](https://github.com/jgr-ry/ASTRA-UPDATES) ([`tools/release/README.md`](tools/release/README.md)). |
| **Llamadas** | WhatsApp, Teams, Discord… sonando en el PC: una tarjeta grande con **Abrir**, una pastilla verde que vibra y una roja si es perdida. Nunca con No molestar ni sobre una app a pantalla completa. **Durante la llamada**, estilo iPhone: la app, el tiempo, **Silenciar** (el micro de esa app), **Abrir** y **Colgar** (Teams y Zoom, que tienen atajo para ello; las demás no dejan colgar desde fuera), todo animado. Interruptor en *Ajustes › Arriba*. *(Windows)* |
| **Avisos, más listos** | **Códigos de verificación** con Copiar privado (sin historial del portapapeles, se borra a los 2 minutos), **paquetes** en camino, cambios de **internet y VPN**, **Bloq Mayús/Num** y, con una IA, **resumir** un montón de avisos (solo al pulsarlo, nunca de apps silenciadas). Cuentas atrás a las fechas que elijas. |
| **Juegos y tu PC** | **Steam**: descargas con carátula y velocidad, «Listo» con **Jugar**, cuánto has jugado y el tiempo de juego de la semana (archivos de Steam en tu PC, sin cuenta). Cola de la **impresora**, **tiempo de pantalla** por app (solo en Ajustes), **capturas** con acciones y **grabar pantalla** (MP4 con el sonido del PC y tu micrófono, que puedes apagar). **Modo presentación**: al presentar o compartir pantalla (PowerPoint, Teams, Zoom, Meet), ASTRA se esconde y pone No molestar. *(Windows)* |
| **«Oye ASTRA»** | Apagado de serie: dices la frase y das una orden, estilo Siri y sin IA (al momento, aunque el chat esté apagado): «Ábreme Spotify» (si hay varias, las ves para tocar), «Búscame el archivo presupuesto» (la paleta), «Abre los ajustes de Bluetooth», «Abre la música», «Sube el volumen», «Bloquea el PC», «Haz una captura», «Graba la pantalla», «¿Qué hora es?», temporizadores, recordatorios, modos y tu casa. Lo demás va a la IA (se puede apagar), que también te abre apps y páginas sin preguntar; archivos, enlaces y la pantalla siguen pidiendo permiso en la isla. «¿Qué hay en pantalla?» solo cuando lo pides. La frase se escucha en tu PC y no se guarda nada. |
| **Casa** | Tu **Home Assistant** (dirección y token que pongas): fichas en la paleta y por voz. Apagado de serie. |
| **Apple** | **AirPods** como en el iPhone (batería del estuche y de cada auricular, de sus anuncios Bluetooth, la última conocida con su antigüedad), **«AirPods conectados»** (una píldora en la isla con la batería de cada auricular y del estuche), **detección automática de oído** (quitarte uno pausa y al ponértelo sigue lo que ASTRA pausó), **control de ruido** (Cancelación, Transparencia, Adaptativo; experimental, solo Linux: en Windows haría falta un driver), **cambiar solos al PC** (al ponerte los AirPods conectados a este PC el sonido pasa a ellos, con «Sonido en tus AirPods» y un toque para deshacer; nunca pisa una salida que elegiste en los últimos 3 minutos y puede volver a la de antes al quitártelos unos minutos), **aviso de volumen alto** como el del iPhone (una *estimación* de la exposición de la semana por los AirPods con el volumen y el medidor de pico de Windows frente a los 80 dB / 40 h de la OMS, y si quieres baja el volumen; solo Windows, sin el calibrado de Apple), **«Olvidaste los AirPods»** (el PC se bloquea y tus AirPods se siguen oyendo junto a él por Bluetooth: te lo dice al volver y en «Mientras no estabas»; solo Windows), archivos al iPhone, **Atajos del iPhone** a la isla (un servidor en tu red de casa con clave secreta) y, con la misma clave: **la concentración del iPhone** pone No molestar o un modo de ASTRA (y al acabar solo deshace lo que hizo), **Abrir en el PC** desde Compartir en el iPhone (un enlace espera a que lo pulses; el texto, a que lo copies), **Mandar al PC** desde Compartir en el iPhone (fotos, vídeos y archivos por la Wi-Fi de casa a Descargas\ASTRA del iPhone o la carpeta que elijas, los HEIC tal cual, una tarjeta en la isla con Abrir, Mostrar en la carpeta y arrastrar, y en Archivos con «Del iPhone»; los programas se guardan pero nunca se abren) y **la batería del iPhone** junto a la del PC con aviso de batería baja, **«Oye Siri» y el Apple Watch controlan el PC** (un atajo por frase, de una lista cerrada que eliges: bloquear, apagar la pantalla, música, volumen, No molestar, modos, captura, paleta, grabar; nunca órdenes sueltas), **el portapapeles en los dos sentidos** («Copiar al PC» desde Compartir, texto o un PNG; «Pegar del PC», nunca con el PC bloqueado ni una copia privada), **tus Recordatorios del iPhone** en Hoy y en la paleta (los manda una automatización del iPhone: Apple no tiene API pública para ellos) y **notas para las Notas del iPhone** en cola desde la paleta, **bloquear el PC al alejarte** con tu iPhone emparejado (ASTRA comprueba cada 15 s si está al alcance, sin intercambiar datos), **encender la pantalla al volver** con él (dos respuestas seguidas, así que pasar por delante de la puerta no cuenta; Windows te sigue pidiendo el PIN o la contraseña: ninguna app puede desbloquearlo) y **«Hola de nuevo»** en la isla justo al desbloquear (cuánto tiempo estuviste fuera y lo que llegó: notificaciones, llamadas perdidas, agentes que te esperan o que terminaron, descargas terminadas; «todo tranquilo» si no llegó nada). Cada uno apagado hasta que lo enciendas. |
| **Avisos del iPhone con su app** | Lo que **Enlace Móvil** de Windows trae de tu iPhone se ve como de su app — WhatsApp, Mensajes, Teléfono, Mail, Calendario… con su logo y la marca **iPhone**, agrupado por app; las llamadas al iPhone salen en la tarjeta grande de llamada (**Abrir** abre Enlace Móvil; se contesta en el aviso de Windows), las perdidas en la pastilla roja y los códigos por SMS en grande con **Copiar**. Se lee en el PC del texto del aviso, nada sale de él. Apagado de serie (*Ajustes › iPhone y AirPods*). *(Windows)* |
| **iCloud** | **El calendario de iCloud en Hoy** (CalDAV): *Conectar* abre account.apple.com, creas una contraseña de app, la pegas con tu Apple ID y marcas qué calendarios ver; eventos que se repiten, avisos y botón de videollamada como en los demás calendarios. **Fotos del iPhone en Archivos**: con iCloud para Windows (Fotos activado), las fotos y capturas nuevas del iPhone aparecen junto a las del PC («Del iPhone»), para arrastrarlas, también HEIC (miniatura genérica sin la extensión HEIF de Microsoft); aviso opcional «Nueva foto del iPhone». **Fotos de los contactos**: con iCloud conectado, tus contactos de iCloud (CardDAV) se guardan en el PC como nombres, teléfonos y fotos de 96 px, para que la tarjeta grande de las llamadas (Enlace Móvil, WhatsApp, Teams…) y los mensajes del iPhone muestren la foto y el nombre de esa persona, encontrada por su número (E.164 con tu región, p. ej. +34) o su nombre; se actualizan cada día o cuando quieras. **Favorito en Apple Music**: un ♥ en Música mientras suena Apple Music para Windows, que pulsa el botón Favorito de la propia app con la Automatización de la interfaz (los controles multimedia de Windows no tienen «me gusta»); no aparece si no se encuentra ese botón. Todo apagado de serie, en *Ajustes › iPhone y AirPods*. |
| **La isla en el móvil** | Una página en tu red de casa (QR en *Ajustes › iPhone y AirPods*, guardada en la pantalla de inicio): música y volumen, agentes de código con **Permitir / Denegar**, los últimos avisos del PC (los códigos nunca) y el **portapapeles** en los dos sentidos, solo cuando lo pides («Mandar al móvil» en la paleta). Enlace secreto propio; **HTTPS** opcional con una autoridad de ASTRA en la que el iPhone confía una vez. Apagada de serie. |
| **Avisos del PC en el iPhone** | Con la isla en el móvil por HTTPS y en la pantalla de inicio (iOS 16.4+): los avisos que marques — un agente de código que espera permiso, un temporizador o recordatorio que termina, una descarga que acaba, una llamada perdida en el PC, la batería del PC baja — llegan como avisos de verdad del iPhone por **Web Push**, aunque la página esté cerrada. **Buscar mi iPhone** en la paleta manda uno con sonido («Tu PC te está buscando»); solo suena si el iPhone no está en silencio, así que al lado tienes **Abrir Buscar** (icloud.com/find). **Actividad en directo**: con la página abierta, arriba, el temporizador, la descarga, el agente trabajando o la grabación de pantalla del PC (una Actividad en directo de verdad necesita una app nativa). Cada uno apagado de serie. |
| **Personalidad** | **El orbe**: una esfera de luz a la izquierda del todo del notch y la isla en reposo (se quita en *Ajustes › Arriba*, Inicio o Personalidad), tipo Siri, que duerme, escucha, habla, celebra y avisa. **Modos** Trabajo, Juego y Noche en un toque, y pequeños **logros**. Todo se puede apagar. |
| **Ajustes** | Al estilo de macOS: una página de **Inicio** con vista previa en vivo y accesos rápidos, un buscador que te lleva a la fila exacta y **‹ Atrás** para volver a donde estabas (también Alt+← y el botón atrás del ratón). Funciones en cinco grupos (música y pantalla, IA y voz, avisos, conexiones, escritorio), todo se maneja con el teclado. General y Funciones (cada parte se enciende o apaga en un solo sitio); *La gota*: Arriba, Panel, Hoy, Apariencia, Personalidad; *Avisos*: Avisos y silencio, Sonidos (qué suena, cada sonido para escucharlo y apagarlo); *IA y agentes*: Inteligencia artificial, Agentes de código, Dictado y voz, Automatizaciones; *Conexiones*: Integraciones, Móvil, **iPhone y AirPods** (en cuatro pestañas: AirPods, iPhone, iCloud, Atajos; el buscador abre la pestaña donde está cada ajuste), Casa; *Teclado y accesibilidad*: Teclado y portapapeles, Accesibilidad (tamaño del texto, contraste, transparencia, movimiento); *Tu PC*: Uso y batería, Privacidad y seguridad, Copias de seguridad, Actualizaciones, Desarrollador; Acerca de. En español, inglés y catalán, con cambio en vivo. |
| **Apariencia** | Tema claro u oscuro, gota negra o blanca y el color de acento: **el de Windows**, **el azul de ASTRA** o **el de tu fondo de pantalla** (su color principal, suavizado para que el texto se lea, y que lo sigue cuando cambias el fondo, también con presentaciones). **Liquid Glass** (apagado de serie): la isla, la gota, el panel y Ajustes como cristal tintado con el borde iluminado; Ajustes difumina de verdad lo que hay detrás (Acrílico de Windows 11 22H2+), el cristal de la isla es un tinte que se oscurece sobre un fondo claro para que el texto se lea siempre, y el notch cerrado sigue negro. Vuelve a ser sólido con *Reducir la transparencia*; bordes más marcados con *Aumentar el contraste*; los cambios se funden, al momento con movimiento reducido. |
| **Portátiles** | Ahorro de batería (menos fotogramas de animación) solo en equipos portátiles, siguiendo el ahorro de energía de Windows o la batería baja. |
| **Fluida y ligera** | Nada aparece ni desaparece de golpe: lo que había en la isla se encoge al cerrarse, lo que quitas se desliza y se pliega, las opciones se despliegan al encenderlas — y nada se mueve con *Reducir movimiento* (el de ASTRA o el de Windows). En reposo WebView2 guarda menos en memoria, dictado y «Oye ASTRA» comparten un solo Whisper y el sonido se suspende entre avisos (`tools\dev\perf.cmd` enseña la memoria por proceso). |

#### Linux (beta)

| | X11 | Wayland (KDE, wlroots, COSMIC) | Wayland en GNOME |
|---|---|---|---|
| Gota que sigue al puntero | sí | no (solo notch) | no (solo notch) |
| Notch | sí | layer-shell, anclado arriba | por XWayland |
| Clic a través fuera de la forma | sí | sí | sí |
| Detección de pantalla completa | sí | no | no |

Música por MPRIS, claves en el Secret Service (GNOME Keyring, KWallet), batería desde `/sys`, inicio con la sesión en `~/.config/autostart`. Aún no hay en Linux: notificaciones, atajos globales (la paleta se abre con `astra --palette`), historial del portapapeles, traer al frente la terminal de una sesión, pegar una respuesta sobre la selección. Detalles: [`docs/adr/0009-linux-beta.md`](docs/adr/0009-linux-beta.md).

### Privacidad y seguridad

- **Sin servidor, sin cuentas, sin telemetría ni anuncios.** No se envía nada a JoseGR. Antes de que arranque nada, ASTRA enseña qué hace con tus datos y espera a que lo aceptes (*Ajustes › Privacidad y seguridad* lo tiene todo al detalle: qué sale del PC, a dónde, qué y cuándo).
- Lo que sale de tu PC, solo cuando usas la función: el chat a la IA que elijas (y a la siguiente que tengas activada si falla), las integraciones a sus servicios, el tiempo a Open-Meteo, los calendarios a sus enlaces, el título, el artista, el álbum y la duración de la canción que suena a LRCLIB para su letra (apagada hasta que la enciendes), la descarga única del modelo del dictado desde huggingface.co (nunca tu voz), tu propio Home Assistant en la dirección que pongas, y buscar actualizaciones en github.com/jgr-ry/ASTRA-UPDATES al arrancar y cada 6 horas (se apaga en *Ajustes › Actualizaciones*).
- Todo se queda en tu equipo: los ajustes en `%LOCALAPPDATA%\ASTRA\` (Windows) o `~/.local/share/astra/` (Linux, carpeta `0700`).
- Las claves de API y los tokens van al almacén de secretos del sistema (Administrador de credenciales de Windows, Secret Service en Linux), nunca a un archivo, y se ocultan en los registros.
- Nada se envía a una IA sin que lo pidas: solo lo que escribes, los archivos que adjuntas, la captura que haces con su botón (la ves antes de que vaya) y lo que comparte una acción cuando la permites (los nombres que encuentra una búsqueda, un archivo que lee), que su tarjeta dice antes. La conversación se guarda en este equipo (`state/chat.json`, fuera de las copias de seguridad) hasta que la terminas o pasa el tiempo elegido; las capturas se borran al enviarse.
- La tubería (Windows) o el socket (Linux) de los agentes es por usuario; el relé comprueba que al otro lado estás tú y nunca le deja actuar en tu nombre.
- Cada ventana tiene solo los comandos que necesita; de los ajustes, la gota solo puede cambiar el No molestar y la IA del chat (el "Siempre" de una tarjeta de acción lo guarda ASTRA al contestar esa tarjeta).
- El tiempo se pide solo con las coordenadas de la ciudad que eliges, nunca con tu ubicación; los enlaces de calendario son secretos (almacén del sistema) y solo https.
- El calendario de iCloud (apagado hasta que lo conectas): a Apple solo van las peticiones de tu calendario (caldav.icloud.com), con tu Apple ID y una contraseña de app guardada en el almacén del sistema (nunca en un archivo ni en una copia), por https y solo a servidores de icloud.com. Las fotos del iPhone (apagado de serie) se leen de la carpeta de iCloud para Windows en el PC; no se envía nada.
- Fotos de los contactos (apagado de serie): tus contactos solo se leen de Apple (contacts.icloud.com) con las mismas credenciales, una vez al día; se guardan solo en este PC (`state\contacts.json`, nunca en las copias) y se borran al apagarlo o desconectar iCloud. La foto que está en un enlace solo se descarga de icloud.com. Nunca se sube nada. Favorito en Apple Music (apagado de serie) solo lee los botones de la barra de reproducción de Apple Music, en el PC. «Te quedaste en…» (apagado de serie) guarda lo que ves solo en este PC (`state\watching.json`, 50 títulos como mucho, nunca en las copias) y no envía nada a ningún sitio. Programación (apagado de serie) solo lee la lista de procesos y puertos abiertos de tu PC y la línea de comandos de las herramientas de programación, pide una vez a `127.0.0.1` el título de la página de un servidor nuevo (nunca a la red), no guarda nada, y `astra run` habla con ASTRA por un canal que solo tu usuario puede abrir.
- El móvil (LocalSend) está apagado hasta que lo enciendes; encendido, ASTRA escucha en el puerto 53317 de tu red de casa, no acepta nada sin tu "Aceptar" (y el PIN, si pones uno), guarda en *Descargas › ASTRA* y nunca abre lo que llega (en Windows se marca como descargado de internet). Antes de enviar, comprueba que el certificado del móvil es el que anunció.
- Los Atajos del iPhone, la isla en el móvil y cada función del iPhone (concentración, Abrir en el PC, batería, Mandar al PC, «Oye Siri», portapapeles, Recordatorios, notas) están apagados hasta que los enciendes; encendidos, ASTRA solo atiende a direcciones de tu red de casa, cada uno con su propio secreto (almacén del sistema). Desde el móvil solo se pueden pulsar botones de música, permitir o denegar el permiso que esté en pantalla (nunca «Siempre») y pasar texto entre portapapeles cuando lo pides; un aviso con código de verificación no enseña nada de su texto. «Pegar del PC» solo da a un atajo el texto que copiaste, nunca con el PC bloqueado ni una copia privada (gestores de contraseñas, los códigos de ASTRA); Siri solo puede pedir las acciones que dejes encendidas; los recordatorios del iPhone (el último envío), las notas en cola, su último nivel de batería y la concentración que se sigue se guardan en la carpeta de estado de ASTRA hasta que los apagas. Con HTTPS, por HTTP solo se sirve la página que lo explica y el certificado de la autoridad. Mandar al PC solo escribe en la carpeta que elegiste, nunca encima de otro archivo y como mucho del tamaño que pongas; Windows marca cada archivo como descargado de internet y ASTRA nunca abre un programa que llegue así.
- Los avisos del PC en el iPhone y Buscar mi iPhone (apagados de serie) son lo único que la isla en el móvil manda fuera de tu casa: cada aviso va al servicio de avisos de Apple (web.push.apple.com, solo ese, sin redirecciones), cifrado para tu iPhone (RFC 8291), así que Apple lo entrega sin poder leerlo; ve cuándo y cuánto ocupa. La clave con la que firma ASTRA (VAPID) y las suscripciones de los iPhone quedan en el almacén del sistema. Nunca se envían códigos de verificación ni claves; como mucho unos pocos avisos por minuto; un iPhone que Apple da por perdido se olvida. Un enlace nuevo para el móvil olvida todos los iPhone.
- «Oye ASTRA», el modo presentación, el tiempo de pantalla y la batería de los AirPods se leen en el PC: no se guarda audio (una grabación de pantalla guarda el micrófono solo en su vídeo, solo mientras graba y con su interruptor encendido; Windows enseña el micrófono en uso mientras tanto), de las ventanas solo su clase y título (nunca su contenido, y los títulos nunca van al registro), y el Bluetooth solo se escucha, nunca se conecta (salvo el control de ruido en Linux, que abre un enlace con tus propios AirPods; con «Bloquear al alejarte» encendido, ASTRA también pregunta cada 15 s si tu iPhone emparejado está al alcance, y cada 5 s mientras el PC está bloqueado por él con «Encender la pantalla al volver», sin intercambiar datos). «Hola de nuevo» lee en el PC el nombre de tu cuenta de Windows (si no escribes otro) y cuenta lo que la gota ya tiene; nada sale del PC. Con el aviso de volumen alto encendido solo se leen el volumen y el medidor de pico de la salida (un número por segundo mientras suenan los AirPods, nunca el sonido) y solo se guarda la exposición estimada de cada día, siete días, en `state/hearing.json`.

### Instalar (Windows)

Descarga `ASTRA_<versión>_x64-setup.exe` de [github.com/jgr-ry/ASTRA-UPDATES](https://github.com/jgr-ry/ASTRA-UPDATES) y ábrelo. Te enseña la licencia de uso para aceptarla y se instala solo para tu usuario (sin administrador), en `%LOCALAPPDATA%\ASTRA`, en español o inglés:

- **Primero lo que necesita**: WebView2 (viene con Windows 11) se instala antes que ASTRA solo si falta, con el instalador de Microsoft que lleva dentro (entonces necesita internet). El runtime de C++ va dentro de los programas de ASTRA. No se instala nada más.
- El instalador aún no está firmado: descargado de internet, SmartScreen avisa la primera vez (*Más información* → *Ejecutar de todas formas*).
- **Primer arranque**: el idioma (se recomienda el de tu Windows), después el aviso de qué hace ASTRA con tus datos (no arranca nada hasta que lo aceptas; si cierras el aviso, ASTRA se cierra) y una configuración corta: gota o notch, qué funciones usar, iniciar con Windows y tema, y una IA que conectar (opcional). *Saltar la configuración* deja lo de serie; después todo está en Ajustes, y *Ajustes › General › Configuración inicial* la repite. Quien actualiza desde una versión anterior solo ve el aviso.
- **Desinstalar** desde *Configuración › Aplicaciones › Aplicaciones instaladas*. Tus ajustes y claves se quedan salvo que marques *Eliminar los datos de aplicación*: entonces se van también las claves de ASTRA (Administrador de credenciales), los ajustes, el estado, los registros y las copias. El relé de Claude Code / Codex / Cursor se queda mientras alguno lo use (quítalo antes en *Ajustes › Agentes de código*).

### Requisitos

**Windows 11**

1. [Rust](https://rustup.rs) 1.90 o posterior, toolchain MSVC (la de `rustup` por defecto en Windows).
2. [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) con **Desarrollo para el escritorio con C++**.
3. [Node.js](https://nodejs.org) 20 o posterior (la CI usa 22).
4. WebView2 (viene con Windows 11).
5. Git.

**Linux (beta)** — Ubuntu 22.04 o posterior, o los paquetes equivalentes:

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libssl-dev libdbus-1-dev libxdo-dev build-essential curl git
# opcional: el notch como capa superior real en Wayland (KDE, wlroots, COSMIC)
sudo apt-get install -y libgtk-layer-shell0
```

Además, Rust (`curl https://sh.rustup.rs -sSf | sh`) y Node.js 20 o posterior.

### Instalar y ejecutar en local

1. **Descarga el código**

   ```bash
   git clone https://github.com/jgr-ry/Astra.git
   cd Astra
   ```

2. **Instala las dependencias de la UI**

   ```bash
   npm ci
   ```

3. **Compila el relé de los agentes** (necesario para Claude Code, Codex y Cursor; ASTRA lo copia a su carpeta al arrancar)

   ```bash
   cargo build -p astra-hook
   ```

4. **Ejecuta ASTRA en desarrollo** (recarga en caliente de la UI; Rust se recompila al cambiar)

   ```bash
   npm run tauri dev
   ```

   La gota aparece en el borde superior de la pantalla y el icono de ASTRA en la bandeja (clic derecho para Ajustes y Salir). La primera compilación tarda unos minutos.

5. **O compila una versión de release y ejecútala**

   ```bash
   npx tauri build --no-bundle
   # Windows: target\release\astra.exe     Linux: target/release/astra
   ```

6. **Genera un instalador** (opcional)

   ```bash
   npm run tauri build -- --config crates/astra-app/bundle/windows.json   # Windows: instalador NSIS
   npm run tauri build -- --config crates/astra-app/bundle/linux.json     # Linux: AppImage, .deb y .rpm
   ```

   El resultado queda en `target/release/bundle/`. GitHub Actions genera los dos (flujo `Installers`, con una etiqueta `v*` o a mano).

En Windows, `tools\dev\` tiene atajos de doble clic: `check.cmd` (formato, lint, tests y build de release, informe en `.astra-dev\check.log`), `installer.cmd` (un instalador de prueba y su script NSIS generado en `.astra-dev\installer`), `run.cmd` (lanza el build de release), `settings.cmd` (abre Ajustes) y `sim-claude.cmd` (una sesión simulada de Claude Code por el relé real).

Para iterar solo el aspecto, `npm run dev` sirve la UI en el navegador sin Rust (`?agent`, `?approval`, `?question`, `?notifications` simulan algunos estados).

### Primeros pasos

1. **Ajustes**: el primer arranque te guía por lo básico (arriba); después, icono de la bandeja → *Ajustes*, o `astra --settings`. Gota o notch está en *Gota*, y en *Funciones* se apaga lo que no uses.
2. **Agentes de código**: *Ajustes › Agentes de código* → *Conectar Claude Code…* (o Codex, o Cursor). Ves el cambio exacto en `~/.claude/settings.json`, `~/.codex/hooks.json` o `~/.cursor/hooks.json` antes de que se escriba nada, y se guarda una copia. Codex pide confiar en los hooks nuevos con `/hooks`.
3. **Chat con IA**: *Ajustes › Inteligencia artificial* → conecta las IAs que uses y ordénalas. *Crear clave* abre la página adecuada y, en Windows, la clave que copies allí se reconoce al volver; *Iniciar sesión con OpenRouter* no necesita clave; las claves que ya tengas en variables de entorno (`OPENAI_API_KEY`…) y un Ollama / LM Studio abierto aparecen en *En este PC*.
4. **Integraciones**: *Ajustes › Integraciones* → activa una y conéctala igual (la página de GitHub ya pide solo lectura, y una GitHub CLI con sesión se puede usar directamente).
5. **Paleta**: pulsa **Ctrl+Alt+Espacio** desde cualquier app.

### Pruebas

```bash
cargo test --workspace     # Rust: núcleo, plataforma y el relé como proceso real
npm test                   # UI (vitest)
npx tsc --noEmit           # tipos de la UI
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

La CI (`.github/workflows/ci.yml`) las ejecuta todas en Windows y en Ubuntu 22.04 en cada push.

### Estructura del proyecto

```text
crates/astra-core       lógica pura: ajustes versionados, bus de eventos, agentes, streams de IA, diffs,
                        automatizaciones, copias, lectura de integraciones, i18n, física de la gota (sin Tauri ni SO)
crates/astra-platform   Windows (Win32/WinRT) y Linux (X11, D-Bus, /sys): monitores, cursor, ventanas,
                        multimedia, notificaciones, energía, secretos, inicio automático
crates/astra-hook       el relé de los agentes de código (stdin → tubería/socket → stdout)
crates/astra-app        el binario astra (Tauri 2): arranque, bandeja, ventanas, servicios, comandos
ui/src                  SolidJS: cuerpo de la gota/notch, vistas del panel, stores, Ajustes, i18n
locales/                textos compartidos por Rust y la UI (en-US, es-ES, ca-ES)
docs/                   decisiones (adr/) y estado, mediciones y QA (dev/)
tools/dev/              scripts de ayuda para Windows
tools/release/          clave que firma las actualizaciones (se crea en tu PC) y el manifiesto de versiones
```

### Solución de problemas

- **El atajo de la paleta no hace nada**: otra app lo tiene; *Ajustes › Atajos de teclado* muestra qué se registró y deja cambiarlo.
- **Los agentes de código no aparecen**: comprueba que *Ajustes › Agentes de código* dice *Conectado* y, si lo ejecutas desde el código, que compilaste `astra-hook` (paso 3).
- **Linux, Wayland**: la gota no puede seguir al puntero (Wayland no lo permite); se usa el notch. Sin `libgtk-layer-shell0` es una ventana normal siempre encima. `ASTRA_LAYER_SHELL=0` desactiva layer-shell.
- **Linux, claves**: un llavero bloqueado puede pedir desbloquearse la primera vez que ASTRA lee una clave.
- Registros: `%LOCALAPPDATA%\ASTRA\logs` o `~/.local/share/astra/logs` (*Ajustes › Desarrollador* para más detalle).

### Licencia

© 2026 JoseGR. Todos los derechos reservados. ASTRA se puede instalar y usar gratis para uso personal según [`LICENSE`](LICENSE); copiarla, modificarla, venderla o redistribuirla requiere el permiso de JoseGR. Los componentes de código abierto con los que está hecha mantienen sus licencias: *Ajustes › Acerca de › Componentes de código abierto*.
