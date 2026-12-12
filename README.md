English | [简体中文](README.zh-CN.md)

# TermHop

TermHop is a local-first SSH client. Hosts and terminal sessions stay on this computer. There is no cloud account.

Version **0.1.0**. The desktop shell is **Tauri 2**. The interface is English by default, and Simplified Chinese can be selected under Appearance. The application identifier is `app.termhop.desktop`.

The longer docs under `docs/` are written in Chinese. This page is enough to build and run the app.

## What works now

- Launch opens a local terminal.
- Hosts use one login method at a time: username + password, or username + key. Search matches the label and `user@hostname`.
- Remote terminals run the system `ssh` inside a PTY. A saved password is entered when the prompt appears. A key passphrase is still typed in the terminal.
- Several tabs stay connected. Terminal tabs sit on the left. **Hosts** and **SFTP** stay pinned at the right end of that group.
- 14 terminal themes. TermHop Dark is the default. A terminal can use a background image and an opacity slider.
- The SFTP page browses local directories and can open an SSH tab for a host.
- The window minimum is **1040×640**. Drag the empty part of the top bar to move the window. Double-click that empty area to zoom.

Shortcuts: `Cmd+T` opens another local terminal. `Cmd+K` opens the new-tab page.

## Not in this version

Nested splits, remote SFTP, an encrypted vault, port forwarding, snippets, serial ports, an SSH agent, two-factor prompts, biometric unlock, cloud sync, and a remote editor. See [the roadmap](docs/roadmap.md) (Chinese).

## Stack

| Layer | Choice |
| --- | --- |
| Shell | Tauri 2 |
| UI | React 19, TypeScript, Vite 8 |
| Backend | Rust |
| Terminal | xterm.js, local PTY via portable-pty |
| SSH | System `ssh` inside a PTY |
| Data | SQLite at `TermHop/termhop.db` under the OS data directory |

Host keys are delegated to OpenSSH `~/.ssh/known_hosts` with `StrictHostKeyChecking=accept-new`. Passwords are stored in that SQLite file in plaintext. Details are in [security](docs/security.md) (Chinese).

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

## Boundary

The layout follows a familiar SSH client: a host library, and terminals in top tabs. Termius binaries, icons, and the Termius name are not part of this repo.

The module split looks at [Termimus v0.10.0](https://github.com/termimus/termimus-ssh/releases/tag/v0.10.0) (MIT). TermHop implements that shape on its own terms: SSH goes through the system OpenSSH, not an embedded russh client. Any code copied from that project keeps the original license header.
