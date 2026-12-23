// What the printed sheet says, the way the exports print it (api/src/worksheet/export.rs): the
// objectives under 「Today I can …」 without their own "I can", the choices lettered (A)–(D) once,
// and a 選擇題 answer key with the letter of its choice. The individual choice cases are in
// worksheetRules.test.ts.
import { wsSheet } from "../test/fixtures/worksheet";
import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { WsSheet } from "../api/types";
import { SheetPreview } from "../components/prep/SheetPreview";
import { printedObjective } from "../lib/objectives";

const NO_PICTURES = { worksheetId: 1, load: () => Promise.reject(new Error("no pictures")) };

describe("printedObjective", () => {
  it.each([
    ["I can identify the key elements of the story.", "identify the key elements of the story."],
    ["i CAN predict the main idea.", "predict the main idea."],
    ["I can: explain why.", "explain why."],
    ["I can : explain why.", "explain why."],
    ["I can:explain why.", "explain why."],
    ["  I   can   compare two texts.", "compare two texts."],
    ["I can：說明原因", "說明原因"],
    // Not "I can" + something to print: unchanged.
    ["Identify the key elements.", "Identify the key elements."],
    ["I can't stop reading.", "I can't stop reading."],
    ["I cannot wait.", "I cannot wait."],
    ["I canvas the room.", "I canvas the room."],
    ["I can", "I can"],
    ["I can:", "I can:"],
    ["I can  ", "I can  "],
    ["We can compare.", "We can compare."],
    ["", ""],
  ])("%j prints as %j", (line, printed) => {
    expect(printedObjective(line)).toBe(printed);
  });
});

describe("the prep preview prints the sheet as the exports do", () => {
  const sheet = (audience: "student" | "teacher"): WsSheet => wsSheet(audience, {
    title: "Narrative Writing",
    level: "standard",
    version_code: null,
    objectives: ["I can identify the key elements of the story.", "I can predict the main idea of a paragraph."],
    blocks: [
      {
        id: "b1",
        kind: "activity",
        label: "A",
        title: "Find the Facts",
        instructions: "",
        steps: [],
        steps_lead: "",
        vocabulary: [],
        supports: [],
        items: [
          {
            id: "i-1", no: 1,
            answer_format: "選擇題",
            prompt: "Where did the story begin?",
            options: ["A. Paris", "London", "Rome", "Tokyo"],
            lines: 0,
            ...(audience === "teacher" ? { answer: "London", evidence: "" } : {}),
          },
        ],
      },
    ],
  });

  it("drops the objectives' own I can and letters the choices once", () => {
    render(<SheetPreview sheet={sheet("student")} pictures={NO_PICTURES} />);
    const goals = screen.getByRole("region", { name: "學習目標" });
    expect(within(goals).getByRole("heading", { name: "Today I can …" })).toBeInTheDocument();
    expect(within(goals).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
      "identify the key elements of the story.",
      "predict the main idea of a paragraph.",
    ]);
    const block = screen.getByRole("region", { name: "區塊 A 活動" });
    for (const choice of ["(A) Paris", "(B) London", "(C) Rome", "(D) Tokyo"])
      expect(within(block).getByText(choice)).toBeInTheDocument();
    expect(block.textContent).not.toContain("(A) A. Paris");
    expect(block.textContent).not.toContain("參考答案");
  });

  it("names the letter of a choice answer in the teacher version", () => {
    render(<SheetPreview sheet={sheet("teacher")} pictures={NO_PICTURES} />);
    const block = screen.getByRole("region", { name: "區塊 A 活動" });
    expect(within(block).getByText("(B) London", { selector: ".ws-answer-row span" })).toBeInTheDocument();
  });

  it("prints the word table once after the last block when the sheet carries end_words", () => {
    const base = sheet("student");
    render(
      <SheetPreview
        sheet={{ ...base, end_words: [{ word: "umbrella", level: 2, definition: "雨傘" }] }}
        pictures={NO_PICTURES}
      />,
    );
    const block = screen.getByRole("region", { name: "區塊 A 活動" });
    expect(within(block).queryByRole("table")).toBeNull();
    const end = screen.getByRole("region", { name: "字詞表（學習單最後）" });
    expect(within(end).getByRole("cell", { name: "雨傘" })).toBeInTheDocument();
    // After the last block in the page.
    expect(block.compareDocumentPosition(end) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("does not write a block's letter twice", () => {
    const base = sheet("student");
    const first = base.blocks[0]!;
    const view = (title: string) => {
      const { unmount } = render(
        <SheetPreview sheet={{ ...base, blocks: [{ ...first, label: "A", title }] }} pictures={NO_PICTURES} />,
      );
      const text = screen.getByRole("region", { name: /^區塊 A/ }).querySelector("h3")!.textContent;
      unmount();
      return text;
    };
    expect(view("Part A · Read the Sentences")).toBe("Part A · Read the Sentences");
    expect(view("Read the Sentences")).toBe("A.Read the Sentences");
  });

  it("shows the rule of a 句型學習單 last and says it is a page of its own", () => {
    const base = sheet("student");
    const rule = { ...base.blocks[0]!, id: "ps-rule", label: "", title: "The Rule", items: [] };
    render(
      <SheetPreview
        sheet={{ ...base, last_page: rule, end_words: [{ word: "umbrella", level: 2, definition: "雨傘" }] }}
        pictures={NO_PICTURES}
      />,
    );
    const last = screen.getByRole("region", { name: "區塊 The Rule" });
    const words = screen.getByRole("region", { name: "字詞表（學習單最後）" });
    expect(words.compareDocumentPosition(last) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.getByText("印出來時，下面自成一頁，放在最後")).toBeInTheDocument();
  });

  it("prints Follow the steps below. above the numbered steps", () => {
    const base = sheet("student");
    const block = {
      ...base.blocks[0]!,
      instructions: "The first three stanzas show the speaker examining two roads.",
      steps: ["Underline the clues.", "Work with a partner."],
      steps_lead: "Follow the steps below.",
    };
    render(<SheetPreview sheet={{ ...base, blocks: [block] }} pictures={NO_PICTURES} />);
    const region = screen.getByRole("region", { name: "區塊 A 活動" });
    const lead = within(region).getByText("Follow the steps below.");
    expect(lead.nextElementSibling?.tagName).toBe("OL");
  });
});
