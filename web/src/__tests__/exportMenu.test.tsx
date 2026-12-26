import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { ExportMenu } from "../components/worksheet/ExportMenu";
import * as download from "../lib/download";

afterEach(() => {
  vi.restoreAllMocks();
});

function setup(props: Partial<React.ComponentProps<typeof ExportMenu>> = {}) {
  const onError = vi.fn();
  const save = vi.spyOn(download, "saveBlob").mockImplementation(() => undefined);
  render(<ExportMenu worksheetId={9} level="standard" onError={onError} {...props} />);
  return { onError, save, user: userEvent.setup() };
}

describe("worksheet export", () => {
  it("列印時附上課文 is off by default and sends with_text when ticked", async () => {
    const file = { blob: new Blob(["x"]), filename: "worksheet.pdf" };
    const single = vi.spyOn(api, "exportWorksheet").mockResolvedValue(file);
    const bundle = vi.spyOn(api, "exportWorksheetBundle").mockResolvedValue(file);
    const { user } = setup();
    await user.click(screen.getByRole("button", { name: "匯出" }));
    await user.click(screen.getByRole("checkbox", { name: "學生版 Word" }));
    expect(screen.getByRole("checkbox", { name: "列印時附上課文" })).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: "下載" }));
    expect(single).toHaveBeenCalledWith(9, { format: "docx", level: "standard", audience: "student" });
    expect(single.mock.calls[0]?.[1]).not.toHaveProperty("with_text");
    await user.click(screen.getByRole("button", { name: "匯出" }));
    await user.click(screen.getByRole("checkbox", { name: "學生版 Word" }));
    await user.click(screen.getByRole("checkbox", { name: "學生版 PDF" }));
    await user.click(screen.getByRole("checkbox", { name: "列印時附上課文" }));
    await user.click(screen.getByRole("button", { name: "下載 ZIP" }));
    expect(bundle).toHaveBeenCalledWith(9, "standard", ["student-docx", "student-pdf"], true);
  });

  it("opens the accessible chooser by keyboard and returns focus on Escape", async () => {
    const { user } = setup({ levelLabel: "基礎版" });
    const trigger = screen.getByRole("button", { name: "匯出" });
    expect(trigger).toHaveAttribute("aria-haspopup", "dialog");
    trigger.focus();
    await user.keyboard("{Enter}");
    const dialog = within(screen.getByRole("dialog", { name: "匯出：基礎版" }));
    // The four files, then 列印時附上課文 (issue #544).
    expect(within(dialog.getByRole("group", { name: "要匯出的項目" })).getAllByRole("checkbox")).toHaveLength(4);
    expect(dialog.getByRole("checkbox", { name: "列印時附上課文" })).not.toBeChecked();
    expect(dialog.getByRole("button", { name: "下載" })).toBeDisabled();
    expect(dialog.getByRole("checkbox", { name: "學生版 Word" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("exports one worksheet file in the selected format and audience", async () => {
    const file = { blob: new Blob(["x"]), filename: "worksheet.pdf" };
    const single = vi.spyOn(api, "exportWorksheet").mockResolvedValue(file);
    const { user, save } = setup({ level: "advanced" });
    await user.click(screen.getByRole("button", { name: "匯出" }));
    await user.click(screen.getByRole("checkbox", { name: "教師版 PDF" }));
    await user.click(screen.getByRole("button", { name: "下載" }));
    expect(single).toHaveBeenCalledWith(9, { format: "pdf", audience: "teacher", level: "advanced" });
    expect(save).toHaveBeenCalledWith(file.blob, file.filename);
  });

  it("downloads selected versions and an available activity together exactly once", async () => {
    const file = { blob: new Blob(["x"]), filename: "worksheet.zip" };
    const bundle = vi.spyOn(api, "exportWorksheetBundle").mockResolvedValue(file);
    const options = vi.spyOn(api, "worksheetExportOptions").mockResolvedValue({ activity: true });
    const beforeExport = vi.fn().mockResolvedValue(null);
    const { user, save } = setup({ hasPrepSession: true, beforeExport });
    await user.click(screen.getByRole("button", { name: "匯出" }));
    await user.click(await screen.findByRole("checkbox", { name: "課堂活動 Word" }));
    await user.click(screen.getByRole("checkbox", { name: "學生版 Word" }));
    await user.click(screen.getByRole("checkbox", { name: "教師版 PDF" }));
    await user.click(screen.getByRole("button", { name: "下載 ZIP" }));
    expect(options).toHaveBeenCalledWith(9);
    expect(beforeExport).toHaveBeenCalledTimes(1);
    expect(bundle).toHaveBeenCalledExactlyOnceWith(9, "standard", ["activity", "student-docx", "teacher-pdf"], false);
    expect(save).toHaveBeenCalledExactlyOnceWith(file.blob, file.filename);
  });

  it("tells how many suggestions 一般版 is exported without, and never blocks", async () => {
    const single = vi.spyOn(api, "exportWorksheet").mockResolvedValue({ blob: new Blob(["x"]), filename: "w.docx" });
    const onTakeAll = vi.fn();
    const suggestions = { waiting: 3, disabled: false, onTakeAll };
    const { user } = setup({ suggestions });
    await user.click(screen.getByRole("button", { name: "匯出" }));
    expect(screen.getByText(/一般版還有 3 個建議沒有加入，匯出的檔案不會有這些內容。/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "全部加入" }));
    expect(onTakeAll).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("checkbox", { name: "學生版 Word" })).toHaveFocus();
    await user.click(screen.getByRole("checkbox", { name: "學生版 Word" }));
    await user.click(screen.getByRole("button", { name: "下載" }));
    expect(single).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["another version", { level: "basic" as const, suggestions: { waiting: 3, disabled: false, onTakeAll: vi.fn() } }],
    ["nothing waiting", { suggestions: { waiting: 0, disabled: false, onTakeAll: vi.fn() } }],
  ])("has no note for %s", async (_name, props) => {
    const { user } = setup(props);
    await user.click(screen.getByRole("button", { name: "匯出" }));
    expect(screen.queryByText(/個建議沒有加入/)).not.toBeInTheDocument();
  });

  it("waits for edits to save before downloading", async () => {
    const beforeExport = vi.fn().mockResolvedValue("還沒存好");
    const single = vi.spyOn(api, "exportWorksheet");
    const { user, onError } = setup({ beforeExport });
    await user.click(screen.getByRole("button", { name: "匯出" }));
    await user.click(screen.getByRole("checkbox", { name: "學生版 Word" }));
    await user.click(screen.getByRole("button", { name: "下載" }));
    expect(onError).toHaveBeenCalledWith("沒有匯出：還沒存好");
    expect(single).not.toHaveBeenCalled();
  });
});
