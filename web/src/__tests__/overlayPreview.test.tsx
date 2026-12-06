// The overlay teacher version (issue #289): in the print preview, a teacher sheet can mark what
// this version adds over another one, with a summary card, a switch that hides the marks and its
// own downloads.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { WsAudience, WsLevel, WsSheet } from "../api/types";
import { PrintPreviewDialog } from "../components/worksheet/workspace/PrintPreviewDialog";
import { wsSheet } from "../test/fixtures/worksheet";
import { mockApi, signIn, type MockCall } from "../test/mockApi";

beforeEach(() => signIn());

const sheet = (call: MockCall): WsSheet => {
  const params = new URL(call.url, "http://x").searchParams;
  const base = params.get("base") as WsLevel | null;
  return wsSheet((params.get("audience") ?? "student") as WsAudience, {
    level: (params.get("level") ?? "basic") as WsLevel,
    ...(base
      ? {
          overlay: {
            base_level: base,
            base_code: "B",
            title: "基礎版（A 版）＝一般版（B 版）＋以下鷹架",
            counts: [{ kind: "hint", icon: "💡", label: "提示", count: 1, text: "提示 1 則" }],
          },
        }
      : {}),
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
            id: "b1-i1",
            no: 1,
            answer_format: "簡答題",
            prompt: "Why did the neighbors laugh?",
            options: [],
            lines: 3,
            hint: "Look at paragraph 2.",
            ...(base ? { added: [{ part: "hint" as const, kind: "hint" as const }] } : {}),
          },
        ],
      },
    ],
  });
};

describe("the overlay teacher version in the print preview", () => {
  it("marks what this version adds over the chosen base, and the switch hides the marks", async () => {
    const api = mockApi({ "GET /api/worksheets/5/sheet": sheet });
    const user = userEvent.setup();
    render(
      <PrintPreviewDialog
        worksheetId={5}
        levels={["basic", "standard"]}
        level="basic"
        audience="teacher"
        returnFocus={() => null}
        onClose={() => {}}
      />,
    );
    await screen.findByRole("article", { name: "基礎版 教師版" });
    expect(screen.queryByRole("region", { name: "版本摘要" })).not.toBeInTheDocument();

    await user.selectOptions(screen.getByRole("combobox", { name: /疊加對照/ }), "standard");
    const card = await screen.findByRole("region", { name: "版本摘要" });
    expect(within(card).getByText("基礎版（A 版）＝一般版（B 版）＋以下鷹架")).toBeInTheDocument();
    expect(within(card).getByText(/提示 1 則/)).toBeInTheDocument();
    const last = api.callsTo("GET", "/api/worksheets/5/sheet").at(-1);
    expect(new URL(last?.url ?? "", "http://x").searchParams.get("base")).toBe("standard");
    expect(screen.getByText("💡 加上的提示")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "下載疊加版 Word" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "下載疊加版 PDF" })).toBeEnabled();

    // Off: what is left is the base version's sheet (the marked parts are hidden by CSS).
    await user.click(screen.getByRole("checkbox", { name: "顯示基礎版加上的鷹架" }));
    expect(screen.getByRole("article", { name: "基礎版 教師版" })).toHaveClass("hide-added");

    // A student sheet is never an overlay.
    await user.click(screen.getByRole("radio", { name: "學生版" }));
    await waitFor(() => expect(screen.queryByRole("combobox", { name: /疊加對照/ })).not.toBeInTheDocument());
    const student = api.callsTo("GET", "/api/worksheets/5/sheet").at(-1);
    expect(new URL(student?.url ?? "", "http://x").searchParams.get("base")).toBeNull();
  });
});
