import ts from "typescript";
import { expect, it } from "vitest";

interface Fs {
  readdirSync(dir: URL, options: { recursive: true }): string[];
  readFileSync(file: URL, encoding: "utf8"): string;
}
const fs = (await import("node:fs" as string)) as Fs;
// Keep Vite from rewriting the filesystem directory into an asset URL.
const here = import.meta.url;
const root = new URL("../", here);
const layers = new Map(["api", "lib", "context", "components", "pages"].map((name, index) => [name, index]));
const ALLOWED: readonly string[] = [
  // Transport reads the stored sign-in state. Storage is a leaf with type-only imports.
  "api/client.ts -> lib/storage.ts",
];
const BASELINE: readonly string[] = [];

function importPath(node: ts.Node): ts.Node | undefined {
  if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) return node.moduleSpecifier;
  if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword) {
    return node.arguments[0];
  }
  if (ts.isImportTypeNode(node) && ts.isLiteralTypeNode(node.argument)) return node.argument.literal;
  return undefined;
}

function callsFetch(node: ts.Node): boolean {
  if (!ts.isCallExpression(node)) return false;
  const callee = node.expression;
  return ts.isIdentifier(callee) ? callee.text === "fetch"
    : ts.isPropertyAccessExpression(callee) && callee.name.text === "fetch";
}

const sources = fs.readdirSync(root, { recursive: true })
  .filter((file) => /\.tsx?$/.test(file) && !/^(?:__tests__|test)\//.test(file));
const sourcePaths = new Set(sources);
const layerViolations = new Set<string>();
const researchImports = new Set<string>();
const fetchCallers = new Set<string>();

for (const file of sources) {
  const url = new URL(file, root);
  const source = ts.createSourceFile(file, fs.readFileSync(url, "utf8"), ts.ScriptTarget.Latest);
  const fromLayer = layers.get(file.split("/")[0] ?? "");

  function visit(node: ts.Node) {
    if (callsFetch(node)) fetchCallers.add(file);
    const specifier = importPath(node);
    if (specifier && ts.isStringLiteralLike(specifier) && /^\.\.?\//.test(specifier.text)) {
      const targetUrl = new URL(specifier.text, url);
      if (targetUrl.pathname.startsWith(root.pathname)) {
        const path = decodeURIComponent(targetUrl.pathname.slice(root.pathname.length));
        const target = [path, `${path}.ts`, `${path}.tsx`, `${path}/index.ts`, `${path}/index.tsx`]
          .find((candidate) => sourcePaths.has(candidate)) ?? path;
        const dependency = `${file} -> ${target}`;
        const toLayer = layers.get(target.split("/")[0] ?? "");
        if (fromLayer !== undefined && toLayer !== undefined && fromLayer < toLayer) {
          layerViolations.add(dependency);
        }
        if (!file.startsWith("research/") && target.startsWith("research/")) {
          researchImports.add(dependency);
        }
      }
    }
    ts.forEachChild(node, visit);
  }

  visit(source);
}

it("keeps dependencies pointed toward lower layers", () => {
  const expected = [...ALLOWED, ...BASELINE].sort();
  expect([...layerViolations].sort()).toEqual(expected);
});

it("keeps the research bundle out of the application", () => {
  expect([...researchImports].sort()).toEqual([]);
});

it("calls fetch only in the two client modules", () => {
  expect([...fetchCallers].sort()).toEqual(["api/client.ts", "research/client.ts"]);
});
