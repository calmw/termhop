# 安全

这一页写的是 **0.1.0 代码现在的行为**。

## 密码存在哪里

主机保存在 SQLite：

- macOS：`~/Library/Application Support/TermHop/termhop.db`
- 其他系统：系统数据目录下的 `TermHop/termhop.db`

选择「用户名 + 密码」时保存密码。选择「用户名 + 密钥」时保存私钥路径并清空密码。选择「SSH agent」时不保存密码，连接交给本机 agent。一次性密钥是可选的 Base32 秘密。

没有设置主密码时，这些秘密仍以明文写在表里。在主机页设置主密码之后，TermHop 用 Argon2id 派生 256 位密钥，再用 AES-256-GCM 加密密码和一次性密钥。锁定或退出后内存里的密钥会清掉，数据库里只留 `v1:` 密文。主密码至少 8 位。

允许 Touch ID 之后，同一把密钥放进系统钥匙串，并用当前 Touch ID 保护。没有 Touch ID 的 Mac 会提示不可用。

密码不会放进 `ssh` 的命令行参数，避免出现在进程列表里。连接时，读线程只在第一次看到 `password:` 提示后，把密码写进 PTY。密钥口令不保存，由 OpenSSH 在终端里询问。

日志和错误文本里不写密码。界面上的密码框默认不回显。

## 主机密钥

校验交给系统 OpenSSH，不在 TermHop 里另存一套指纹。

启动参数包含 `StrictHostKeyChecking=accept-new`。第一次见到的主机会写入 `~/.ssh/known_hosts`。之后如果主机密钥变了，`ssh` 按 OpenSSH 自己的规则拒绝或提示。TermHop 这一版没有「忘记指纹」按钮。要换密钥，用 `ssh-keygen -R` 处理 `known_hosts`。

## 界面上的其他本地数据

主题、字号、背景图和透明度放在 WebView 的 `localStorage` 里，键名以 `termhop.` 开头。背景图是压缩后的 JPEG data URL。这些不是凭据，但背景图会留在本机。

没设置主密码之前，数据库里的密码仍然是明文。设置之后，能读到数据库文件的人看不到这些秘密，但拿到主密码或通过了 Touch ID 就可以解锁。

## 还不在范围内

SSH agent、键盘交互式两步验证、Touch ID 解锁。没做之前，认证方式就是主机上的密码，或磁盘上的私钥文件。
