export type TermPalette = {
  id: string;
  name: string;
  background: string;
  foreground: string;
  cursor: string;
  selection: string;
  black: string;
  red: string;
  green: string;
  yellow: string;
  blue: string;
  magenta: string;
  cyan: string;
  white: string;
  brightBlack: string;
  brightGreen: string;
  chrome: string;
};

type ThemeInput = Pick<TermPalette, "id" | "name" | "background" | "foreground" | "cursor" | "selection"> &
  Partial<Omit<TermPalette, "id" | "name" | "background" | "foreground" | "cursor" | "selection">>;

const ansi = (partial: ThemeInput): TermPalette => ({
  black: partial.black ?? "#1c1c1c",
  red: partial.red ?? "#e06c75",
  green: partial.green ?? "#98c379",
  yellow: partial.yellow ?? "#e5c07b",
  blue: partial.blue ?? "#61afef",
  magenta: partial.magenta ?? "#c678dd",
  cyan: partial.cyan ?? "#56b6c2",
  white: partial.white ?? "#d7dbe0",
  brightBlack: partial.brightBlack ?? "#5c6370",
  brightGreen: partial.brightGreen ?? partial.green ?? "#b6e3a8",
  id: partial.id,
  name: partial.name,
  background: partial.background,
  foreground: partial.foreground,
  cursor: partial.cursor,
  selection: partial.selection,
  chrome: partial.chrome ?? partial.foreground,
});

