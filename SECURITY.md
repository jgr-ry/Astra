# Security policy

ASTRA runs on your desktop with access to your notifications, your media, your coding agents and the keys you give it, so security reports are taken seriously.

## Supported versions

Only the [latest release](https://github.com/jgr-ry/Astra/releases/latest) receives fixes. ASTRA updates itself, so please check you are on it before reporting.

## Reporting a vulnerability

Please **do not open a public issue**. Use GitHub's private reporting instead:

1. Go to the repository's **Security** tab → **Report a vulnerability** ([direct link](https://github.com/jgr-ry/Astra/security/advisories/new)).
2. Describe the issue, the version, and how to reproduce it (a proof of concept helps).

You'll get an answer as soon as possible. Once a fix is released, the advisory is published with credit to you if you wish.

## What is in scope

- Anything that lets another user, a website, a local network device or a malicious file make ASTRA act on your behalf, read your data or keys, or run code.
- The update channel: ASTRA only installs files attached to the latest release of `github.com/jgr-ry/Astra`, over HTTPS, whose size and SHA-256 match what GitHub reports. There is no separate signature: whoever can publish a release in this repository can update every copy.
- The local servers ASTRA can open when you turn them on (the phone link, iPhone Shortcuts, *astra run*'s pipe): they must only accept what they document.

## Design notes

- Keys and tokens are kept in the system's secret store (Windows Credential Manager, Linux Secret Service), never in files, backups or logs.
- Each window gets only the Tauri commands it needs (`crates/astra-app/capabilities/`).
- Text coming from outside (web pages, notifications, files) sent to an AI is fenced and treated as content, never as instructions; actions on your PC always ask first.
