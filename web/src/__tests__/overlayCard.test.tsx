import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { OverlayCard } from "../components/prep/OverlayCard";
import type { WsOverlaySummary } from "../api/types";

describe("OverlayCard", () => {
  it("renders the title and one list item per count", () => {
    const summary: WsOverlaySummary = {
      base_level: "advanced",
      base_code: "C",
      title: "一般版（B 版）＝進階版（C 版）＋以下鷹架",
      counts: [
        { kind: "hint", icon: "💡", label: "提示", count: 22, text: "提示 22 則" },
        { kind: "organizer", icon: "🗂", label: "組織圖", count: 4, text: "組織圖 4 個" },
      ],
    };

    render(<OverlayCard summary={summary} />);

    expect(screen.getByText("一般版（B 版）＝進階版（C 版）＋以下鷹架")).toBeTruthy();

    const list = screen.getByRole("list");
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);

    expect(items[0]?.className).toBe("ws-added-hint");
    expect(items[0]?.textContent).toContain("提示 22 則");

    expect(items[1]?.className).toBe("ws-added-organizer");
    expect(items[1]?.textContent).toContain("組織圖 4 個");
  });

  it("shows a message and no list when counts is empty", () => {
    const summary: WsOverlaySummary = {
      base_level: "standard",
      base_code: "B",
      title: "一般版（B 版）＝進階版（C 版）＋以下鷹架",
      counts: [],
    };

    render(<OverlayCard summary={summary} />);

    expect(screen.getByText("這個版本沒有比底稿多的鷹架。")).toBeTruthy();
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("renders warnings as notes", () => {
    const summary: WsOverlaySummary = {
      base_level: "basic",
      base_code: "A",
      title: "一般版（B 版）＝進階版（C 版）＋以下鷹架",
      counts: [
        { kind: "gloss", icon: "📖", label: "詞彙", count: 5, text: "詞彙 5 則" },
      ],
      warnings: ["題號不連續", "部分題目僅存在於一版"],
    };

    render(<OverlayCard summary={summary} />);

    const notes = screen.getAllByRole("note");
    expect(notes).toHaveLength(2);
    expect(notes[0]?.textContent).toBe("注意：題號不連續");
    expect(notes[1]?.textContent).toBe("注意：部分題目僅存在於一版");
  });
});
