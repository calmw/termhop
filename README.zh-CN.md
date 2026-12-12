[English](README.md) | 简体中文

# TermHop

TermHop 是一个本机优先的 SSH 客户端。主机和终端会话都留在这台电脑上，不经过第三方云账号。

当前版本 **0.1.0**。桌面壳是 **Tauri 2**。界面默认英文，可在「外观」里改成简体中文。应用标识是 `app.termhop.desktop`。

## 下载

[TermHop 0.1.0 Mac 版（Apple Silicon）](https://github.com/calmw/termhop/raw/main/releases/TermHop_0.1.0_aarch64.dmg)

安装包没有做苹果公证。如果系统拦截第一次打开，在 TermHop 上右键，选**打开**，再点一次**打开**。

## 现在能做什么

- 打开软件就进入本地终端。
- 管理主机：登录方式是「用户名 + 密码」或「用户名 + 密钥」，一次只用其中一种。搜索可以按名称，也可以写 `user@hostname`。
- 用系统自带的 `ssh` 打开远程终端。密码会在出现提示时填入；密钥口令仍在终端里输入。
- 多个标签同时保持连接。终端标签排在左边，**主机**和 **SFTP** 固定在这组标签的右边。
- 14 套终端配色。TermHop Dark 是默认主题。终端可以设置背景图和透明度。
- SFTP 页浏览本机目录，并可以从一台主机打开 SSH 标签。
- 窗口最小 **1040×640**。按住顶栏空白处可以拖动窗口，双击空白处可以放大或还原。

快捷键：`Cmd+T` 再开一个本地终端，`Cmd+K` 打开新建页。

## 还没做

嵌套分屏、远端 SFTP、加密凭据库、端口转发、命令片段、串口、SSH agent、两步验证、生物识别解锁、云同步、远程文件编辑。范围见 [路线图](docs/roadmap.md)。

## 技术栈

| 层 | 选择 |
| --- | --- |
| 桌面壳 | Tauri 2 |
| 界面 | React 19、TypeScript、Vite 8 |
| 后端 | Rust |
| 终端 | xterm.js，本地 PTY 用 portable-pty |
| SSH | 系统 `ssh`，跑在 PTY 里 |
| 数据 | SQLite，文件在系统数据目录的 `TermHop/termhop.db` |

主机密钥交给 OpenSSH 的 `~/.ssh/known_hosts`，策略是 `StrictHostKeyChecking=accept-new`。密码目前以明文存在上面的 SQLite 文件里，说明见 [安全](docs/security.md)。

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

## 参考边界

界面用法参考常见的 SSH 客户端：左侧是主机库，顶部标签放终端。Termius 的程序、图标和名称不进入这个仓库。
