// Drafted with meta-models/Muse-Glimmer-1.5-30B (#687)

import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { wsBlock } from "../test/fixtures/worksheet";
import { SynonymReview } from "../components/worksheet/SynonymReview";
import { applySynonyms, resolveReview } from "../lib/worksheet/synonyms";

import type { WsSynonymReview as SynRow } from "../api/types";

const potentialRow: SynRow = {
  word: "potential",
  level: 2,
  meaning_zh: "潛在的",
  context: "She is a potential leader.",
  similar: [
    { word: "possible", meaning_zh: "可能的", level: 2, verified: true },
    { word: "probable", meaning_zh: "很可能的", level: 2, verified: true },
  ],
  opposite: [
    { word: "actual", meaning_zh: "實際的", level: 2, verified: true },
    { word: "real", meaning_zh: "真實的", level: 2, verified: true },
  ],
};

const retirementRow: SynRow = {
  word: "retirement",
  level: 2,
  meaning_zh: "退休",
  context: "After retirement, he travelled.",
  similar: [{ word: "pension", meaning_zh: "退休金", level: null, verified: false }],
  opposite: [{ word: "employment", meaning_zh: "就業", level: 2, verified: true }],
};

function makeSynBlock(rows: SynRow[] = [potentialRow, retirementRow]) {
  return wsBlock("syn", {
    title: "Part A · Similar and Opposite Words",
    word_step: "synonyms",
    enabled: false,
    items: [],
    scaffolds: [],
    synonym_review: rows,
  });
}

function renderReview(rows: SynRow[] = [potentialRow, retirementRow]) {
  const onApply = vi.fn();
  const onSkip = vi.fn();
  const user = userEvent.setup();
  render(
    <SynonymReview
      block={makeSynBlock(rows)}
      levels={["standard"]}
      locked={false}
      onApply={onApply}
      onSkip={onSkip}
    />,
  );
  return { onApply, onSkip, user };
}

describe("SynonymReview", () => {
  it("disables submit until a candidate is checked, then applies only that pick", async () => {
    const { onApply, user } = renderReview([potentialRow]);
    const submit = screen.getByRole("button", { name: "加入勾選的字" });
    expect(submit).toBeDisabled();
    expect(screen.getByRole("button", { name: "略過同反義" })).toBeEnabled();

    await user.click(screen.getByRole("checkbox", { name: /possible/i }));
    expect(submit).toBeEnabled();
    await user.click(submit);

    expect(onApply).toHaveBeenCalledTimes(1);
    expect(onApply.mock.calls[0]![0].items[0].answer).toBe("potential: possible");
  });

  it("calls onSkip without applying", async () => {
    const { onApply, onSkip, user } = renderReview();
    await user.click(screen.getByRole("button", { name: "略過同反義" }));
    expect(onSkip).toHaveBeenCalledTimes(1);
    expect(onApply).not.toHaveBeenCalled();
  });

  it("shows separate similar and opposite sections", () => {
    renderReview();
    expect(screen.getAllByText(/字典查得到/).length).toBeGreaterThan(0);
    expect(screen.getByText(/AI 建議，字典查不到/)).toBeInTheDocument();
    expect(screen.getAllByRole("textbox")).toHaveLength(4);
  });

  it("replaces the first candidate when a second candidate is checked", async () => {
    const { onApply, user } = renderReview([potentialRow]);
    const possible = screen.getByRole("checkbox", { name: /possible/i });
    const probable = screen.getByRole("checkbox", { name: /probable/i });

    await user.click(possible);
    await user.click(probable);

    expect(possible).not.toBeChecked();
    expect(probable).toBeChecked();
    await user.click(screen.getByRole("button", { name: "加入勾選的字" }));
    expect(onApply.mock.calls[0]![0].items[0].answer).toBe("potential: probable");
  });

  it("lets custom inputs replace checkbox choices for each relation", async () => {
    const { onApply, user } = renderReview([potentialRow]);
    // Render order: similar input, then opposite input, per target.
    const [similarInput, oppositeInput] = screen.getAllByRole("textbox");

    await user.click(screen.getByRole("checkbox", { name: /possible/i }));
    await user.click(screen.getByRole("checkbox", { name: /real/i }));
    await user.type(similarInput!, "likely");
    await user.type(oppositeInput!, "actual");

    expect(screen.getByRole("checkbox", { name: /possible/i })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: /real/i })).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: "加入勾選的字" }));
    expect(onApply.mock.calls[0]![0].items[0].answer).toBe("potential: likely");
  });
});

