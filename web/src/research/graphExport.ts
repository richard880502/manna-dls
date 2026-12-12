import type { Datum } from "./graphLayout2d";
import { NODE_KINDS } from "./graphModel";

/** The page's colours the graph's styles refer to, copied into a downloaded SVG. */
const CSS_VARIABLES = ["--g-paper", "--g-ink", "--g-ink-2", "--g-faint", "--g-hair", "--g-accent", "--g-mono", "--cross"];

/** The graph as a standalone SVG file: every drawn point in view at scale 1, the graph's own
 *  style rules and colours inlined, no hover or search dimming, on a white background. */
export function pictureSvg(svg: SVGSVGElement, nodes: Datum[]): { text: string; width: number; height: number } {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const node of nodes) {
    const r = NODE_KINDS[node.kind].radius * 1.3 + 4;
    x0 = Math.min(x0, (node.x ?? 0) - r - 60);
    x1 = Math.max(x1, (node.x ?? 0) + r + 60);
    y0 = Math.min(y0, (node.y ?? 0) - r - (node.kind === "teacher" ? 24 : 0));
    y1 = Math.max(y1, (node.y ?? 0) + r + 16);
  }
  const pad = 24;
  const [x, y] = [Math.floor(x0 - pad), Math.floor(y0 - pad)];
  const [width, height] = [Math.ceil(x1 - x0 + 2 * pad), Math.ceil(y1 - y0 + 2 * pad)];
  const ns = "http://www.w3.org/2000/svg";
  const clone = svg.cloneNode(true) as SVGSVGElement;
  clone.setAttribute("xmlns", ns);
  clone.setAttribute("viewBox", `${x} ${y} ${width} ${height}`);
  clone.setAttribute("width", String(width));
  clone.setAttribute("height", String(height));
  clone.setAttribute("class", "graph-svg");
  for (const name of ["style", "role", "aria-label"]) clone.removeAttribute(name);
  for (const el of clone.querySelectorAll("[tabindex]")) {
    for (const name of ["tabindex", "role", "aria-label", "aria-pressed"]) el.removeAttribute(name);
  }
  // What the PI pointed at or searched for is not part of the picture.
  for (const el of clone.querySelectorAll(".hl, .sel, .match")) el.classList.remove("hl", "sel", "match");
  clone.querySelector(":scope > g")?.removeAttribute("transform");
  const live = getComputedStyle(svg);
  const variables = CSS_VARIABLES.map((name) => `${name}: ${live.getPropertyValue(name).trim() || "#202424"};`).join(" ");
  const rules: string[] = [`svg { --k: 1; ${variables} font-family: ${live.fontFamily || "sans-serif"}; }`];
  for (const sheet of Array.from(document.styleSheets)) {
    let list: CSSRuleList;
    try {
      list = sheet.cssRules;
    } catch {
      continue;
    }
    for (const rule of Array.from(list)) {
      if (rule instanceof CSSStyleRule && /\.(graph-(svg|edge|node|shape|label|tlabel|ring)|[ke]-)/.test(rule.selectorText)) {
        rules.push(rule.cssText);
      }
    }
  }
  const title = document.createElementNS(ns, "title");
  title.textContent = "知識圖譜";
  const style = document.createElementNS(ns, "style");
  style.textContent = rules.join("\n");
  const background = document.createElementNS(ns, "rect");
  for (const [name, value] of [["x", x], ["y", y], ["width", width], ["height", height]] as const) {
    background.setAttribute(name, String(value));
  }
  background.setAttribute("fill", "#ffffff");
  clone.prepend(title, style, background);
  return { text: new XMLSerializer().serializeToString(clone), width, height };
}

/** The SVG drawn onto a canvas at twice its size (at most 8,000 px a side), as PNG bytes. */
export async function pictureToPng(text: string, width: number, height: number): Promise<Uint8Array<ArrayBuffer>> {
  const url = URL.createObjectURL(new Blob([text], { type: "image/svg+xml" }));
  try {
    const image = new Image();
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(new Error("無法把圖轉成 PNG。"));
      image.src = url;
    });
    const scale = Math.min(2, 8000 / Math.max(width, height));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const context = canvas.getContext("2d");
    if (!context) throw new Error("無法把圖轉成 PNG。");
    context.scale(scale, scale);
    context.drawImage(image, 0, 0, width, height);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("無法把圖轉成 PNG。");
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    URL.revokeObjectURL(url);
  }
}
