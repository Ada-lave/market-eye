import fs from "node:fs";
import path from "node:path";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";
import pkg from "./package.json" with { type: "json" };

function extractReleaseNotes(version: string): string {
  try {
    const changelogPath = path.resolve(import.meta.dirname, "CHANGELOG.md");
    const raw = fs.readFileSync(changelogPath, "utf8");
    const lines = raw.split(/\r?\n/);

    const readSection = (headerPrefix: string): string => {
      const start = lines.findIndex((line) => line.startsWith(headerPrefix));
      if (start === -1) return "";
      const collected: string[] = [];
      for (let i = start + 1; i < lines.length; i += 1) {
        if (lines[i].startsWith("## ")) break;
        collected.push(lines[i]);
      }
      return collected.join("\n").trim();
    };

    return readSection(`## ${version} `) || readSection(`## ${version}`) || readSection("## Unreleased");
  } catch {
    return "";
  }
}

export default defineConfig({
  plugins: [svelte()],
  define: {
    __APP_RELEASE_NOTES__: JSON.stringify(extractReleaseNotes(pkg.version)),
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
  },
});
