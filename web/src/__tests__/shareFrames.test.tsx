// A frame for sharing aloud (#687): its lines stay apart in the preview, and the editor says when
// it has room for another number of words than the question asks for.
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import type { WsItem, WsItemTier } from "../api/types";
import { SheetPreview } from "../components/prep/SheetPreview";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { shareCountNote } from "../lib/worksheet";
import { autosaveConfig } from "../lib/useAutosave";
import { editorBlock, editorItem, editorState, worksheetContent, wsSheet } from "../test/fixtures/worksheet";
import { settleWorksheet, worksheetServer } from "../test/fixtures/worksheetServer";
import { renderApp, signIn } from "../test/mockApi";

// node:fs, typed for the call made here (the web package has no Node types).
const fs = (await import("node:fs" as string)) as { readFileSync(file: URL, encoding: "utf8"): string };

beforeEach(() => {
  signIn();
  autosaveConfig.delayMs = 20;
  worksheetConfig.pollMs = 20;
});

const TASK = "Choose two words. Tell your partner what each word means.";
const FRAME = [
  "Hi, ______. I'd like to share two words with you.",
  "My first word is ______. It means ______.",
  "My second word is ______. It means ______.",
  "Thank you for listening.",
  "Now it's your turn. What are your two words?",
  "Partner: Thank you for sharing. My first word is ______.",
].join("\n");
/** What a worksheet saved before has. */
const OLD_FRAME = "My word is ______. It means ______. My sentence is ______.";

const worksheet = (extra: Partial<WsItem>) =>
  editorState(worksheetContent(
    [editorBlock("b1", "Share", [editorItem("q1", TASK, extra)])],
    extra.tiers ? { levels: ["basic", "standard", "advanced"], differentiated_from: 1 } : { levels: ["standard"] },
  ));

it("the preview keeps the lines of a frame and of a version's Share", () => {
  const item = { id: "q1", no: 1, answer_format: "簡答題", prompt: TASK, options: [], lines: 0, frame: FRAME, share: FRAME };
  const block = { id: "b1", kind: "activity", label: "A", title: "Share", instructions: "", steps: [], steps_lead: "", vocabulary: [], supports: [], items: [item] };
  render(<SheetPreview sheet={wsSheet("student", { blocks: [block] } as never)} pictures={{ worksheetId: 5, load: () => Promise.reject() }} />);
  for (const name of ["Sentence frame 1", "Share 1"]) {
    const printed = screen.getByLabelText(name);
    expect(printed.textContent).toContain(FRAME);
    expect(printed).toHaveClass("ws-frame-print");
  }
  // jsdom applies no CSS: without this rule the browser would join the lines.
  // Through a variable: Vite rewrites `new URL("…", import.meta.url)` into an asset URL.
  const file = "../styles/worksheet.css";
  const css = fs.readFileSync(new URL(file, import.meta.url), "utf8");
  expect(css).toMatch(/\.ws-frame-print \{\s*white-space: pre-line;\s*\}/);
});

it("says so when the question asks for another number than the frame has room for", async () => {
  const srv = worksheetServer(worksheet({ frame: FRAME }));
  const user = userEvent.setup();
  renderApp("/worksheets/5");
  const task = await screen.findByRole("textbox", { name: "題目 1" });
  const question = within(task.closest("li") as HTMLElement);
  expect(question.getByRole("textbox", { name: "句型框架 1" })).toHaveValue(FRAME);
  expect(question.queryByText(/題目要分享/)).toBeNull();
  await user.clear(task);
  await user.type(task, "Choose three words. Tell your partner what each word means.");
  expect(question.getByText("題目要分享 3 個，句型只有 2 個，請檢查。")).toBeInTheDocument();
  // It is a note only: the change is saved, and the frame stays the teacher's.
  await settleWorksheet();
  const saved = srv.now().content.blocks[0]?.items[0];
  expect(saved?.prompt).toMatch(/^Choose three words/);
  expect(saved?.frame).toBe(FRAME);
});

it("checks a version's Share against the question that version prints", async () => {
  const tier = (level: "basic" | "advanced", prompt: string): WsItemTier => ({
    level, prompt, share: FRAME, support_kind: "none", model_sentence: "", support: [], word_bank: [], answer: "", scoring: "",
  });
  worksheetServer(worksheet({
    frame: "",
    levels: ["basic", "standard", "advanced"],
    tiers: [tier("basic", "Choose one word. Tell your partner what it means."), tier("advanced", "")],
  }));
  const user = userEvent.setup();
  renderApp("/worksheets/5");
  const tabs = within(await screen.findByRole("tablist", { name: "版本" }));
  await user.click(tabs.getByRole("tab", { name: /^基礎版/ }));
  expect(screen.getByText("題目要分享 1 個，句型有 2 個，請檢查。")).toBeInTheDocument();
  await user.click(tabs.getByRole("tab", { name: /^進階版/ }));
  expect(screen.getByRole("textbox", { name: "怎麼分享 1" })).toHaveValue(FRAME);
  expect(screen.queryByText(/題目要分享/)).toBeNull();
});

it("has no note for an empty frame, and one for a worksheet saved before", () => {
  expect(shareCountNote(TASK, " ")).toBeNull();
  expect(shareCountNote(TASK, OLD_FRAME)).toBe("題目要分享 2 個，句型只有 1 個，請檢查。");
});
