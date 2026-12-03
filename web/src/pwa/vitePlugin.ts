import type { Plugin } from "vite";

/** Files from `public/` the installed app needs offline; their names do not change. */
export const PUBLIC_SHELL = [
  "/manifest.webmanifest",
  "/favicon.svg",
  "/favicon-32.png",
  "/apple-touch-icon.png",
  "/icon-192.png",
  "/icon-512.png",
  "/icon-maskable-512.png",
];

interface BuiltFile {
  type: "chunk" | "asset";
  fileName: string;
  name?: string;
  isEntry?: boolean;
  imports?: string[];
  dynamicImports?: string[];
  viteMetadata?: { importedCss: Set<string> };
  source?: string | Uint8Array;
}

/**
 * What the app saves when it is installed: index.html, the scripts and styles of the `main`
 * entry and the public files above. Not the research dashboard, and not the fonts: the Chinese
 * fonts are hundreds of files, saved only as pages use them.
 */
export function shellFiles(bundle: Record<string, BuiltFile>): { version: string; precache: string[] } {
  const files = Object.values(bundle);
  const entry = files.find((file) => file.type === "chunk" && file.isEntry && file.name === "main");
  const html = bundle["index.html"];
  if (!entry || typeof html?.source !== "string") throw new Error("service worker: the build has no main entry");
  const needed = new Set<string>();
  const add = (fileName: string) => {
    const file = bundle[fileName];
    if (file?.type !== "chunk" || needed.has(fileName)) return;
    needed.add(fileName);
    file.viteMetadata?.importedCss.forEach((css) => needed.add(css));
    [...(file.imports ?? []), ...(file.dynamicImports ?? [])].forEach(add);
  };
  add(entry.fileName);
  const precache = ["/index.html", ...[...needed].sort().map((name) => `/${name}`), ...PUBLIC_SHELL];
  return { version: fingerprint(`${precache.join("\n")}\n${html.source}`), precache };
}

/** FNV-1a: names the saved shell of one build; the file names already carry content hashes. */
function fingerprint(text: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193) >>> 0;
  return hash.toString(16).padStart(8, "0");
}

/** Builds `src/pwa/sw.js` to `/sw.js` with the list of this build's files above it. */
export function serviceWorker(): Plugin {
  return {
    name: "manna-service-worker",
    apply: "build",
    enforce: "post",
    buildStart() {
      this.emitFile({ type: "chunk", id: "src/pwa/sw.js", fileName: "sw.js" });
    },
    generateBundle: {
      order: "post",
      handler(_options, bundle) {
        const worker = bundle["sw.js"];
        if (worker?.type !== "chunk") this.error("service worker: sw.js was not built");
        const shell = shellFiles(bundle as unknown as Record<string, BuiltFile>);
        worker.code = `self.__MANNA_SHELL__ = ${JSON.stringify(shell)};\n${worker.code}`;
      },
    },
  };
}
