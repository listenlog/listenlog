import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

function rewriteMediaRange(css: string): string {
  return css
    .replace(/\(\s*width\s*>=\s*([^)]+?)\s*\)/g, "(min-width:$1)")
    .replace(/\(\s*width\s*<=\s*([^)]+?)\s*\)/g, "(max-width:$1)");
}

/** Rewrites CSS Media Queries Level 4 range syntax for macOS 12 / Safari 15 WKWebView. */
function legacyMediaQueries(): Plugin {
  return {
    name: "legacy-media-queries",
    enforce: "post",
    transform(code, id) {
      if (id.endsWith(".css") || id.includes(".css?")) {
        return { code: rewriteMediaRange(code), map: null };
      }
      return null;
    },
    generateBundle(_options, bundle) {
      for (const asset of Object.values(bundle)) {
        if (asset.type === "asset" && asset.fileName.endsWith(".css") && typeof asset.source === "string") {
          asset.source = rewriteMediaRange(asset.source);
        }
      }
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), legacyMediaQueries()],
  server: {
    port: 5173,
    proxy: {
      "/api": "http://127.0.0.1:8787",
      "/1": "http://127.0.0.1:8787",
    },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    cssTarget: "safari15",
  },
});
