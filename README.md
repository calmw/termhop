English | [简体中文](README.zh-CN.md)

# TermHop

TermHop is a local-first SSH client. Hosts and terminal sessions stay on this computer. There is no cloud account.

Version **0.1.0**. The desktop shell is **Tauri 2**. The interface is English by default, and Simplified Chinese can be selected under Appearance. The application identifier is `app.termhop.desktop`.

## Download

[TermHop 0.1.0 for Mac (Apple Silicon)](https://github.com/calmw/termhop/releases/download/v0.1.0/TermHop_0.1.0_aarch64.dmg)

[TermHop 0.1.0 for Windows (64-bit)](https://github.com/calmw/termhop/releases/download/v0.1.0/TermHop_0.1.0_x64-setup.exe)

The Mac build is not notarized. If macOS blocks the first launch, right-click TermHop, choose **Open**, then **Open** again. The Windows installer is not signed. If SmartScreen warns, choose **More info**, then **Run anyway**.

Pushing to `main` builds both installers and replaces the files on the [v0.1.0 release](https://github.com/calmw/termhop/releases/tag/v0.1.0). Local package commands are in the [development doc](docs/development.md#本地打包).

The longer docs under `docs/` are written in Chinese. This page is enough to build and run the app.

## What works now

- Launch opens a local terminal.
- Hosts use one login method at a time: password, private key, or the SSH agent. Search matches the label and `user@hostname`.
- Remote terminals run the system `ssh` inside a PTY. A saved password or one-time code is entered when the prompt appears. A key passphrase is still typed in the terminal.
- Tabs can split left/right or top/bottom, and splits can nest. Terminal tabs sit on the left. **Hosts** and **SFTP** stay pinned at the right.
- 14 terminal themes. TermHop Dark is the default. A terminal can use a background image and an opacity slider.
- SFTP shows a local directory beside a remote one. Uploads, downloads, and editing a remote text file use their own `sftp` connection.
- Port forwards and saved command snippets are on the Hosts page. A master password encrypts saved secrets, and Touch ID can unlock that vault on macOS.
- The window minimum is **1040×640**. Drag the empty part of the top bar to move the window. Double-click that empty area to zoom.

Shortcuts: `Cmd+T` opens another local terminal. `Cmd+K` opens the new-tab page.

## Not in this version

Cloud sync. It would need a server holding hosts and secrets, so it stays out of this version. See [the roadmap](docs/roadmap.md) (Chinese).

## Stack

| Layer | Choice |
| --- | --- |
| Shell | Tauri 2 |
| UI | React 19, TypeScript, Vite 8 |
| Backend | Rust |
| Terminal | xterm.js, local PTY via portable-pty |
| SSH | System `ssh` inside a PTY |
| Data | SQLite at `TermHop/termhop.db` under the OS data directory |

Host keys are delegated to OpenSSH `~/.ssh/known_hosts` with `StrictHostKeyChecking=accept-new`. Passwords stay plaintext until you set a master password; after that they are sealed with Argon2id and AES-256-GCM. Details are in [security](docs/security.md) (Chinese).

## Docs

| Doc | Contents |
| --- | --- |
| [docs/product.md](docs/product.md) | Layout and product boundary |
| [docs/architecture.md](docs/architecture.md) | Modules, sessions, terminal constraints |
| [docs/security.md](docs/security.md) | How passwords, keys, and host keys are stored today |
| [docs/roadmap.md](docs/roadmap.md) | What is done, and the later phases |
| [docs/development.md](docs/development.md) | Setup, layout, how to run |

## Run

Rust and Node.js 22. The repo has an `.nvmrc`. Vite 8 needs Node `^20.19` or `>=22.12`; use 22.

```bash
nvm use
npm install
npm run tauri dev
```

## Package

From the repo root, with Node 22 and Rust. A Mac package can only be built on a Mac. A Windows package can only be built on Windows, and that machine also needs the Visual Studio C++ build tools and WebView2.

Mac (Apple Silicon):

```bash
npm run tauri build -- --bundles dmg
```

Output: `src-tauri/target/release/bundle/dmg/TermHop_0.1.0_aarch64.dmg`

Windows (64-bit):

```bash
npm run tauri build -- --bundles nsis
```

Output: `src-tauri/target/release/bundle/nsis/TermHop_0.1.0_x64-setup.exe`

## Boundary

The layout follows a familiar SSH client: a host library, and terminals in top tabs. Termius binaries, icons, and the Termius name are not part of this repo.
