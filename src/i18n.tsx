import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";

export type Locale = "en" | "zh-CN";

const en = {
  "tab.local": "Local",
  "tab.localN": "Local {n}",
  "tab.hosts": "Hosts",
  "tab.sftp": "SFTP",
  "tab.new": "New",
  "tab.close": "Close {title}",
  "tab.add": "New tab",
  "appearance": "Appearance",
  "appearance.close": "Close",
  "lang.label": "Language",
  "lang.en": "English",
  "lang.zh": "中文",
  "font.family": "Terminal font",
  "font.familyHint": "Menus keep the system font. This only changes the terminal.",
  "font.preview": "0123 ABC abc → ~",
  "font.size": "Font size",
  "font.smaller": "Decrease font size",
  "font.larger": "Increase font size",
  "bg.image": "Background",
  "bg.none": "None",
  "bg.choose": "Choose image",
  "bg.remove": "Remove",
  "bg.opacity": "Opacity {value}%",
  "bg.error": "This image can't be used. Try a smaller one.",
  "theme.label": "Theme",
  "rail.hosts": "Hosts",
  "rail.keys": "Keychain",
  "rail.forward": "Port forwarding",
  "rail.snippets": "Snippets",
  "rail.known": "Known hosts",
  "rail.logs": "Logs",
  "host.search": "Search hosts, or user@hostname",
  "host.connect": "Connect",
  "host.new": "+ New host",
  "host.terminal": "Terminal",
  "host.edit": "Edit",
  "host.delete": "Delete",
  "host.heading": "Hosts",
  "host.auth.key": "Key",
  "host.auth.password": "Password",
  "host.empty": "No hosts yet. Click “New host” to add one.",
  "host.deleteConfirm": "Delete host “{label}”?",
  "keys.title": "Keychain",
  "keys.hint": "Key paths stay on this computer. If a key has a passphrase, the terminal asks for it.",
  "keys.empty": "No hosts with a private key yet.",
  "known.title": "Known hosts",
  "known.hint": "On the first connection, OpenSSH asks whether to trust the host key and writes it to ~/.ssh/known_hosts. If the key changes, system SSH refuses the connection.",
  "known.empty": "No hosts yet.",
  "forward.title": "Port forwarding",
  "forward.text": "Local, remote, and dynamic forwarding will live here. This version connects terminals and the host library first.",
  "snippets.title": "Snippets",
  "snippets.text": "Saved commands will live here, and can be inserted into a terminal later.",
  "logs.title": "Logs",
  "logs.text": "Connection history will show up here. Host cards already show whether a host was opened recently.",
  "form.edit": "Edit host",
  "form.new": "New host",
  "form.close": "Close",
  "form.name": "Name",
  "form.namePlaceholder": "e.g. Seoul",
  "form.group": "Group",
  "form.address": "Address",
  "form.addressPlaceholder": "IP or hostname",
  "form.port": "Port",
  "form.username": "Username",
  "form.login": "Login",
  "form.passwordLogin": "Password",
  "form.keyLogin": "Key",
  "form.password": "Password",
  "form.hide": "Hide",
  "form.show": "Show",
  "form.passwordPlaceholder": "Login password",
  "form.keyPath": "Private key",
  "form.passwordNote": "Sign in with this username and password. The password stays on this computer and is filled in when you connect.",
  "form.keyNote": "Sign in with this username and private key. A key passphrase is asked for in the terminal.",
  "form.save": "Save",
  "group.personal": "Personal",
  "sftp.local": "Local",
  "sftp.up": "Up",
  "sftp.name": "Name",
  "sftp.modified": "Modified",
  "sftp.size": "Size",
  "sftp.kind": "Kind",
  "sftp.folder": "Folder",
  "sftp.file": "File",
  "sftp.connectTitle": "Connect to a host",
  "sftp.connectCopy": "Pick a saved host and open it in an SSH terminal. A remote file pane comes later.",
  "sftp.connect": "Connect in terminal",
  "new.search": "Search hosts",
  "new.local": "Open local terminal",
  "new.recent": "Recent hosts",
  "new.empty": "No matching hosts.",
  "error.addressRequired": "Enter an address.",
  "error.hostMissing": "That host was not found.",
  "error.sessionEnded": "The session has ended.",
  "session.ended": "Session ended",
  "error.sessionStart": "Could not start the session: {detail}",
  "error.openDir": "Could not open the folder: {detail}",
  "error.notFolder": "That is not a folder.",
  "error.readDir": "Could not read the folder: {detail}",
  "error.home": "Could not find the home directory.",
  "error.dataDir": "Could not find the local data directory.",
} as const;

export type MessageKey = keyof typeof en;

