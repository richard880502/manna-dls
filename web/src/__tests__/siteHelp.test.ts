// The prep chat's site manual (api/src/prep/chat/site_help.md) is what the AI reads before telling a
// teacher where to click: the 「…」 button labels and the 頁面： routes it quotes. A UI change that
// renames a button or moves a page leaves the manual stale, and the chat then gives wrong directions
// (issue #361). These tests read both sides straight from the repo, so a UI change that misses the
// manual fails CI until the manual is updated in the same change.
import { describe, expect, it } from "vitest";

// node:fs, typed for the calls made here (the web package has no Node types).
interface Fs {
  readdirSync(dir: URL, options: { withFileTypes: true }): { name: string; isDirectory(): boolean }[];
  readFileSync(file: URL, encoding: "utf8"): string;
}
const fs = (await import("node:fs" as string)) as Fs;

// Through a variable: Vite rewrites `new URL("…", import.meta.url)` into an asset URL.
const here = import.meta.url;
const src = new URL("../", here);
const MANUAL = new URL("../../../api/src/prep/chat/site_help.md", here);

/** Every .ts/.tsx under src as source text: the UI. __tests__ folders and *.test.* files are not. */
function uiSources(): string[] {
  const sources: string[] = [];
  const walk = (dir: URL) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        // Trailing slash: without it the last segment is replaced when resolving children.
        if (entry.name !== "__tests__") walk(new URL(`${entry.name}/`, dir));
      } else if (/\.(ts|tsx)$/.test(entry.name) && !/\.test\./.test(entry.name)) {
        sources.push(fs.readFileSync(new URL(entry.name, dir), "utf8"));
      }
    }
  };
  walk(src);
  return sources;
}

const manual = () => fs.readFileSync(MANUAL, "utf8");

/** The manual's sections: each `## ` heading with the text down to the next heading. */
function sections(): { title: string; body: string }[] {
  const text = manual();
  const heads = [...text.matchAll(/^## .*$/gm)];
  return heads.map((head, i) => ({
    title: head[0].slice(3).trim(),
    body: text.slice(head.index ?? 0, heads[i + 1]?.index ?? text.length),
  }));
}

describe("網站操作說明（備課對話用）", () => {
  it("every 「…」 label in the manual appears in the UI source", () => {
    const sources = uiSources();
    const labels = [...manual().matchAll(/「([^」]+)」/g)].map(([, label = ""]) => label);
    expect(labels.length).toBeGreaterThan(10);
    const missing = labels.filter((label) => !sources.some((source) => source.includes(label)));
    expect(missing).toEqual([]);
  });

  it("every page in the manual is a route", () => {
    const app = fs.readFileSync(new URL("App.tsx", src), "utf8");
    const pages = [...manual().matchAll(/^- 頁面：(.*)$/gm)].flatMap(([, list = ""]) =>
      list.split("、").map((part) => (part.split("（")[0] ?? "").trim()).filter((p) => p.startsWith("/")),
    );
    expect(pages.length).toBeGreaterThan(5);
    const bad = pages.filter((path) =>
      path === "/" ? !app.includes("<Route index") : !app.includes(`path="${path.slice(1)}"`),
    );
    expect(bad).toEqual([]);
  });

  it("the manual has sections", () => {
    const parts = sections();
    expect(parts.length).toBeGreaterThanOrEqual(10);
    const lines = ["- 頁面：", "- 怎麼進去：", "- 用途：", "- 老師可能會問："];
    const thin = parts.filter((s) => lines.some((line) => !s.body.includes(line))).map((s) => s.title);
    expect(thin).toEqual([]);
  });
});
