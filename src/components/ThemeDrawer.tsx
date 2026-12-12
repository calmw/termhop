import { useState } from "react";
import { availableTerminalFonts, findTerminalFont } from "../fonts";
import { useI18n, type Locale } from "../i18n";
import { themes, type TermPalette } from "../themes";

type Props = {
  themeId: string;
  fontSize: number;
  lineHeight: number;
  fontId: string;
  backgroundImage: string;
  backgroundOpacity: number;
  onTheme: (id: string) => void;
  onFontSize: (size: number) => void;
  onLineHeight: (value: number) => void;
  onFontFamily: (id: string) => void;
  onBackgroundImage: (dataUrl: string) => void;
  onBackgroundOpacity: (opacity: number) => void;
  onClose: () => void;
};

export function ThemeDrawer({
  themeId,
  fontSize,
  lineHeight,
  fontId,
  backgroundImage,
  backgroundOpacity,
  onTheme,
  onFontSize,
  onLineHeight,
  onFontFamily,
  onBackgroundImage,
  onBackgroundOpacity,
  onClose,
}: Props) {
  const { locale, setLocale, t } = useI18n();
  const [imageError, setImageError] = useState("");
  const fonts = availableTerminalFonts();
  const selectedFont = findTerminalFont(fontId);

  async function pickImage(file: File | undefined) {
    if (!file) return;
    setImageError("");
    try {
      onBackgroundImage(await compressImage(file));
    } catch {
      setImageError(t("bg.error"));
    }
  }

  return (
    <aside className="theme-drawer">
      <div className="theme-head">
        <strong>{t("appearance")}</strong>
        <button type="button" className="text-btn" onClick={onClose}>
          {t("appearance.close")}
        </button>
      </div>
      <div className="font-row">
        <span>{t("lang.label")}</span>
        <div className="lang-switch" role="radiogroup" aria-label={t("lang.label")}>
          <button type="button" role="radio" aria-checked={locale === "en"} className={locale === "en" ? "active" : ""} onClick={() => setLocale("en")}>
            {t("lang.en")}
          </button>
          <button type="button" role="radio" aria-checked={locale === "zh-CN"} className={locale === "zh-CN" ? "active" : ""} onClick={() => setLocale("zh-CN" satisfies Locale)}>
            {t("lang.zh")}
          </button>
        </div>
      </div>
      <label className="font-select">
        <span>{t("font.family")}</span>
        <select aria-label={t("font.family")} value={selectedFont.id} onChange={(event) => onFontFamily(event.target.value)}>
          {fonts.map((font) => (
            <option key={font.id} value={font.id}>
              {font.label}
            </option>
          ))}
        </select>
      </label>
      <p className="font-hint">{t("font.familyHint")}</p>
      <div className="font-row">
        <span>{t("font.size")}</span>
        <div className="stepper">
          <button type="button" onClick={() => onFontSize(Math.max(12, fontSize - 1))} aria-label={t("font.smaller")}>
            −
          </button>
          <em>{fontSize}</em>
          <button type="button" onClick={() => onFontSize(Math.min(20, fontSize + 1))} aria-label={t("font.larger")}>
            +
          </button>
        </div>
      </div>
      <div className="font-row">
        <span>{t("font.lineHeight")}</span>
        <div className="stepper">
          <button type="button" onClick={() => onLineHeight(stepLineHeight(lineHeight, -0.1))} aria-label={t("font.tighter")}>
            −
          </button>
          <em>{lineHeight.toFixed(1)}</em>
          <button type="button" onClick={() => onLineHeight(stepLineHeight(lineHeight, 0.1))} aria-label={t("font.looser")}>
            +
          </button>
        </div>
      </div>
      <p className="font-preview" style={{ fontFamily: selectedFont.family, lineHeight }}>
        {t("font.preview")}
        <br />
        {t("font.preview")}
      </p>
      <p className="theme-label">{t("bg.image")}</p>
      <div className="bg-controls">
        {backgroundImage ? (
          <span className="bg-preview" style={{ backgroundImage: `url(${backgroundImage})` }} />
        ) : (
          <span className="bg-preview empty">{t("bg.none")}</span>
        )}
        <div className="bg-actions">
          <label className="bg-pick">
            {t("bg.choose")}
            <input
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif"
              onChange={(event) => {
                const file = event.target.files?.[0];
                event.target.value = "";
                void pickImage(file);
              }}
            />
          </label>
          {backgroundImage && (
            <button type="button" className="text-btn" onClick={() => onBackgroundImage("")}>
              {t("bg.remove")}
            </button>
          )}
        </div>
      </div>
      <p className="font-hint">{t("bg.sizeHint")}</p>
      <label className="opacity-row">
        <span>{t("bg.opacity", { value: backgroundOpacity })}</span>
        <input
          type="range"
          min={0}
          max={100}
          step={5}
          value={backgroundOpacity}
          disabled={!backgroundImage}
          onChange={(event) => onBackgroundOpacity(Number(event.target.value))}
        />
      </label>
      {imageError && <p className="bg-error">{imageError}</p>}
      <p className="theme-label">{t("theme.label")}</p>
      <ul className="theme-list">
        {themes.map((theme) => (
          <li key={theme.id}>
            <button
              type="button"
              className={theme.id === themeId ? "theme-item active" : "theme-item"}
              onClick={() => onTheme(theme.id)}
            >
              <Preview theme={theme} />
              <span>{theme.name}</span>
            </button>
          </li>
        ))}
      </ul>
    </aside>
  );
}

function stepLineHeight(current: number, delta: number) {
  const next = Math.round((current + delta) * 10) / 10;
  return Math.min(1.8, Math.max(1, next));
}

async function compressImage(file: File) {
  const bitmap = await createImageBitmap(file);
  const maxEdge = 1600;
  const scale = Math.min(1, maxEdge / Math.max(bitmap.width, bitmap.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(bitmap.width * scale));
  canvas.height = Math.max(1, Math.round(bitmap.height * scale));
  const context = canvas.getContext("2d");
  if (!context) {
    bitmap.close();
    throw new Error("canvas");
  }
  context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.82));
  if (!blob) throw new Error("blob");
  return await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

function Preview({ theme }: { theme: TermPalette }) {
  return (
    <span className="swatch" style={{ background: theme.background, borderColor: theme.selection }}>
      <i style={{ background: theme.green }} />
      <i style={{ background: theme.foreground, opacity: 0.7 }} />
      <i style={{ background: theme.blue }} />
    </span>
  );
}
