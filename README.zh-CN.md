[English](README.md) | 简体中文

# TermHop

TermHop 是一个本机优先的 SSH 客户端。主机和终端会话都留在这台电脑上，不经过第三方云账号。

当前版本 **0.1.0**。桌面壳是 **Tauri 2**。界面默认英文，可在「外观」里改成简体中文。应用标识是 `app.termhop.desktop`。

## 下载

[TermHop 0.1.0 Mac 版（Apple Silicon）](https://github.com/calmw/termhop/releases/download/v0.1.0/TermHop_0.1.0_aarch64.dmg)

[TermHop 0.1.0 Windows 版（64 位）](https://github.com/calmw/termhop/releases/download/v0.1.0/TermHop_0.1.0_x64-setup.exe)

Mac 安装包没有做苹果公证。如果系统拦截第一次打开，在 TermHop 上右键，选**打开**，再点一次**打开**。Windows 安装包没有签名。如果 SmartScreen 拦截，选**更多信息**，再点**仍要运行**。

推送到 `main` 后，GitHub 会打好 Mac 和 Windows 安装包，并替换 [v0.1.0 Release](https://github.com/calmw/termhop/releases/tag/v0.1.0) 上的这两个文件。本地打包命令见 [开发文档](docs/development.md#本地打包)。

## 现在能做什么

- 打开软件就进入本地终端。
- 管理主机：登录方式是密码、私钥或 SSH agent，一次只用其中一种。搜索可以按名称，也可以写 `user@hostname`。
- 用系统自带的 `ssh` 打开远程终端。密码或一次性口令会在出现提示时填入；密钥口令仍在终端里输入。
- 标签可以左右或上下分屏，分屏可以继续嵌套。终端标签排在左边，**主机**和 **SFTP** 固定在这组标签的右边。
- 14 套终端配色。TermHop Dark 是默认主题。终端可以设置背景图和透明度。
- SFTP 页左边是本机目录，右边是远端目录。上传、下载和编辑远端文本使用单独的 `sftp` 连接。
- 主机页可以做端口转发、保存命令片段。设置主密码后秘密会加密，macOS 上可以用 Touch ID 解锁。
- 窗口最小 **1040×640**。按住顶栏空白处可以拖动窗口，双击空白处可以放大或还原。

快捷键：`Cmd+T` 再开一个本地终端，`Cmd+K` 打开新建页。

## 还没做

云同步。它需要一台服务器保管主机和凭据，这期不做。范围见 [路线图](docs/roadmap.md)。

## 技术栈

| 层 | 选择 |
| --- | --- |
| 桌面壳 | Tauri 2 |
| 界面 | React 19、TypeScript、Vite 8 |
| 后端 | Rust |
| 终端 | xterm.js，本地 PTY 用 portable-pty |
| SSH | 系统 `ssh`，跑在 PTY 里 |
| 数据 | SQLite，文件在系统数据目录的 `TermHop/termhop.db` |

主机密钥交给 OpenSSH 的 `~/.ssh/known_hosts`，策略是 `StrictHostKeyChecking=accept-new`。没设置主密码时密码仍是明文；设置之后用 Argon2id 和 AES-256-GCM 加密。说明见 [安全](docs/security.md)。

## 文档

| 文档 | 内容 |
| --- | --- |
| [docs/product.md](docs/product.md) | 界面结构和产品边界 |
| [docs/architecture.md](docs/architecture.md) | 模块、会话和终端约束 |
| [docs/security.md](docs/security.md) | 密码、密钥和主机密钥现在怎么放 |
| [docs/roadmap.md](docs/roadmap.md) | 已经做好的和后面三期 |
| [docs/development.md](docs/development.md) | 环境、目录、运行方式 |

详细文档是简体中文。

## 运行

需要 Rust 和 Node.js 22。仓库根目录有 `.nvmrc`。Vite 8 需要 Node `^20.19` 或 `>=22.12`，本机请用 22。

```bash
nvm use
npm install
npm run tauri dev
```

## 本地打包

在仓库根目录执行，需要 Node 22 和 Rust。Mac 安装包只能在 Mac 上打，Windows 安装包只能在 Windows 上打。Windows 上还需要 Visual Studio 的 C++ 构建工具，以及系统里的 WebView2。

Mac（Apple 芯片）：

```bash
npm run tauri build -- --bundles dmg
```

产物：`src-tauri/target/release/bundle/dmg/TermHop_0.1.0_aarch64.dmg`

Windows（64 位）：

```bash
npm run tauri build -- --bundles nsis
```

产物：`src-tauri/target/release/bundle/nsis/TermHop_0.1.0_x64-setup.exe`

## 参考边界

界面用法参考常见的 SSH 客户端：左侧是主机库，顶部标签放终端。Termius 的程序、图标和名称不进入这个仓库。