const zhCN: { [K in MessageKey]: string } = {
  "tab.local": "本地终端",
  "tab.localN": "本地终端 {n}",
  "tab.hosts": "主机",
  "tab.sftp": "SFTP",
  "tab.new": "新建",
  "tab.close": "关闭{title}",
  "tab.add": "新建标签",
  "appearance": "外观",
  "appearance.close": "关闭",
  "lang.label": "语言",
  "lang.en": "English",
  "lang.zh": "中文",
  "font.family": "终端字体",
  "font.familyHint": "菜单仍用系统字体。这里只改终端。",
  "font.preview": "0123 ABC abc → ~",
  "font.size": "字号",
  "font.smaller": "减小字号",
  "font.larger": "增大字号",
  "bg.image": "背景图",
  "bg.none": "无",
  "bg.choose": "选择图片",
  "bg.remove": "移除",
  "bg.opacity": "透明度 {value}%",
  "bg.error": "这张图没法用，换一张小一点的。",
  "theme.label": "主题",
  "rail.hosts": "主机",
  "rail.keys": "钥匙串",
  "rail.forward": "端口转发",
  "rail.snippets": "片段",
  "rail.known": "已知主机",
  "rail.logs": "日志",
  "host.search": "搜索主机，或 user@hostname",
  "host.connect": "连接",
  "host.new": "+ 新建主机",
  "host.terminal": "终端",
  "host.edit": "编辑",
  "host.delete": "删除",
  "host.heading": "主机",
  "host.auth.key": "密钥",
  "host.auth.password": "密码",
  "host.empty": "还没有主机。点「新建主机」加一台。",
  "host.deleteConfirm": "删除主机「{label}」？",
  "keys.title": "钥匙串",
  "keys.hint": "私钥路径保存在本机。连接时如果密钥有口令，会在终端里询问。",
  "keys.empty": "还没有绑定私钥的主机。",
  "known.title": "已知主机",
  "known.hint": "首次连接时，OpenSSH 会询问是否信任主机密钥，并写入 ~/.ssh/known_hosts。密钥变化时，系统 SSH 会拒绝连接。",
  "known.empty": "还没有主机。",
  "forward.title": "端口转发",
  "forward.text": "本地、远程和动态转发会放在这一页。当前版本先把终端和主机库做通。",
  "snippets.title": "片段",
  "snippets.text": "常用命令片段会放在这一页，之后可以从终端里插入。",
  "logs.title": "日志",
  "logs.text": "连接记录会显示在这里。现在可以在主机卡片上看到最近是否连接过。",
  "form.edit": "编辑主机",
  "form.new": "新建主机",
  "form.close": "关闭",
  "form.name": "名称",
  "form.namePlaceholder": "例如 首尔",
  "form.group": "分组",
  "form.address": "地址",
  "form.addressPlaceholder": "IP 或主机名",
  "form.port": "端口",
  "form.username": "用户名",
  "form.login": "登录方式",
  "form.passwordLogin": "用户名 + 密码",
  "form.keyLogin": "用户名 + 密钥",
  "form.password": "密码",
  "form.hide": "隐藏",
  "form.show": "显示",
  "form.passwordPlaceholder": "登录密码",
  "form.keyPath": "私钥路径",
  "form.passwordNote": "用这组用户名和密码登录。密码只保存在这台电脑上，连接时自动填入。",
  "form.keyNote": "用这组用户名和私钥登录。私钥如果有口令，会在终端里询问。",
  "form.save": "保存",
  "group.personal": "个人",
  "sftp.local": "本机",
  "sftp.up": "上级",
  "sftp.name": "名称",
  "sftp.modified": "修改时间",
  "sftp.size": "大小",
  "sftp.kind": "类型",
  "sftp.folder": "文件夹",
  "sftp.file": "文件",
  "sftp.connectTitle": "连接到主机",
  "sftp.connectCopy": "选择一台已保存的主机，用 SSH 终端连上去。远程文件栏会在下一期接上。",
  "sftp.connect": "用终端连接",
  "new.search": "搜索主机",
  "new.local": "打开本地终端",
  "new.recent": "最近的主机",
  "new.empty": "没有匹配的主机。",
  "error.addressRequired": "请填写地址。",
  "error.hostMissing": "找不到这台主机。",
  "error.sessionEnded": "会话已经结束。",
  "session.ended": "会话已结束",
  "error.sessionStart": "无法启动会话: {detail}",
  "error.openDir": "无法打开目录: {detail}",
  "error.notFolder": "这不是文件夹。",
  "error.readDir": "无法读取目录: {detail}",
  "error.home": "找不到用户主目录。",
  "error.dataDir": "找不到本机数据目录。",
};

const catalogs: Record<Locale, { [K in MessageKey]: string }> = {
  en,
  "zh-CN": zhCN,
};

export function translate(locale: Locale, key: MessageKey, vars?: Record<string, string | number>) {
  let text: string = catalogs[locale][key];
  if (vars) {
    for (const [name, value] of Object.entries(vars)) {
      text = text.split(`{${name}}`).join(String(value));
    }
  }
  return text;
}

const exactErrors: Record<string, MessageKey> = {
  "请填写地址": "error.addressRequired",
  "找不到这台主机": "error.hostMissing",
  "会话已经结束": "error.sessionEnded",
  "这不是文件夹": "error.notFolder",
  "找不到用户主目录": "error.home",
  "找不到本机数据目录": "error.dataDir",
};

const prefixErrors: Array<[string, MessageKey]> = [
  ["无法启动会话: ", "error.sessionStart"],
  ["无法打开目录: ", "error.openDir"],
  ["无法读取目录: ", "error.readDir"],
];

export function localizeError(locale: Locale, message: string) {
  const exact = exactErrors[message];
  if (exact) return translate(locale, exact);
  for (const [prefix, key] of prefixErrors) {
    if (message.startsWith(prefix)) {
      return translate(locale, key, { detail: message.slice(prefix.length) });
    }
  }
  return message;
}

type I18nValue = {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  t: (key: MessageKey, vars?: Record<string, string | number>) => string;
};

const I18nContext = createContext<I18nValue | null>(null);

function readLocale(): Locale {
  return localStorage.getItem("termhop.locale") === "zh-CN" ? "zh-CN" : "en";
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(readLocale);

  const setLocale = useCallback((next: Locale) => {
    localStorage.setItem("termhop.locale", next);
    setLocaleState(next);
  }, []);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  const t = useCallback((key: MessageKey, vars?: Record<string, string | number>) => translate(locale, key, vars), [locale]);

  return <I18nContext.Provider value={{ locale, setLocale, t }}>{children}</I18nContext.Provider>;
}

export function useI18n() {
  const value = useContext(I18nContext);
  if (!value) throw new Error("useI18n must be used within I18nProvider");
  return value;
}
