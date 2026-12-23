import { render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { RunProgressPanel } from "../components/RunProgress";
import { notificationLine } from "../lib/notifications";
import { estimateText } from "../lib/progress";
import type { NotificationItem, RunProgress } from "../api/types";

describe("estimateText", () => {
  it("says under a minute for a short run", () => {
    expect(estimateText(45)).toBe("通常不到 1 分鐘就做好");
  });

  it("rounds a longer run to whole minutes", () => {
    expect(estimateText(170)).toBe("通常大約 3 分鐘做好");
  });

  it("rounds 130 seconds up to 3 minutes", () => {
    expect(estimateText(130)).toBe("通常大約 3 分鐘做好");
  });
});

describe("waiting for a worksheet (#547)", () => {
  const p: RunProgress = {
    steps: [
      {
        key: "bloom:remember",
        label: "記憶層次的題目",
        status: "done",
        preview: ["Who opened the stand?", "When did it rain?"],
      },
      { key: "bloom:understand", label: "理解層次的題目", status: "running" },
    ],
    current: 1,
    status: "running",
    estimate_secs: 170,
  };

  it("shows what the run has written and how long it usually takes", () => {
    render(<RunProgressPanel progress={p} onClose={vi.fn()} leaveNote />);
    const summary = screen.getByText("先看看寫好的 2 題");
    const details = summary.parentElement as HTMLElement;
    expect(within(details).getByText("Who opened the stand?")).toBeTruthy();
    expect(document.body.textContent).toContain("Who opened the stand?");
    expect(
      screen.getByText(/通常大約 3 分鐘做好。你可以先離開這一頁；做好時會跳出通知，點一下就能打開。/),
    ).toBeTruthy();
  });

  it("says nothing about waiting when there is no estimate and no leave note", () => {
    render(<RunProgressPanel progress={{ ...p, estimate_secs: undefined }} onClose={vi.fn()} />);
    expect(screen.queryByText(/會跳出通知/)).toBeNull();
  });
});

describe("notificationLine for worksheet_ready", () => {
  it("links to the worksheet, not to whichever one its conversation shows", () => {
    expect(
      notificationLine({
        id: 1,
        kind: "worksheet_ready",
        payload: { worksheet_id: 7, title: "The Umbrella Stand", prep_session_id: 3 },
        created_at: "2026-12-14T00:00:00Z",
        read_at: null,
      } as NotificationItem),
    ).toEqual({ text: "〈The Umbrella Stand〉做好了", to: "/worksheets/7" });
  });

  it("falls back to the prep session when there is no worksheet id", () => {
    expect(
      notificationLine({
        id: 2,
        kind: "worksheet_ready",
        payload: { title: "The Umbrella Stand", prep_session_id: 3 },
        created_at: "2026-12-14T00:00:00Z",
        read_at: null,
      } as NotificationItem),
    ).toEqual({ text: "〈The Umbrella Stand〉做好了", to: "/prep/3" });
  });
});
