import DOMPurify from "dompurify";
import { marked } from "marked";

declare const __APP_RELEASE_NOTES__: string;

export function getBundledReleaseNotes(): string {
  return typeof __APP_RELEASE_NOTES__ === "string" ? __APP_RELEASE_NOTES__.trim() : "";
}

export function renderReleaseNotesMarkdown(markdown: string): string {
  const source = markdown.trim();
  if (!source) return "";
  const rawHtml = marked.parse(source, {
    async: false,
    gfm: true,
    breaks: true,
  });
  return DOMPurify.sanitize(typeof rawHtml === "string" ? rawHtml : "", {
    USE_PROFILES: { html: true },
  });
}
