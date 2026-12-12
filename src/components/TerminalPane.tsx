import { useEffect, useRef } from "react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { decodeBase64, explain, onTermData, onTermExit, termClose, termOpenLocal, termOpenSerial, termOpenSsh, termResize, termWrite } from "../api";
import { localizeError, translate, useI18n } from "../i18n";
import { toXtermTheme, type TermPalette } from "../themes";
import type { SessionKind } from "../types";

type Props = {
  sessionId: string;
  kind: SessionKind;
  hostId?: string;
  device?: string;
  baud?: number;
  active: boolean;
  theme: TermPalette;
  fontSize: number;
  lineHeight: number;
  fontFamily: string;
  showImage: boolean;
};

export function TerminalPane({ sessionId, kind, hostId, device, baud, active, theme, fontSize, lineHeight, fontFamily, showImage }: Props) {
  const { locale } = useI18n();
  const localeRef = useRef(locale);
  localeRef.current = locale;
  const hostRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const activeRef = useRef(active);
  activeRef.current = active;

  useEffect(() => {
    const element = hostRef.current;
    if (!element) return;

    const term = new Terminal({
      fontFamily,
      fontSize,
      fontWeight: theme.id === "termhop-dark" ? "500" : "400",
      fontWeightBold: "700",
      lineHeight,
      cursorStyle: "block",
      cursorBlink: true,
      scrollback: 8000,
      allowTransparency: true,
      theme: terminalTheme(theme, showImage),
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(element);
    termRef.current = term;
    fitRef.current = fit;
    const viewport = element.querySelector(".xterm-viewport");
    const bar = document.createElement("div");
    const thumb = document.createElement("span");
    thumb.className = "term-scroll-thumb";
    bar.className = "term-scroll";
    bar.append(thumb);
    element.append(bar);
    let hideScrollbar = 0;
    const placeThumb = () => {
      if (!(viewport instanceof HTMLElement)) return;
      const view = viewport.clientHeight;
      const total = viewport.scrollHeight;
      const track = bar.clientHeight;
      if (total <= view + 1 || track <= 0) {
        bar.hidden = true;
        return;
      }
      bar.hidden = false;
      const height = Math.max(36, Math.round((view / total) * track));
      const travel = Math.max(0, track - height);
      const top = total === view ? 0 : (viewport.scrollTop / (total - view)) * travel;
      thumb.style.height = `${height}px`;
      thumb.style.transform = `translateY(${Math.round(top)}px)`;
    };
    const revealScrollbar = () => {
      placeThumb();
      element.classList.add("is-scrolling");
      window.clearTimeout(hideScrollbar);
      hideScrollbar = window.setTimeout(() => element.classList.remove("is-scrolling"), 700);
    };
    viewport?.addEventListener("scroll", revealScrollbar, { passive: true });
    const scrollDisposable = term.onScroll(() => revealScrollbar());

    const writeOutput = (payload: string) => {
      term.write(decodeBase64(payload));
    };
    let disposed = false;
    let unlistens: Array<() => void> = [];

    const ready = Promise.all([
      onTermData(sessionId, writeOutput),
      onTermExit(sessionId, () => {
        term.write(`\r\n\x1b[33m[${translate(localeRef.current, "session.ended")}]\x1b[0m\r\n`);
      }),
    ]).then((stops) => {
      if (disposed) {
        stops.forEach((stop) => stop());
        return;
      }
      unlistens = stops;
      fit.fit();
      const cols = Math.max(term.cols, 2);
      const rows = Math.max(term.rows, 2);
      const opening =
        kind === "ssh" && hostId
          ? termOpenSsh(sessionId, hostId, cols, rows)
          : kind === "serial" && device
            ? termOpenSerial(sessionId, device, baud || 115200)
            : termOpenLocal(sessionId, cols, rows);
      opening.catch((error) => {
        term.write(`\r\n\x1b[31m${localizeError(localeRef.current, explain(error))}\x1b[0m\r\n`);
      });
    });

    const onData = term.onData((data) => {
      termWrite(sessionId, data).catch(() => undefined);
    });
    const onResize = term.onResize(({ cols, rows }) => {
      if (cols >= 2 && rows >= 2) {
        termResize(sessionId, cols, rows).catch(() => undefined);
      }
    });
    term.attachCustomKeyEventHandler((event) => {
      if (event.type !== "keydown" || !event.metaKey) return true;
      const key = event.key.toLowerCase();
      if (key === "c" && term.hasSelection()) {
        navigator.clipboard.writeText(term.getSelection()).catch(() => undefined);
        return false;
      }
      if (key === "v") {
        navigator.clipboard
          .readText()
          .then((text) => {
            if (text) termWrite(sessionId, text).catch(() => undefined);
          })
          .catch(() => undefined);
        return false;
      }
      return true;
    });

    const observer = new ResizeObserver(() => {
      if (!activeRef.current) return;
      const box = element.getBoundingClientRect();
      if (box.width < 48 || box.height < 32) return;
      fit.fit();
      placeThumb();
    });
    observer.observe(element);

    return () => {
      disposed = true;
      viewport?.removeEventListener("scroll", revealScrollbar);
      scrollDisposable.dispose();
      window.clearTimeout(hideScrollbar);
      bar.remove();
      element.classList.remove("is-scrolling");
      onData.dispose();
      onResize.dispose();
      observer.disconnect();
      ready.then(() => {
        unlistens.forEach((stop) => stop());
      });
      termClose(sessionId).catch(() => undefined);
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [sessionId, kind, hostId, device, baud]);

  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    term.options.theme = terminalTheme(theme, showImage);
    term.options.fontFamily = fontFamily;
    term.options.fontSize = fontSize;
    term.options.fontWeight = theme.id === "termhop-dark" ? "500" : "400";
    term.options.fontWeightBold = "700";
    term.options.lineHeight = lineHeight;
    if (active) {
      fitRef.current?.fit();
      term.focus();
    }
  }, [theme, fontSize, lineHeight, fontFamily, active, showImage]);

  return (
    <div
      className={showImage ? "term-host transparent" : "term-host"}
      ref={hostRef}
      style={{ background: showImage ? "transparent" : theme.background, ["--scrollbar" as string]: scrollbarInk(theme.background) }}
    />
  );
}

function scrollbarInk(background: string) {
  const hex = background.replace("#", "");
  const value = Number.parseInt(hex.slice(0, 6), 16);
  if (!Number.isFinite(value) || hex.length < 6) return "rgba(255, 255, 255, 0.9)";
  const red = (value >> 16) & 255;
  const green = (value >> 8) & 255;
  const blue = value & 255;
  const luma = (red * 299 + green * 587 + blue * 114) / 1000;
  return luma > 160 ? "rgba(28, 32, 44, 0.72)" : "rgba(255, 255, 255, 0.9)";
}

function terminalTheme(theme: TermPalette, showImage: boolean) {
  return {
    ...toXtermTheme(theme),
    background: showImage ? "#00000000" : theme.background,
  };
}
