# 架构

TermHop 是 Tauri 2 应用。界面跑在系统 WebView 里。本地 Shell、SSH 进程、数据库跑在 Rust 进程里。两边用 Tauri 命令和事件通信。

```text
React 界面
  标签、主机库、本机文件列表、xterm、主题
        │  invoke（打开、写入、调整大小、关闭、主机、列目录）
        │  event（终端输出、进程退出）
        ▼
Rust
  term    portable-pty。本地 shell，或系统 ssh
  db      SQLite 主机表
  files   本机目录
```

前端调用集中在 `src/api.ts`。组件里不直接散落 `invoke`。

## 谁负责什么

| 模块 | 文件 | 职责 |
| --- | --- | --- |
| 界面 | `src/App.tsx` 和 `src/components/` | 标签顺序、主机表单、主题、SFTP 页 |
| 终端 | `src/components/TerminalPane.tsx` | xterm、FitAddon、按键和尺寸 |
| 会话 | `src-tauri/src/term.rs` | 启动 PTY，转发字节，在密码提示出现时写入一次密码 |
| 主机 | `src-tauri/src/db.rs` | 主机的增删改查 |
| 文件 | `src-tauri/src/files.rs` | 列出本机目录 |

后端不理解标签和分屏。它只认识 session id。

SSH 不内嵌 russh。`term_open_ssh` 在 PTY 里启动系统 `ssh`，这样密码提示和密钥口令都走 OpenSSH 自己的交互。密码模式会关掉公钥认证；密钥模式在填写了路径时加上 `-i` 和 `IdentitiesOnly=yes`。

## 命令

| 命令 | 作用 |
| --- | --- |
| `hosts_list` / `hosts_save` / `hosts_delete` | 主机 |
| `list_dir` | 本机目录 |
| `term_open_local` / `term_open_ssh` | 打开会话 |
| `term_write` / `term_resize` / `term_close` | 输入、尺寸、关闭 |

终端输出事件是 `term-data-{id}`，载荷是 base64。退出事件是 `term-exit-{id}`。界面先监听，再调用打开命令。

## 会话数据流

1. 界面生成 session id，订阅上面两个事件，再 invoke 打开命令，带上列数和行数。
2. 本地终端启动 `$SHELL`（没有则 `/bin/zsh`），工作目录是用户主目录。
3. SSH 按主机记录组装 `ssh` 参数。若保存了密码，读线程在输出末尾看到 `password:` 时，向 PTY 写入一次密码和回车。
4. xterm 的输入写回 session。列数或行数小于 2 时，后端忽略这次 resize。
5. 关闭标签时调用 `term_close`。

## 终端必须守住的约束

- 被挡住的终端继续挂在文档里。隐藏时用 `visibility: hidden`，不用 `display: none`。后者会把容器压成 0×0，FitAddon 会算出错误尺寸。
- 调整尺寸时拒绝过小的列数或行数。后端忽略小于 2 的值。
- 每个 session 一个 xterm 实例。切换标签复用实例，不重新连接。
- 写给 xterm 的字节来自 base64 解码，避免把二进制输出当成有损字符串。

## 目录

```text
src/
  App.tsx                 标签、主题、启动时的本地终端
  api.ts                  Tauri 命令包装
  themes.ts               14 套配色
  types.ts
  components/
    HostsView.tsx
    TerminalPane.tsx
    SftpView.tsx
    NewTabView.tsx
    ThemeDrawer.tsx
src-tauri/src/
  lib.rs                  注册命令，启动时把窗口在屏幕上居中
  db.rs
  term.rs
  files.rs
src-tauri/capabilities/default.json
```

Tauri 2 的插件权限写在 `capabilities/default.json`。现在包含窗口拖动和双击放大。不要只在 `build.rs` 里声明自定义命令权限：当前命令走的是本地开发来源的默认放行。一旦改成应用自己的权限清单，就要把对应的 allow 写进 capability，否则界面调用会被拒绝。

## 依赖

Tauri 2.13 这一代。`@tauri-apps/api` 和 `@tauri-apps/cli` 使用 `^2`。终端是 `@xterm/xterm` 和 `@xterm/addon-fit`。数据库是带 bundled 特性的 rusqlite 0.32。PTY 是 portable-pty 0.8。
