import { useEffect, useRef } from "react";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { decodeBase64, explain, onTermData, onTermExit, termClose, termOpenLocal, termOpenSsh, termResize, termWrite } from "../api";
import { localizeError, translate, useI18n } from "../i18n";
import { terminalFontStack } from "../fonts";
import { toXtermTheme, type TermPalette } from "../themes";
import type { SessionKind } from "../types";

type Props = {
  sessionId: string;
  kind: SessionKind;
  hostId?: string;
  active: boolean;
  theme: TermPalette;
  fontSize: number;
  lineHeight: number;
  fontFamily: string;
  showImage: boolean;
};

export function TerminalPane({ sessionId, kind, hostId, active, theme, fontSize, lineHeight, fontFamily, showImage }: Props) {
  const { locale } = useI18n();
  const localeRef = useRef(locale);
  localeRef.current = locale;
  const hostRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const activeRef = useRef(active);
  activeRef.current = active;
  installScrollCursor();

  useEffect(() => {
    const element = hostRef.current;
    if (!element) return;

    const term = new Terminal({
      fontFamily: terminalFontStack(fontFamily),
      fontSize,
      fontWeight: "normal",
      fontWeightBold: "bold",
      lineHeight,
      cursorStyle: "block",
      cursorBlink: true,
      scrollback: 8000,
      allowTransparency: true,
      rescaleOverlappingGlyphs: true,
      theme: terminalTheme(theme, showImage),
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(element);
    termRef.current = term;
    fitRef.current = fit;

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
      // Confirming an IME candidate also reports Space, Enter, or a number.
      // Let compositionend deliver the character, and do not pass that key through.
      if (event.isComposing) return false;
      if (event.type !== "keydown" || !event.metaKey) return true;
      const key = event.key.toLowerCase();
      if (key === "c" && term.hasSelection()) {
        navigator.clipboard.writeText(term.getSelection()).catch(() => undefined);
        return false;
      }
      // Leave Cmd+V alone so the browser can fire a real paste event.
      // navigator.clipboard.readText() is programmatic and shows macOS's Paste prompt.
      return true;
    });

    const onPaste = (event: ClipboardEvent) => {
      const text = event.clipboardData?.getData("text/plain");
      if (!text) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      termWrite(sessionId, text).catch(() => undefined);
    };
    // Capture the paste gesture itself; clipboardData is available without a permission prompt.
    element.addEventListener("paste", onPaste, true);

    const observer = new ResizeObserver(() => {
      if (!activeRef.current) return;
      const box = element.getBoundingClientRect();
      if (box.width < 48 || box.height < 32) return;
      fit.fit();
    });
    observer.observe(element);

    return () => {
      disposed = true;
      onData.dispose();
      onResize.dispose();
      element.removeEventListener("paste", onPaste, true);
      observer.disconnect();
      ready.then(() => {
        unlistens.forEach((stop) => stop());
      });
      termClose(sessionId).catch(() => undefined);
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [sessionId, kind, hostId]);

  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    term.options.theme = terminalTheme(theme, showImage);
    term.options.fontFamily = terminalFontStack(fontFamily);
    term.options.fontSize = fontSize;
    term.options.fontWeight = "normal";
    term.options.fontWeightBold = "bold";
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

function installScrollCursor() {
  const root = document.documentElement;
  if (root.dataset.scrollCursor === "1") return;
  root.dataset.scrollCursor = "1";
  const onScrollbar = (target: EventTarget | null) =>
    target instanceof Element && Boolean(target.closest(".xterm-scrollable-element > .scrollbar"));
  window.addEventListener("pointerdown", (event) => {
    if (!onScrollbar(event.target)) return;
    root.classList.add("term-scroll-dragging");
  });
  const clear = () => root.classList.remove("term-scroll-dragging");
  window.addEventListener("pointerup", clear);
  window.addEventListener("pointercancel", clear);
}

function scrollbarInk(background: string) {
  const hex = background.replace("#", "");
  const value = Number.parseInt(hex.slice(0, 6), 16);
  if (!Number.isFinite(value) || hex.length < 6) return "rgba(214, 220, 230, 0.34)";
  const red = (value >> 16) & 255;
  const green = (value >> 8) & 255;
  const blue = value & 255;
  const luma = (red * 299 + green * 587 + blue * 114) / 1000;
  return luma > 160 ? "rgba(28, 32, 44, 0.55)" : "rgba(214, 220, 230, 0.34)";
}

function terminalTheme(theme: TermPalette, showImage: boolean) {
  return {
    ...toXtermTheme(theme),
    background: showImage ? "#00000000" : theme.background,
  };
}
