import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { sopConfig } from "../components/sop/useSop";
import { autosaveConfig } from "../lib/useAutosave";
import { adminLibraryConfig } from "../components/adminLibrary/prefill";
import { memorySuggestionsConfig } from "../components/memory/MemorySuggestions";
import { draftConfig } from "../components/objectives/ObjectiveDrafts";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { blockReviseConfig } from "../lib/blockRevise";
import { ocrConfig } from "../lib/ocr";
import { offlineConfig } from "../lib/offline";
import { prepConfig } from "../lib/prep";
import { ABOUT_SEEN_KEY } from "../lib/storage";
import { templateConfig } from "../lib/templates";
import { draftReviewConfig } from "../pages/DraftReviewPage";

const restoreConfigs = [
  adminLibraryConfig, autosaveConfig, blockReviseConfig, draftConfig, draftReviewConfig,
  memorySuggestionsConfig, ocrConfig, offlineConfig, prepConfig, sopConfig, templateConfig, worksheetConfig,
].map((config) => {
  const defaults = structuredClone(config);
  return () => Object.assign(config, defaults);
});

// A findBy query waits up to three seconds: a loaded machine runs slow tests past the one-second default.
configure({ asyncUtilTimeout: 3000 });

// jsdom does not implement scrolling.
Object.defineProperty(window, "scrollTo", { value: () => undefined, writable: true });

beforeEach(() => {
  // Pages that keep where you are in the address (the research dashboard) start from a clean one.
  window.history.replaceState(null, "", "/");
  // The quiet save waits for its timer only in tests that shorten it: otherwise a save happens
  // when a field is left, when the lesson starts or when the page is left, which tests can time.
  autosaveConfig.delayMs = 60_000;
  sopConfig.pollMs = 20;
  try {
    window.localStorage.clear();
    window.sessionStorage.clear();
    // Other tests must not meet the first-visit 「關於蔓娜」 pop-up; its own tests remove the mark.
    window.localStorage.setItem(ABOUT_SEEN_KEY, "1");
  } catch {
    // ignore
  }
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  restoreConfigs.forEach((restore) => restore());
});