describe("applySynonyms", () => {
  it("splits 60 targets every 12 rows, keeps content and levels, and uses no blank dash", () => {
    const rows: SynRow[] = Array.from({ length: 60 }, (_, i) => ({
      word: `w${i + 1}`,
      level: 2,
      meaning_zh: `詞${i + 1}`,
      context: `Context ${i + 1}.`,
      similar: [{ word: `s${i + 1}`, meaning_zh: `同${i + 1}`, level: 2, verified: true }],
      opposite: [{ word: `o${i + 1}`, meaning_zh: `反${i + 1}`, level: 2, verified: true }],
    }));
    const picks = rows.map((row) => ({
      word: row.word,
      similar: row.similar[0]!.word,
      opposite: row.opposite[0]!.word,
    }));

    const result = applySynonyms(makeSynBlock(rows), ["standard"], picks);
    expect(result.items).toHaveLength(10);
    expect(result.scaffolds).toHaveLength(10);
    for (const item of result.items) {
      expect(item.table?.rows).toEqual(12);
      expect(item.levels).toEqual(["standard"]);
    }
    const serialized = JSON.stringify(result);
    for (const row of rows) {
      expect(serialized).toContain(row.word);
      expect(serialized).toContain(row.similar[0]!.word);
      expect(serialized).toContain(row.opposite[0]!.word);
    }
    expect(serialized).not.toContain("—");
  });

  it("drops empty picks and does not leak verified metadata", () => {
    const result = applySynonyms(
      makeSynBlock(),
      ["standard"],
      [
        { word: "potential", similar: "", opposite: "" },
        { word: "retirement", similar: "pension", opposite: "" },
      ],
    );
    const items = JSON.stringify(result.items);
    expect(items).toContain("retirement");
    expect(items).toContain("pension");
    expect(items).not.toContain("potential");
    expect(items).not.toContain("—");
    expect(result.synonym_review).toBeUndefined();
  });

  it("separates similar and opposite tables and includes a teacher key", () => {
    const result = applySynonyms(
      makeSynBlock(),
      ["standard"],
      [
        { word: "potential", similar: "possible", opposite: "actual" },
        { word: "retirement", similar: "", opposite: "employment" },
      ],
    );
    expect(result.scaffolds.map((s) => s.heading)).toEqual(["Similar words", "Opposite words"]);
    expect(result.items.map((i) => i.table?.row_labels)).toEqual([["potential"], ["potential", "retirement"]]);
    expect(result.items.map((i) => i.answer)).toEqual([
      "potential: possible",
      "potential: actual / retirement: employment",
    ]);
    expect(JSON.stringify(result)).not.toContain("pension");
  });
});

describe("resolveReview", () => {
  it("reletters visible Part titles and preserves custom titles", () => {
    const blocks = [
      wsBlock("intro", { title: "Part A · Welcome", enabled: true }),
      wsBlock("syn", {
        title: "Part B · Similar and Opposite Words",
        word_step: "synonyms",
        enabled: false,
        items: [],
        scaffolds: [],
        synonym_review: [],
      }),
      wsBlock("vocab", { title: "Part C · Vocabulary", enabled: true }),
      wsBlock("custom", { title: "My Custom Title", enabled: true }),
      wsBlock("quiz", { title: "Part D · Quiz", enabled: true }),
    ];

    const result = resolveReview(blocks, "syn", null);
    expect(result.map((b) => b.title)).toEqual([
      "Part A · Welcome",
      "Part B · Vocabulary",
      "My Custom Title",
      "Part D · Quiz",
    ]);
  });

  it("handles a null next block", () => {
    const blocks = [
      wsBlock("intro", { title: "Part A · Welcome", enabled: true }),
      wsBlock("syn", {
        title: "Part B · Similar and Opposite Words",
        word_step: "synonyms",
        enabled: false,
        items: [],
        scaffolds: [],
        synonym_review: [],
      }),
    ];
    expect(resolveReview(blocks, "syn", null).map((b) => b.title)).toEqual(["Part A · Welcome"]);
  });
});
