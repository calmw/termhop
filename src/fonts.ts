export type TerminalFont = {
  id: string;
  label: string;
  family: string;
  check?: string;
};

export const terminalFonts: TerminalFont[] = [
  { id: "menlo", label: "Menlo", family: "Menlo, ui-monospace, monospace" },
  { id: "sf-mono", label: "SF Mono", family: '"SF Mono", Menlo, ui-monospace, monospace', check: "SF Mono" },
  { id: "monaco", label: "Monaco", family: "Monaco, Menlo, ui-monospace, monospace" },
  { id: "courier", label: "Courier New", family: '"Courier New", Courier, monospace' },
  { id: "jetbrains", label: "JetBrains Mono", family: '"JetBrains Mono", Menlo, ui-monospace, monospace', check: "JetBrains Mono" },
  { id: "fira", label: "Fira Code", family: '"Fira Code", Menlo, ui-monospace, monospace', check: "Fira Code" },
  { id: "source", label: "Source Code Pro", family: '"Source Code Pro", Menlo, ui-monospace, monospace', check: "Source Code Pro" },
  { id: "hack", label: "Hack", family: "Hack, Menlo, ui-monospace, monospace", check: "Hack" },
  { id: "sarasa", label: "Sarasa Mono", family: '"Sarasa Mono SC", "Sarasa Gothic SC", Menlo, ui-monospace, monospace', check: "Sarasa Mono SC" },
  { id: "cascadia", label: "Cascadia Mono", family: '"Cascadia Mono", "Cascadia Code", Menlo, ui-monospace, monospace', check: "Cascadia Mono" },
];

export const defaultTerminalFontId = "menlo";

export function findTerminalFont(id: string | null | undefined) {
  return terminalFonts.find((font) => font.id === id) ?? terminalFonts[0];
}

const genericFamilies = new Set(["monospace", "ui-monospace", "sans-serif", "serif"]);
const cjkFamilies = ['"PingFang SC"', '"Hiragino Sans GB"', '"Heiti SC"', '"Noto Sans CJK SC"'];

export function terminalFontStack(family: string) {
  const parts = family.split(",").map((part) => part.trim()).filter(Boolean);
  const bare = (name: string) => name.replace(/["']/g, "").toLowerCase();
  const specific = parts.filter((part) => !genericFamilies.has(bare(part)));
  const generic = parts.filter((part) => genericFamilies.has(bare(part)));
  const have = new Set(specific.map(bare));
  const cjk = cjkFamilies.filter((part) => !have.has(bare(part)));
  return [...specific, ...cjk, ...generic].join(", ");
}

function fontIsInstalled(name: string) {
  const width = (family: string) => {
    const probe = document.createElement("span");
    probe.textContent = "mmmmmmmmmmlliWW";
    probe.style.cssText = `position:absolute;left:-9999px;font-size:72px;font-family:${family}`;
    document.body.appendChild(probe);
    const measured = probe.offsetWidth;
    probe.remove();
    return measured;
  };
  const mono = width("monospace");
  const sans = width("sans-serif");
  return width(`"${name}", monospace`) !== mono || width(`"${name}", sans-serif`) !== sans;
}

export function availableTerminalFonts() {
  return terminalFonts.filter((font) => !font.check || fontIsInstalled(font.check));
}
