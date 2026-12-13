# 开发

## 环境

- Rust 1.95（`rustc`、`cargo`）
- Node.js 22。根目录 `.nvmrc` 是 `22`。Vite 8 需要 `^20.19` 或 `>=22.12`。本机默认的 Node 20.18 跑不起来，先 `nvm use`
- npm 10

Tauri 2 第一次编译会拉取 Rust 依赖，并使用系统 WebView。macOS 用系统自带的 WebKit。

## 目录

```text
README.md                 English，仓库默认说明
README.zh-CN.md           简体中文说明
docs/                     产品、架构、安全、路线图
index.html                界面入口
src/                      React 界面
src-tauri/                Rust 与 Tauri 配置
  tauri.conf.json         产品名 TermHop，标识 app.termhop.desktop
  Cargo.toml              crate 名 termhop，库名 termhop_lib
  capabilities/           Tauri 2 权限
  src/lib.rs              命令注册和窗口位置
  src/db.rs               主机 SQLite
  src/term.rs             本地 PTY 和系统 ssh
  src/files.rs            本机目录
```

`node_modules/`、`dist/`、`src-tauri/target/`、`releases/` 不提交。安装包放在 GitHub Release 上。数据库在系统数据目录，不在仓库里。

## 常用命令

在仓库根目录。先切到 Node 22：

```bash
nvm use
npm install
npm run tauri dev      # Vite 在 1420，然后打开桌面窗口
npm run build          # 前端类型检查和打包
cd src-tauri && cargo check
```

`npm run tauri dev` 固定使用 Vite 端口 1420。这个端口被占用时，开发命令会失败，避免连到别的项目上。

## 本地打包

在仓库根目录执行，需要 Node 22 和 Rust。Mac 安装包只能在 Mac 上打，Windows 安装包只能在 Windows 上打。

Mac（Apple 芯片）：

```bash
npm run tauri build -- --bundles dmg
```

产物：`src-tauri/target/release/bundle/dmg/TermHop_0.1.0_aarch64.dmg`

Windows（64 位）。还需要 Visual Studio 的 C++ 构建工具，以及系统里的 WebView2：

```bash
npm run tauri build -- --bundles nsis
```

产物：`src-tauri/target/release/bundle/nsis/TermHop_0.1.0_x64-setup.exe`

推送到 `main` 时，GitHub Actions 会打 Mac（Apple Silicon）和 Windows 安装包，并替换 [v0.1.0 Release](https://github.com/calmw/termhop/releases/tag/v0.1.0) 上的 `TermHop_0.1.0_aarch64.dmg` 和 `TermHop_0.1.0_x64-setup.exe`。这个 tag 停在第一次发布时的提交，之后只换附件。本地仍可以用上面的命令自己打包。

第一次 Rust 编译会比较久。改界面时 Vite 热更新。改 `src-tauri` 时 Tauri 重新编译并刷新窗口。改 `tauri.conf.json` 或 `capabilities/` 也会触发重新编译。

## 改命令时

加一个后端能力时，两处一起改：

1. `src-tauri/src/` 里的 `#[tauri::command]`，并在 `src-tauri/src/lib.rs` 的 `generate_handler!` 里注册。
2. `src/api.ts` 里的类型包装。

当前 `build.rs` 只有 `tauri_build::build()`，没有生成应用级命令权限。本地和开发地址因此可以调用这些命令。如果以后在 `build.rs` 里声明命令清单，必须同时把对应的 `allow-*` 写进 `capabilities/default.json`，否则界面调用会被拒绝。

窗口拖动用的是 `core:window:allow-start-dragging` 和 `core:window:allow-internal-toggle-maximize`，已经写在 capability 里。

## 版本号

现在是 0.1.0。升版本时同时改这三处：

- `package.json` 的 `version`
- `src-tauri/tauri.conf.json` 的 `version`
- `src-tauri/Cargo.toml` 的 `version`
