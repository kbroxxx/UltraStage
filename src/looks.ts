export interface AppColor {
  id: string;
  name: string;
  hint: string;
  accent: string;
  accentBright: string;
  preview: string;
}

export interface AppBackground {
  id: string;
  name: string;
  hint: string;
  bg: string;
  preview: string;
}

export const COLORS: AppColor[] = [
  {
    id: "cristal",
    name: "Cristal",
    hint: "Cian",
    accent: "#8bf3e6",
    accentBright: "#c8fbf4",
    preview: "linear-gradient(135deg, #8bf3e6, #5aa0d8)",
  },
  {
    id: "aurora",
    name: "Aurora",
    hint: "Violeta",
    accent: "#d7b4ff",
    accentBright: "#f0ddff",
    preview: "linear-gradient(135deg, #7b5cff, #e27bff)",
  },
  {
    id: "atardecer",
    name: "Atardecer",
    hint: "Naranja y rosa",
    accent: "#ffb086",
    accentBright: "#ffd7c2",
    preview: "linear-gradient(135deg, #ff8a4c, #ff5d8f)",
  },
  {
    id: "oceano",
    name: "Océano",
    hint: "Azul",
    accent: "#7ec8ff",
    accentBright: "#d4eeff",
    preview: "linear-gradient(135deg, #3aa0ff, #1d6f9a)",
  },
  {
    id: "neon",
    name: "Neón",
    hint: "Magenta y cian",
    accent: "#ff4fd8",
    accentBright: "#ffd0f4",
    preview: "linear-gradient(135deg, #ff4fd8, #3cf0ff)",
  },
  {
    id: "escenario",
    name: "Escenario",
    hint: "Dorado",
    accent: "#f0c36a",
    accentBright: "#ffe7b0",
    preview: "linear-gradient(135deg, #f0c36a, #c9842a)",
  },
];

export const BACKGROUNDS: AppBackground[] = [
  {
    id: "cristal",
    name: "Cristal",
    hint: "Vidrio cian",
    bg: "#1a2230",
    preview: "linear-gradient(135deg, #8bf3e6, #5aa0d8 55%, #1a2230)",
  },
  {
    id: "aurora",
    name: "Aurora",
    hint: "Luces violetas",
    bg: "#161226",
    preview: "linear-gradient(135deg, #7b5cff, #e27bff 48%, #1a1430)",
  },
  {
    id: "atardecer",
    name: "Atardecer",
    hint: "Cielo cálido",
    bg: "#2a1820",
    preview: "linear-gradient(135deg, #ff8a4c, #ff5d8f 52%, #2a1820)",
  },
  {
    id: "oceano",
    name: "Océano",
    hint: "Azul profundo",
    bg: "#0d1c2c",
    preview: "linear-gradient(135deg, #3aa0ff, #1d6f9a 50%, #0d1c2c)",
  },
  {
    id: "neon",
    name: "Neón",
    hint: "Rejilla magenta",
    bg: "#120816",
    preview: "linear-gradient(135deg, #ff4fd8, #3cf0ff 55%, #120816)",
  },
  {
    id: "escenario",
    name: "Escenario",
    hint: "Focos dorados",
    bg: "#16120c",
    preview: "linear-gradient(135deg, #f0c36a, #c9842a 50%, #16120c)",
  },
];

const THEME_IDS = new Set(COLORS.map((item) => item.id));

export function resolveThemeId(id: string | undefined): string {
  const value = (id || "").trim().toLowerCase();
  return THEME_IDS.has(value) ? value : "cristal";
}

export function resolveColor(id: string | undefined): AppColor {
  return COLORS.find((color) => color.id === resolveThemeId(id)) ?? COLORS[0];
}

export function resolveBackground(id: string | undefined): AppBackground {
  return BACKGROUNDS.find((background) => background.id === resolveThemeId(id)) ?? BACKGROUNDS[0];
}

export function normalizeAppearance<T extends { look?: string; color?: string; background?: string }>(
  settings: T
): T & { look: string; color: string; background: string } {
  const fallback = resolveThemeId(settings.look);
  const color = resolveThemeId(settings.color || fallback);
  const background = resolveThemeId(settings.background || fallback);
  return { ...settings, look: background, color, background };
}

export function applyTheme(colorId: string | undefined, backgroundId: string | undefined) {
  const color = resolveColor(colorId);
  const background = resolveBackground(backgroundId);
  const root = document.documentElement;
  root.dataset.color = color.id;
  root.dataset.bg = background.id;
  root.style.setProperty("--accent", color.accent);
  root.style.setProperty("--accent-bright", color.accentBright);
  root.style.setProperty("--cyan", color.accent);
  root.style.setProperty("--bg", background.bg);
}
