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
  "api/http.ts -> lib/storage.ts",
];
const BASELINE: readonly string[] = [];
// Hand-written `let alive` / `let cancelled` loader flags per file. Simple loaders move to
// lib/useLoad; the rest stay here. The counts only go down (#397).
const LOADER_BASELINE: Record<string, number> = {
  "components/admin/AiDailyLimit.tsx": 1,
  "components/admin/AiModelSettings.tsx": 1,
  "components/admin/CoreExamplesAdmin.tsx": 1,
  "components/admin/MemorySettings.tsx": 1,
  "components/admin/PromptsEditor.tsx": 1,
  "components/avatar/Avatar.tsx": 1,
  "components/community/MineTab.tsx": 2,
  "components/community/OwnPicker.tsx": 1,
  "components/community/Preview.tsx": 1,
  "components/community/ResourceDetail.tsx": 1,
  "components/community/ResourceRelations.tsx": 1,
  "components/community/useCommunityList.ts": 1,
  "components/community/useResourceList.ts": 1,
  "components/core/CoreChanges.tsx": 1,
  "components/core/CoreRevision.tsx": 1,
  "components/core/RevisionEntry.tsx": 1,
  "components/home/SetupChecklist.tsx": 1,
  "components/home/StepwiseDialog.tsx": 1,
  "components/library/useBrowse.ts": 1,
  "components/material/LongMaterial.tsx": 1,
  "components/material/MaterialContent.tsx": 2,
  "components/material/MaterialLibrary.tsx": 1,
  "components/material/useAnnotations.ts": 1,
  "components/memory/MemorySuggestions.tsx": 1,
  "components/prefs/useHabits.ts": 1,
  "components/prefs/usePreferenceQuestions.ts": 1,
  "components/prep/ContextChips.tsx": 1,
  "components/record/ResumeRun.tsx": 1,
  "components/settings/KeywordsEditor.tsx": 1,
  "components/sop/useSop.ts": 1,
  "components/start/useGuidedDraft.ts": 1,
  "components/template/TemplateSelect.tsx": 1,
  "components/unit/UnitIdeas.tsx": 1,
  "components/worksheet/BlockHistory.tsx": 1,
  "components/worksheet/TemplateOption.tsx": 1,
  "components/worksheet/VersionHistory.tsx": 2,
  "components/worksheet/VocabCheckPanel.tsx": 1,
  "components/worksheet/workspace/PrintPreviewDialog.tsx": 1,
  "context/AppContext.tsx": 4,
  "lib/usePrepSession.ts": 1,
  "pages/ClassPage.tsx": 1,
  "pages/CorePage.tsx": 1,
  "pages/CreatePage.tsx": 3,
  "pages/LessonPage.tsx": 3,
  "pages/PrepListPage.tsx": 1,
  "pages/RemotePage.tsx": 1,
  "pages/RunReviewPage.tsx": 1,
  "pages/SettingsPage.tsx": 1,
  "pages/TemplatePage.tsx": 1,
  "pages/TemplatesPage.tsx": 1,
  "pages/WorksheetOpenPage.tsx": 1,
};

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
const loaderFlags = new Map<string, number>();
const researchImports = new Set<string>();
const fetchCallers = new Set<string>();

for (const file of sources) {
  const url = new URL(file, root);
  const text = fs.readFileSync(url, "utf8");
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest);
  if (!file.startsWith("research/")) {
    loaderFlags.set(file, text.match(/\blet (?:alive|cancelled)\b/g)?.length ?? 0);
  }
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
  expect([...fetchCallers].sort()).toEqual(["api/http.ts", "research/client.ts"]);
});

it("only lowers the hand-written loader baseline", () => {
  const problems: string[] = [];
  for (const [file, count] of loaderFlags) {
    const baseline = LOADER_BASELINE[file] ?? 0;
    if (count > baseline) {
      problems.push(`${file}: ${count} let alive/cancelled flags, baseline ${baseline}; use lib/useLoad`);
    } else if (file in LOADER_BASELINE && count === 0) {
      problems.push(`${file}: no let alive/cancelled flags left; remove it from LOADER_BASELINE`);
    } else if (count < baseline) {
      problems.push(`${file}: ${count} let alive/cancelled flags; lower LOADER_BASELINE from ${baseline} to ${count}`);
    }
  }
  for (const file of Object.keys(LOADER_BASELINE)) {
    if (!loaderFlags.has(file)) problems.push(`${file}: not a source file; remove it from LOADER_BASELINE`);
  }
  expect(problems).toEqual([]);
});
