import { render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import type { Growth } from "../api/types";
import { GrowthSummary } from "../components/core/GrowthSummary";

function growth(overrides: Partial<Growth> = {}): Growth {
  return {
    unit_id: 4,
    unit_title: "海洋塑膠",
    version_id: 9,
    completed_at: "2026-12-02T03:00:00Z",
    headline: "原來學生在名詞片語和子句之間會卡住",
    headline_written: true,
    question_id: "Q5",
    prompt: "學生可能怎麼想或誤解？",
    before: "學生不太清楚 because 和 because of 的差別。",
    after: [
      { text: "學生不太清楚 because 和 because of 的差別", kind: "same" },
      { text: "，常把 because of 接完整子句", kind: "added" },
      { text: "。", kind: "same" },
    ],
    link: null,
    other_changes: 2,
    ...overrides,
  };
}

function view(g: Growth) {
  return render(
    <MemoryRouter>
      <GrowthSummary growth={g} />
    </MemoryRouter>,
  );
}

describe("GrowthSummary", () => {
  it("shows the label, the teacher's sentence in quotes, both columns and the way to other changes", () => {
    view(growth());
    expect(screen.getByText("你多想到了這些・海洋塑膠")).toBeInTheDocument();
    expect(screen.getByText("「原來學生在名詞片語和子句之間會卡住」")).toBeInTheDocument();
    expect(screen.getByText("教之前")).toBeInTheDocument();
    expect(screen.getByText("下次再教・紫色是新增的")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "看其他改動 →" })).toHaveAttribute("href", "/units/4/core?changes=1&from=home");
  });

  it("marks only the added text", () => {
    const { container } = view(growth());
    const marks = [...container.querySelectorAll("mark.diff-added")].map((m) => m.textContent);
    expect(marks).toEqual(["，常把 because of 接完整子句"]);
  });

  it("shows the lesson line only when a bookmark was ticked", () => {
    view(growth());
    expect(screen.queryByText(/課堂紀錄/)).not.toBeInTheDocument();
    expect(screen.queryByText(/回到當時課堂/)).not.toBeInTheDocument();
  });

  it("links back to the run when the teacher ticked a bookmark", () => {
    view(growth({ link: { run_id: 31, event_id: 77, run_date: "2026-11-25T02:00:00Z" } }));
    expect(screen.getByText(/⚠️ 課堂紀錄 11\/25/)).toBeInTheDocument();
    expect(screen.getByText("這個想法來自你上課時的標記")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "回到當時課堂 →" })).toHaveAttribute("href", "/runs/31/review");
  });

  it("uses the question prompt as the title when no sentence was written, and never claims progress", () => {
    const { container } = view(growth({ headline: "學生可能怎麼想或誤解？", headline_written: false }));
    expect(screen.getByText("「學生可能怎麼想或誤解？」")).toBeInTheDocument();
    const text = container.textContent ?? "";
    expect(text).not.toMatch(/進步/);
    expect(text).not.toMatch(/%|％/);
    expect(text).not.toMatch(/分數|score/i);
  });
});
