import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const CSS_PATH = join(import.meta.dir, "../src/styles/app.css");
const SRC_DIR = join(import.meta.dir, "../src");
const MIN_CONTRAST_AA = 4.5;

const BG_KEYS = ["bg", "surface", "surface-alt"] as const;
const FG_KEYS = ["ink", "muted", "accent", "ok", "warn", "err"] as const;

function parseHex(hex: string): [number, number, number] {
  const clean = hex.trim().replace("#", "");
  if (clean.length !== 6) throw new Error(`Invalid hex color: ${hex}`);
  return [
    parseInt(clean.slice(0, 2), 16) / 255,
    parseInt(clean.slice(2, 4), 16) / 255,
    parseInt(clean.slice(4, 6), 16) / 255,
  ];
}

function linearize(c: number): number {
  return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

function luminance(hex: string): number {
  const [r, g, b] = parseHex(hex).map(linearize);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(hexA: string, hexB: string): number {
  const l1 = luminance(hexA);
  const l2 = luminance(hexB);
  const [lighter, darker] = l1 >= l2 ? [l1, l2] : [l2, l1];
  return (lighter + 0.05) / (darker + 0.05);
}

function extractBlockVars(css: string, selector: string): Record<string, string> {
  const idx = css.indexOf(selector);
  if (idx === -1) throw new Error(`Missing CSS selector: ${selector}`);
  const start = css.indexOf("{", idx);
  const end = css.indexOf("}", start);
  const body = css.slice(start + 1, end);
  const vars: Record<string, string> = {};
  for (const match of body.matchAll(/--ll-([a-z-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;/g)) {
    vars[match[1]] = match[2];
  }
  return vars;
}

function walkFiles(dir: string): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) {
      out.push(...walkFiles(full));
    } else if (full.endsWith(".ts") || full.endsWith(".tsx")) {
      out.push(full);
    }
  }
  return out;
}

const css = readFileSync(CSS_PATH, "utf8");
const themes = [
  { name: "dark (:root)", vars: extractBlockVars(css, ":root") },
  { name: "light ([data-theme=\"light\"])", vars: extractBlockVars(css, '[data-theme="light"]') },
];

const failures: string[] = [];

for (const theme of themes) {
  for (const bg of BG_KEYS) {
    const bgHex = theme.vars[bg];
    if (!bgHex) {
      failures.push(`${theme.name}: missing --ll-${bg}`);
      continue;
    }
    for (const fg of FG_KEYS) {
      const fgHex = theme.vars[fg];
      if (!fgHex) {
        failures.push(`${theme.name}: missing --ll-${fg}`);
        continue;
      }
      const ratio = contrastRatio(fgHex, bgHex);
      if (ratio < MIN_CONTRAST_AA) {
        failures.push(
          `${theme.name}: --ll-${fg} (${fgHex}) on --ll-${bg} (${bgHex}) = ${ratio.toFixed(2)}:1 (requires >= ${MIN_CONTRAST_AA}:1)`,
        );
      }
    }
  }
}

if (css.includes("color-mix(")) {
  failures.push(`${CSS_PATH}: uses color-mix(), which breaks on macOS 12 WKWebView; use explicit rgba() vars`);
}

for (const file of walkFiles(SRC_DIR)) {
  const text = readFileSync(file, "utf8");
  const tiny = text.match(/text-\[(?:[0-9]|10|11)px\]/g);
  if (tiny) {
    failures.push(`${file}: contains sub-12px font size (${[...new Set(tiny)].join(", ")})`);
  }
  const colorMixOpacity = text.match(/\b(?:bg|border|text|ring|fill|stroke)-[a-z-]+(?:-[a-z]+)*\/[0-9]+\b/g);
  if (colorMixOpacity) {
    failures.push(
      `${file}: contains Tailwind /opacity color utility (${[...new Set(colorMixOpacity)].join(", ")}) which compiles to color-mix() and breaks on macOS 12 WKWebView; use semantic -soft/-hover/-border/-subtle/-backdrop tokens`,
    );
  }
  if (text.includes("color-mix(")) {
    failures.push(`${file}: contains inline color-mix(), which breaks on macOS 12 WKWebView; use explicit CSS vars`);
  }
}

if (failures.length > 0) {
  console.error("WCAG 2 AA check failed:");
  for (const f of failures) console.error(`  - ${f}`);
  process.exit(1);
}

console.log("WCAG 2 AA check passed (all Dark & Light theme color pairs >= 4.5:1, all text >= 12px).");
