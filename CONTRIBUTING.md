# Contributing to ASTRA

Thanks for wanting to help! ASTRA is a personal project by [JoseGR](https://github.com/jgr-ry), open source under the [MIT License](LICENSE). Bug reports, ideas, translations and pull requests are all welcome — in English, Spanish or Catalan.

*¿Prefieres español? Escribe los issues y los pull requests en español sin problema.*

## Reporting a bug or asking for a feature

- Search the [existing issues](https://github.com/jgr-ry/Astra/issues) first.
- Use the issue templates: they ask for your ASTRA version (*Settings › About*), Windows version and what you expected to happen.
- Logs help a lot: `%LOCALAPPDATA%\ASTRA\logs` (turn on *Settings › Developer › Verbose logging* and reproduce the problem). Logs never contain your keys, but read them before attaching and remove anything you'd rather not share.
- Security issues: please **don't** open a public issue — see [SECURITY.md](SECURITY.md).

## Setting up the project

Follow [Build from source](README.md#build) in the README: Rust 1.90+, Node.js 20+, and on Windows the Visual Studio C++ Build Tools. Then:

```bash
npm ci
cargo build -p astra-hook
npm run tauri dev
```

For UI work you can skip Rust entirely: `npm run dev` serves the island in a browser with sample data (`?island&media&open=media`, `?island&hud=volume`, `?island&steam&now=steam&open=now`, `settings.html?page=home`…).

## Before opening a pull request

Every change must pass the same checks as CI:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm test
npx tsc --noEmit
npm run build
```

On Windows, `tools\dev\check.cmd` runs all of them.

## House rules

These are what make ASTRA feel like ASTRA — please keep them in your change:

1. **Everything can be switched off.** A new feature or alert has its own switch in Settings, off by default if it reads something new about the user.
2. **Everything that appears or disappears animates** — with a short fade instead when *Reduce motion* is on.
3. **Three languages.** Every text goes in `locales/en-US.json`, `locales/es-ES.json` **and** `locales/ca-ES.json` (tests fail otherwise).
4. **Privacy is checked against the code.** If your change reads, keeps or sends something new, update *Settings › Privacy & security* and the first-run notice (`setup.consent.*`), and say exactly what goes where.
5. **Secrets never touch a file or the page.** Keys and tokens live in the system's secret store and are read by Rust only.
6. **A new Tauri command** goes in `generate_handler!` (`crates/astra-app/src/lib.rs`), in `crates/astra-app/build.rs` and in the capability of the window that uses it.
7. **Tests with the change.** Pure logic belongs in `astra-core` with unit tests; UI state in `ui/src/state` with vitest.

Architecture decisions are recorded in [`docs/adr/`](docs/adr/) — read the relevant one before changing how something fundamental works, and add a new ADR for a new big decision.

## Commit messages and pull requests

- Small, focused pull requests are easier to review. Describe *what* changes for the user and *why*.
- Screenshots or a short clip help a lot for anything visual.
- By contributing you agree that your contribution is licensed under the MIT License.