export const themes: TermPalette[] = [
  ansi({
    id: "termhop-dark",
    name: "TermHop Dark",
    background: "#11111f",
    foreground: "#23aa55",
    cursor: "#23aa55",
    selection: "#1c4634",
    chrome: "#7b7e95",
    black: "#11111f",
    green: "#23aa55",
    brightGreen: "#23aa55",
    cyan: "#1e7af4",
    blue: "#1e7af4",
    white: "#d7dbe6",
  }),
  ansi({
    id: "termhop-light",
    name: "TermHop Light",
    background: "#f7f4ef",
    foreground: "#2c313a",
    cursor: "#0f766e",
    selection: "#d9e4dd",
    black: "#2c313a",
    green: "#0f766e",
    white: "#f7f4ef",
    brightBlack: "#6b7280",
  }),
  ansi({
    id: "flexoki-dark",
    name: "Flexoki Dark",
    background: "#100f0f",
    foreground: "#cecdc3",
    cursor: "#cecdc3",
    selection: "#343331",
    red: "#d14d41",
    green: "#879a39",
    yellow: "#d0a215",
    blue: "#4385be",
    magenta: "#ce5d97",
    cyan: "#3aa99f",
  }),
  ansi({
    id: "flexoki-light",
    name: "Flexoki Light",
    background: "#fffcf0",
    foreground: "#100f0f",
    cursor: "#100f0f",
    selection: "#e6e4d9",
    black: "#100f0f",
    red: "#af3029",
    green: "#66800b",
    yellow: "#ad8301",
    blue: "#205ea6",
    magenta: "#a02f6f",
    cyan: "#24837b",
    white: "#fffcf0",
  }),
  ansi({
    id: "kanagawa-wave",
    name: "Kanagawa Wave",
    background: "#1f1f28",
    foreground: "#dcd7ba",
    cursor: "#c8c093",
    selection: "#2d4f67",
    red: "#c34043",
    green: "#76946a",
    yellow: "#c0a36e",
    blue: "#7e9cd8",
    magenta: "#957fb8",
    cyan: "#6a9589",
  }),
  ansi({
    id: "kanagawa-dragon",
    name: "Kanagawa Dragon",
    background: "#181616",
    foreground: "#c5c9c5",
    cursor: "#c8c093",
    selection: "#2a2a2a",
    red: "#c4746e",
    green: "#8a9a7b",
    yellow: "#c4b28a",
    blue: "#8ba4b0",
    magenta: "#a292a3",
    cyan: "#8ea4a2",
  }),
  ansi({
    id: "kanagawa-lotus",
    name: "Kanagawa Lotus",
    background: "#f2ecbc",
    foreground: "#545464",
    cursor: "#43436c",
    selection: "#d5cea3",
    black: "#545464",
    red: "#c84053",
    green: "#6f894e",
    yellow: "#77713f",
    blue: "#4d699b",
    magenta: "#b35b79",
    cyan: "#597b75",
    white: "#f2ecbc",
  }),
  ansi({
    id: "hacker-blue",
    name: "Hacker Blue",
    background: "#0b1020",
    foreground: "#d7e3ff",
    cursor: "#6cb6ff",
    selection: "#1d3f73",
    green: "#7ee0ff",
    blue: "#6cb6ff",
    cyan: "#8be9fd",
  }),
  ansi({
    id: "hacker-green",
    name: "Hacker Green",
    background: "#031207",
    foreground: "#b7f7c4",
    cursor: "#39ff14",
    selection: "#0e3b1c",
    green: "#39ff14",
    brightGreen: "#9dff6b",
  }),
  ansi({
    id: "hacker-red",
    name: "Hacker Red",
    background: "#14080b",
    foreground: "#ffd0d4",
    cursor: "#ff4d57",
    selection: "#5a1820",
    red: "#ff4d57",
    green: "#ff8b94",
  }),
  ansi({
    id: "everforest-dark",
    name: "Everforest Dark",
    background: "#2d353b",
    foreground: "#d3c6aa",
    cursor: "#a7c080",
    selection: "#475258",
    red: "#e67e80",
    green: "#a7c080",
    yellow: "#dbbc7f",
    blue: "#7fbbb3",
    magenta: "#d699b6",
    cyan: "#83c092",
  }),
  ansi({
    id: "everforest-light",
    name: "Everforest Light",
    background: "#fdf6e3",
    foreground: "#5c6a72",
    cursor: "#8da101",
    selection: "#efe4c4",
    black: "#5c6a72",
    red: "#f85552",
    green: "#8da101",
    yellow: "#dfa000",
    blue: "#3a94c5",
    magenta: "#df69ba",
    cyan: "#35a77c",
    white: "#fdf6e3",
  }),
  ansi({
    id: "night-owl",
    name: "Night Owl",
    background: "#011627",
    foreground: "#d6deeb",
    cursor: "#80a4c2",
    selection: "#1d3b53",
    red: "#ef5350",
    green: "#22da6e",
    yellow: "#addb67",
    blue: "#82aaff",
    magenta: "#c792ea",
    cyan: "#21c7a8",
  }),
  ansi({
    id: "light-owl",
    name: "Light Owl",
    background: "#f0f0f0",
    foreground: "#403f53",
    cursor: "#403f53",
    selection: "#d3e8ff",
    black: "#403f53",
    red: "#de3d3b",
    green: "#08916a",
    yellow: "#e0af02",
    blue: "#288ed7",
    magenta: "#d6438a",
    cyan: "#2aa298",
    white: "#f0f0f0",
  }),
];

export const defaultThemeId = "termhop-dark";

export function findTheme(id: string) {
  return themes.find((theme) => theme.id === id) ?? themes[0];
}

export function toXtermTheme(theme: TermPalette) {
  return {
    background: theme.background,
    foreground: theme.foreground,
    cursor: theme.cursor,
    selectionBackground: theme.selection,
    black: theme.black,
    red: theme.red,
    green: theme.green,
    yellow: theme.yellow,
    blue: theme.blue,
    magenta: theme.magenta,
    cyan: theme.cyan,
    white: theme.white,
    brightBlack: theme.brightBlack,
    brightRed: theme.red,
    brightGreen: theme.brightGreen,
    brightYellow: theme.yellow,
    brightBlue: theme.blue,
    brightMagenta: theme.magenta,
    brightCyan: theme.cyan,
    brightWhite: theme.white,
  };
}
