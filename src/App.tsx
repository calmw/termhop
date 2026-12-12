import { useCallback, useEffect, useState } from "react";
import { hostsList, termWrite } from "./api";
import { HostsView } from "./components/HostsView";
import { NewTabView } from "./components/NewTabView";
import { SftpView } from "./components/SftpView";
import { TerminalPane } from "./components/TerminalPane";
import { SplitView } from "./components/SplitView";
import { ThemeDrawer } from "./components/ThemeDrawer";
import { defaultTerminalFontId, findTerminalFont } from "./fonts";
import { useI18n } from "./i18n";
import { defaultThemeId, findTheme } from "./themes";
import { contains, leafIds, removeLeaf, replaceLeaf, type Tree } from "./split";
import type { Host, TabItem } from "./types";
import "./App.css";

function TabIcon({ kind }: { kind: TabItem["kind"] }) {
  if (kind === "vaults") {
    return (
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <rect x="2.4" y="2.6" width="11.2" height="4.2" rx="1.2" fill="none" stroke="currentColor" strokeWidth="1.4" />
        <rect x="2.4" y="9.2" width="11.2" height="4.2" rx="1.2" fill="none" stroke="currentColor" strokeWidth="1.4" />
        <circle cx="4.6" cy="4.7" r="0.6" fill="currentColor" />
        <circle cx="4.6" cy="11.3" r="0.6" fill="currentColor" />
      </svg>
    );
  }
  if (kind === "sftp") {
    return (
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M2.2 5.2h4l1.2 1.4h6.4v6.1a1.2 1.2 0 0 1-1.2 1.2H3.4a1.2 1.2 0 0 1-1.2-1.2V5.2Z" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round" />
      </svg>
    );
  }
  if (kind === "launcher") {
    return (
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <rect x="2.4" y="2.4" width="11.2" height="11.2" rx="2.2" fill="none" stroke="currentColor" strokeWidth="1.4" />
        <path d="M8 5.2v5.6M5.2 8h5.6" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <rect x="2.2" y="3" width="11.6" height="10" rx="2" fill="none" stroke="currentColor" strokeWidth="1.4" />
      <path d="M4.6 6.4 6.5 8 4.6 9.6M8 10.2h3.2" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function isSession(tab: TabItem) {
  return tab.kind === "local" || tab.kind === "ssh" || tab.kind === "serial";
}

function placeTabs(tabs: TabItem[]): TabItem[] {
  return [
    ...tabs.filter(isSession),
    ...tabs.filter((tab) => tab.kind === "launcher"),
    ...tabs.filter((tab) => tab.kind === "vaults"),
    ...tabs.filter((tab) => tab.kind === "sftp"),
  ];
}

function readLineHeight(raw: string | null) {
  const stored = Number(raw);
  if (raw === null || raw === "" || !Number.isFinite(stored)) return 1.1;
  const stepped = Math.round(stored * 10) / 10;
  return stepped >= 1 && stepped <= 1.8 ? stepped : 1.1;
}

function startup() {
  const sessionId = crypto.randomUUID();
  const tabs: TabItem[] = [
    { id: sessionId, kind: "local", title: "Local", sessionId },
    { id: "vaults", kind: "vaults", title: "Hosts" },
    { id: "sftp", kind: "sftp", title: "SFTP" },
  ];
  return { tabs, activeId: sessionId };
}

export default function App() {
  const { t } = useI18n();
  const [boot] = useState(startup);
  const [tabs, setTabs] = useState<TabItem[]>(boot.tabs);
  const [activeId, setActiveId] = useState<string>(boot.activeId);
  const [hosts, setHosts] = useState<Host[]>([]);
  const [layout, setLayout] = useState<Tree | null>(null);
  const [themeOpen, setThemeOpen] = useState(false);
  const [themeId, setThemeId] = useState(() => localStorage.getItem("termhop.theme") || defaultThemeId);
  const [fontSize, setFontSize] = useState(() => {
    const stored = Number(localStorage.getItem("termhop.fontSize"));
    return stored >= 12 && stored <= 20 ? stored : 14;
  });
  const [lineHeight, setLineHeight] = useState(() => readLineHeight(localStorage.getItem("termhop.lineHeight")));
  const [fontId, setFontId] = useState(() => findTerminalFont(localStorage.getItem("termhop.fontFamily") || defaultTerminalFontId).id);
  const [backgroundImage, setBackgroundImage] = useState(() => localStorage.getItem("termhop.backgroundImage") || "");
  const [backgroundOpacity, setBackgroundOpacity] = useState(() => {
    const raw = localStorage.getItem("termhop.backgroundOpacity");
    const stored = Number(raw);
    return raw !== null && stored >= 0 && stored <= 100 ? stored : 5;
  });

  const theme = findTheme(themeId);
  const sessions = tabs.filter(isSession);

  const refreshHosts = useCallback(() => {
    hostsList()
      .then(setHosts)
      .catch(() => setHosts([]));
  }, []);

  useEffect(() => {
    refreshHosts();
  }, [refreshHosts]);

  const openLocal = useCallback(() => {
    const sessionId = crypto.randomUUID();
    setTabs((current) => {
      const count = current.filter((tab) => tab.kind === "local").length;
      const title = count === 0 ? "Local" : `Local ${count + 1}`;
      return placeTabs([
        ...current.filter((tab) => tab.kind !== "launcher"),
        { id: sessionId, kind: "local", title, sessionId },
      ]);
    });
    setActiveId(sessionId);
    setThemeOpen(false);
  }, []);

  const openLauncher = useCallback(() => {
    setTabs((current) =>
      placeTabs(current.some((tab) => tab.id === "launcher") ? current : [...current, { id: "launcher", kind: "launcher", title: "New" }]),
    );
    setActiveId("launcher");
  }, []);

  const connectHost = useCallback((host: Host) => {
    const sessionId = crypto.randomUUID();
    setTabs((current) =>
      placeTabs([
        ...current.filter((tab) => tab.kind !== "launcher"),
        { id: sessionId, kind: "ssh", title: host.label, sessionId, hostId: host.id },
      ]),
    );
    setActiveId(sessionId);
    setThemeOpen(false);
  }, []);

  const splitSession = useCallback((axis: "x" | "y", tab: TabItem) => {
    setTabs((current) => placeTabs([...current.filter((item) => item.kind !== "launcher"), tab]));
    setLayout((current) => {
      const leaf = { kind: "leaf" as const, id: tab.id };
      if (!current || !contains(current, activeId)) {
        return { kind: "split", axis, ratio: 0.5, a: { kind: "leaf", id: activeId }, b: leaf };
      }
      return replaceLeaf(current, activeId, { kind: "split", axis, ratio: 0.5, a: { kind: "leaf", id: activeId }, b: leaf });
    });
    setActiveId(tab.id);
    setThemeOpen(false);
  }, [activeId]);

  const splitLocal = useCallback((axis: "x" | "y") => {
    const sessionId = crypto.randomUUID();
    splitSession(axis, { id: sessionId, kind: "local", title: "Local", sessionId });
  }, [splitSession]);

  const splitHost = useCallback((host: Host) => {
    const sessionId = crypto.randomUUID();
    splitSession("x", { id: sessionId, kind: "ssh", title: host.label, sessionId, hostId: host.id });
  }, [splitSession]);

  const openSerial = useCallback((device: string, baud: number) => {
    const sessionId = crypto.randomUUID();
    const name = device.split("/").pop() || device;
    setTabs((current) => placeTabs([...current.filter((item) => item.kind !== "launcher"), { id: sessionId, kind: "serial", title: name, sessionId, device, baud }]));
    setActiveId(sessionId);
  }, []);

  const sendSnippet = useCallback((body: string) => {
    const tab = tabs.find((item) => item.id === activeId);
    if (!tab || !isSession(tab)) return t("snippets.needTerm");
    termWrite(tab.sessionId, body).catch(() => undefined);
    return "";
  }, [activeId, t, tabs]);

  const closeTab = useCallback((id: string) => {
    setTabs((current) => {
      const next = current.filter((tab) => tab.id !== id);
      setActiveId((active) => {
        if (active !== id) return active;
        return next.find(isSession)?.id ?? "vaults";
      });
      return next;
    });
    setLayout((current) => (current ? removeLeaf(current, id) : current));
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.metaKey) return;
      const key = event.key.toLowerCase();
      if (key === "t") {
        event.preventDefault();
        openLocal();
      } else if (key === "k") {
        event.preventDefault();
        openLauncher();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openLauncher, openLocal]);

  function chooseTheme(id: string) {
    setThemeId(id);
    localStorage.setItem("termhop.theme", id);
  }

  function chooseFont(size: number) {
    setFontSize(size);
    localStorage.setItem("termhop.fontSize", String(size));
  }

  function chooseLineHeight(value: number) {
    const next = readLineHeight(String(value));
    setLineHeight(next);
    localStorage.setItem("termhop.lineHeight", String(next));
  }

  function chooseFontFamily(id: string) {
    const next = findTerminalFont(id).id;
    setFontId(next);
    localStorage.setItem("termhop.fontFamily", next);
  }

  function chooseBackground(dataUrl: string) {
    if (dataUrl) localStorage.setItem("termhop.backgroundImage", dataUrl);
    else localStorage.removeItem("termhop.backgroundImage");
    setBackgroundImage(dataUrl);
  }

  function chooseOpacity(opacity: number) {
    setBackgroundOpacity(opacity);
    localStorage.setItem("termhop.backgroundOpacity", String(opacity));
  }

  let localOrdinal = 0;
  const displayTabs = tabs.map((tab) => {
    if (tab.kind === "local") {
      localOrdinal += 1;
      return { ...tab, title: localOrdinal === 1 ? t("tab.local") : t("tab.localN", { n: localOrdinal }) };
    }
    if (tab.kind === "vaults") return { ...tab, title: t("tab.hosts") };
    if (tab.kind === "sftp") return { ...tab, title: t("tab.sftp") };
    if (tab.kind === "launcher") return { ...tab, title: t("tab.new") };
    if (tab.kind === "serial") return { ...tab, title: tab.title || t("tab.serial") };
    return tab;
  });
  const active = displayTabs.find((tab) => tab.id === activeId) ?? displayTabs[0];
  const onTerminal = active.kind === "local" || active.kind === "ssh";

  return (
    <div className="app">
      <header
        className={onTerminal ? "tabbar tabbar-terminal" : "tabbar"}
        style={
          onTerminal
            ? {
                background: theme.background,
                color: theme.id === "termhop-dark" ? theme.chrome : theme.foreground,
                ...(theme.id === "termhop-dark"
                  ? {
                      ["--tab-mix" as string]: "100%",
                      ["--tab-idle-bg" as string]: "#171b29",
                      ["--tab-active-bg" as string]: "#152a29",
                      ["--tab-active-fg" as string]: theme.foreground,
                    }
                  : null),
              }
            : undefined
        }
        data-tauri-drag-region="deep"
      >
        <div className="traffic-space" data-tauri-drag-region />
        {displayTabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            className={tab.id === active.id ? "tab active" : "tab"}
            onClick={() => setActiveId(tab.id)}
          >
            <TabIcon kind={tab.kind} />
            <span>{tab.title}</span>
            {tab.kind !== "vaults" && tab.kind !== "sftp" && (
              <i
                className="tab-close"
                role="button"
                aria-label={t("tab.close", { title: tab.title })}
                onClick={(event) => {
                  event.stopPropagation();
                  closeTab(tab.id);
                }}
              >
                ×
              </i>
            )}
          </button>
        ))}
        {onTerminal && (
          <>
            <button type="button" className="tab-add" onClick={() => splitLocal("x")} aria-label={t("split.right")}>
              ▭
            </button>
            <button type="button" className="tab-add" onClick={() => splitLocal("y")} aria-label={t("split.down")}>
              ▯
            </button>
          </>
        )}
        <button type="button" className="tab-add" onClick={openLauncher} aria-label={t("tab.add")}>
          +
        </button>
        <div className="tab-spacer" data-tauri-drag-region />
        <button type="button" className="icon-btn" onClick={() => setThemeOpen((open) => !open)} aria-label={t("appearance")}>
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="2.1" fill="none" stroke="currentColor" strokeWidth="1.4" />
            <path d="M8 1.7v1.7M8 12.6v1.7M1.7 8h1.7M12.6 8h1.7M3.5 3.5l1.2 1.2M11.3 11.3l1.2 1.2M12.5 3.5l-1.2 1.2M4.7 11.3l-1.2 1.2" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
          </svg>
        </button>
      </header>
      <div className="stage" style={onTerminal ? { background: theme.background } : undefined}>
        {onTerminal && backgroundImage && (
          <div
            className="stage-image"
            style={{ backgroundImage: `url(${backgroundImage})`, opacity: backgroundOpacity / 100 }}
          />
        )}
        {layout && contains(layout, active.id) ? (
          <div className="pane active">
            <SplitView
              tree={layout}
              onChange={setLayout}
              renderLeaf={(id) => {
                const tab = sessions.find((item) => item.id === id);
                if (!tab || (tab.kind !== "local" && tab.kind !== "ssh" && tab.kind !== "serial")) return null;
                return (
                  <div className={tab.id === active.id ? "split-leaf focused" : "split-leaf"} onMouseDown={() => setActiveId(tab.id)}>
                    <TerminalPane
                      sessionId={tab.sessionId}
                      kind={tab.kind}
                      hostId={tab.kind === "ssh" ? tab.hostId : undefined}
                      device={tab.kind === "serial" ? tab.device : undefined}
                      baud={tab.kind === "serial" ? tab.baud : undefined}
                      active={tab.id === active.id && onTerminal}
                      theme={theme}
                      fontSize={fontSize}
                      lineHeight={lineHeight}
                      fontFamily={findTerminalFont(fontId).family}
                      showImage={Boolean(backgroundImage)}
                    />
                  </div>
                );
              }}
            />
          </div>
        ) : null}
        {sessions.map((tab) =>
          layout && leafIds(layout).includes(tab.id) ? null : (
            <div key={tab.sessionId} className={tab.id === active.id ? "pane active" : "pane"}>
              <TerminalPane
                sessionId={tab.sessionId}
                kind={tab.kind}
                hostId={tab.kind === "ssh" ? tab.hostId : undefined}
                device={tab.kind === "serial" ? tab.device : undefined}
                baud={tab.kind === "serial" ? tab.baud : undefined}
                active={tab.id === active.id}
                theme={theme}
                fontSize={fontSize}
                lineHeight={lineHeight}
                fontFamily={findTerminalFont(fontId).family}
                showImage={Boolean(backgroundImage)}
              />
            </div>
          ),
        )}
        {active.kind === "vaults" && (
          <HostsView hosts={hosts} onChanged={refreshHosts} onOpenLocal={openLocal} onConnect={connectHost} onSplitConnect={splitHost} onOpenSerial={openSerial} onSendSnippet={sendSnippet} />
        )}
        {active.kind === "sftp" && <SftpView hosts={hosts} onConnect={connectHost} />}
        {active.kind === "launcher" && <NewTabView hosts={hosts} onOpenLocal={openLocal} onConnect={connectHost} />}
        {themeOpen && (
          <ThemeDrawer
            themeId={theme.id}
            fontSize={fontSize}
            lineHeight={lineHeight}
            fontId={fontId}
            backgroundImage={backgroundImage}
            backgroundOpacity={backgroundOpacity}
            onTheme={chooseTheme}
            onFontSize={chooseFont}
            onLineHeight={chooseLineHeight}
            onFontFamily={chooseFontFamily}
            onBackgroundImage={chooseBackground}
            onBackgroundOpacity={chooseOpacity}
            onClose={() => setThemeOpen(false)}
          />
        )}
      </div>
    </div>
  );
}
