import { useCallback, useEffect, useState } from "react";
import { hostsList } from "./api";
import { HostsView } from "./components/HostsView";
import { NewTabView } from "./components/NewTabView";
import { SftpView } from "./components/SftpView";
import { TerminalPane } from "./components/TerminalPane";
import { ThemeDrawer } from "./components/ThemeDrawer";
import { defaultTerminalFontId, findTerminalFont } from "./fonts";
import { useI18n } from "./i18n";
import { defaultThemeId, findTheme } from "./themes";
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
  return tab.kind === "local" || tab.kind === "ssh";
}

function placeTabs(tabs: TabItem[]): TabItem[] {
  return [
    ...tabs.filter(isSession),
    ...tabs.filter((tab) => tab.kind === "launcher"),
    ...tabs.filter((tab) => tab.kind === "vaults"),
    ...tabs.filter((tab) => tab.kind === "sftp"),
  ];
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
  const [themeOpen, setThemeOpen] = useState(false);
  const [themeId, setThemeId] = useState(() => localStorage.getItem("termhop.theme") || defaultThemeId);
  const [fontSize, setFontSize] = useState(() => {
    const stored = Number(localStorage.getItem("termhop.fontSize"));
    return stored >= 12 && stored <= 20 ? stored : 13;
  });
  const [fontId, setFontId] = useState(() => findTerminalFont(localStorage.getItem("termhop.fontFamily") || defaultTerminalFontId).id);
  const [backgroundImage, setBackgroundImage] = useState(() => localStorage.getItem("termhop.backgroundImage") || "");
  const [backgroundOpacity, setBackgroundOpacity] = useState(() => {
    const raw = localStorage.getItem("termhop.backgroundOpacity");
    const stored = Number(raw);
    return raw !== null && stored >= 0 && stored <= 100 ? stored : 40;
  });

  const theme = findTheme(themeId);
  const sessions = tabs.filter((tab) => tab.kind === "local" || tab.kind === "ssh");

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

  const closeTab = useCallback((id: string) => {
    setTabs((current) => {
      const next = current.filter((tab) => tab.id !== id);
      setActiveId((active) => {
        if (active !== id) return active;
        return next.find(isSession)?.id ?? "vaults";
      });
      return next;
    });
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
        {sessions.map((tab) =>
          tab.kind === "local" || tab.kind === "ssh" ? (
            <div key={tab.sessionId} className={tab.id === active.id ? "pane active" : "pane"}>
              <TerminalPane
                sessionId={tab.sessionId}
                kind={tab.kind}
                hostId={tab.kind === "ssh" ? tab.hostId : undefined}
                active={tab.id === active.id}
                theme={theme}
                fontSize={fontSize}
                fontFamily={findTerminalFont(fontId).family}
                showImage={Boolean(backgroundImage)}
              />
            </div>
          ) : null,
        )}
        {active.kind === "vaults" && (
          <HostsView hosts={hosts} onChanged={refreshHosts} onOpenLocal={openLocal} onConnect={connectHost} />
        )}
        {active.kind === "sftp" && <SftpView hosts={hosts} onConnect={connectHost} />}
        {active.kind === "launcher" && <NewTabView hosts={hosts} onOpenLocal={openLocal} onConnect={connectHost} />}
        {themeOpen && (
          <ThemeDrawer
            themeId={theme.id}
            fontSize={fontSize}
            fontId={fontId}
            backgroundImage={backgroundImage}
            backgroundOpacity={backgroundOpacity}
            onTheme={chooseTheme}
            onFontSize={chooseFont}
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
