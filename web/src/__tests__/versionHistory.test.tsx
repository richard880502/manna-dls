// 版本紀錄：列出整份學習單的每一版、預覽任一版、還原成那一版（寫成新的一版）。
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WsSheet, WsVersionRow } from "../api/types";
import { groupVersions, sheetChanges } from "../components/worksheet/VersionHistory";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { prepConfig } from "../lib/prep";
import {
  VERSIONED_PREP_SESSION_API as S7,
  VERSIONED_PREP_PROMPT as PROMPT,
  VERSIONED_PREP_WORKSHEET_API as WS,
  versionedPrepChatTurn as chatTurn,
  versionedPrepRoutes,
  versionedPrepSession as session,
} from "../test/fixtures/prep";
import { versionedPrepSheet as sheet, versionedPrepWorksheet as worksheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";
import { openBarPopover } from "../test/menus";

const MODE_KEY = "manna.prepSheetMode";

beforeEach(() => {
  signIn();
  window.localStorage.removeItem(MODE_KEY);
  prepConfig.pollMs = 20;
  worksheetConfig.pollMs = 20;
});
afterEach(() => {
  window.localStorage.removeItem(MODE_KEY);
  vi.unstubAllGlobals();
});

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  ...versionedPrepRoutes(),
  ...extra,
});


const ROWS: WsVersionRow[] = [
  { version_no: 4, cause: "edit", source: { cause: "edit" }, snapshot: null, empty: false, created_at: "2026-11-25T09:30:00Z" },
  { version_no: 3, cause: "generate", source: { cause: "generate" }, snapshot: null, empty: false, created_at: "2026-11-25T09:00:00Z" },
  { version_no: 2, cause: "edit", source: { cause: "edit" }, snapshot: null, empty: true, created_at: "2026-11-25T08:30:00Z" },
  { version_no: 1, cause: "created", source: null, snapshot: null, empty: true, created_at: "2026-11-25T08:00:00Z" },
];

const versionSheet = (no: number): WsSheet => {
  const s = sheet("student");
  return { ...s, title: `第${no}版的標題` };
};

const versionRoutes = (extra: Record<string, unknown> = {}) =>
  routes({
    [`GET ${WS}/versions`]: ROWS,
    [`GET ${WS}/versions/4/sheet`]: versionSheet(4),
    [`GET ${WS}/versions/3/sheet`]: versionSheet(3),
    [`GET ${WS}/versions/2/sheet`]: versionSheet(2),
    [`GET ${WS}/versions/1/sheet`]: versionSheet(1),
    [`GET ${WS}`]: worksheet(PROMPT, 4),
    ...extra,
  });

/** 版本紀錄 is in the toolbar's 「第 N 版 ▾」 menu. */
const versionMenu = async (user: ReturnType<typeof userEvent.setup>) => {
  await screen.findByRole("button", { name: /^版本：第 \d+ 版$/ });
  return openBarPopover(user, /^版本：第 \d+ 版$/);
};

const openDialog = async (user: ReturnType<typeof userEvent.setup>) => {
  const menu = await versionMenu(user);
  await user.click(menu.getByRole("button", { name: "版本紀錄" }));
  return screen.findByRole("dialog", { name: "版本紀錄" });
};

describe("版本紀錄", () => {
  it("names the current version from the 「第 N 版」 menu, says so, and gives focus back to the menu", async () => {
    const api = mockApi(
      versionRoutes({
        [`POST ${WS}/snapshots`]: { id: 5, version_no: 4, name: "上課用定稿", created_at: "2026-11-26T08:00:00Z" },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    const menu = await versionMenu(user);
    await user.click(menu.getByRole("button", { name: "為這一版命名…" }));
    const dialog = await screen.findByRole("dialog", { name: "為這一版命名" });
    await user.type(within(dialog).getByRole("textbox", { name: "名稱（選填）" }), "上課用定稿");
    await user.click(within(dialog).getByRole("button", { name: "儲存名稱" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    // Nothing was pending: the name goes on the version the page shows.
    expect(api.lastBody("POST", `${WS}/snapshots`)).toEqual({ name: "上課用定稿", base_version_no: 4 });
    expect(screen.getByText(/^已把第 4 版命名為「上課用定稿」/)).toHaveAttribute("role", "status");
    await waitFor(() => expect(screen.getByRole("button", { name: "版本：第 4 版" })).toHaveFocus());
  });

  it("lists every version newest first with what made it, and previews the selected one", async () => {
    const api = mockApi(versionRoutes());
    const user = userEvent.setup();
    renderApp("/prep/7");
    const dialog = await openDialog(user);
    const list = await within(dialog).findByRole("list", { name: "學習單的版本" });
    const items = within(list).getAllByRole("listitem");
    // The empty first version (only learning objectives) is not listed at all.
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveTextContent("第 4 版：手動編輯");
    expect(items[0]).toHaveTextContent("目前");
    expect(items[1]).toHaveTextContent("第 3 版：Manna 產生");
    expect(items[2]).toHaveTextContent("第 2 版：手動編輯");
    // The dialog opens on the current version: it is selected, and cannot be restored.
    expect(within(list).getByRole("button", { name: /第 4 版/ })).toHaveAttribute("aria-current", "true");
    expect(within(dialog).getByRole("button", { name: "還原成這一版" })).toBeDisabled();
    await waitFor(() => expect(api.callsTo("GET", `${WS}/versions/4/sheet`)).toHaveLength(1));
    expect(await within(dialog).findByRole("article", { name: /學生版/ })).toBeInTheDocument();
    await user.click(within(list).getByRole("button", { name: /第 2 版/ }));
    await waitFor(() => expect(api.callsTo("GET", `${WS}/versions/2/sheet`)).toHaveLength(1));
    expect(new URL(api.callsTo("GET", `${WS}/versions/2/sheet`)[0]!.url, "http://x").searchParams.get("audience")).toBe(
      "student",
    );
    // What the picked version changed against the current one is spelled out (#597).
    expect(await within(dialog).findByText(/^和目前的第 \d+ 版/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("radio", { name: "教師版" }));
    await waitFor(() => expect(api.callsTo("GET", `${WS}/versions/2/sheet`)).toHaveLength(2));
    // An empty version (only learning objectives) cannot be restored either.
    expect(within(dialog).getByRole("button", { name: "還原成這一版" })).toBeDisabled();
    expect(within(dialog).getByText("這一版沒有任何區塊，不能還原。")).toBeInTheDocument();
    // The current version cannot be restored.
    await user.click(within(list).getByRole("button", { name: /第 4 版/ }));
    expect(within(dialog).getByRole("button", { name: "還原成這一版" })).toBeDisabled();
  });

  it("asks first (the safe choice has focus), then restores and shows the new version", async () => {
    let restored = false;
    const api = mockApi(
      versionRoutes({
        [`GET ${WS}`]: () => (restored ? worksheet("Back to the old one", 5) : worksheet(PROMPT, 4)),
        [`POST ${WS}/versions/3/restore`]: () => {
          restored = true;
          return { version_no: 5, from_version_no: 3, worksheet: worksheet("Back to the old one", 5) };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    const dialog = await openDialog(user);
    // The dialog opens on the current version, so pick the version to restore first.
    const list = await within(dialog).findByRole("list", { name: "學習單的版本" });
    await user.click(within(list).getByRole("button", { name: /第 3 版/ }));
    await user.click(await within(dialog).findByRole("button", { name: "還原成這一版" }));
    const safe = within(dialog).getByRole("button", { name: "不要還原" });
    await waitFor(() => expect(safe).toHaveFocus());
    expect(api.callsTo("POST", `${WS}/versions/3/restore`)).toHaveLength(0);
    // 不要還原 goes back without calling the server.
    await user.click(safe);
    expect(api.callsTo("POST", `${WS}/versions/3/restore`)).toHaveLength(0);

    await user.click(within(dialog).getByRole("button", { name: "還原成這一版" }));
    await user.click(within(dialog).getByRole("button", { name: "還原" }));
    await waitFor(() => expect(api.callsTo("POST", `${WS}/versions/3/restore`)).toHaveLength(1));
    expect(api.lastBody("POST", `${WS}/versions/3/restore`)).toEqual({ base_version_no: 4 });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "版本紀錄" })).not.toBeInTheDocument());
    // The editor beside the conversation shows the restored version.
    expect(await screen.findByDisplayValue("Back to the old one")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "版本：第 5 版" })).toBeInTheDocument();
  });

  it("shows the reason of a 409 inside the dialog and keeps it open", async () => {
    const WHY = "備課對話正在修改這份學習單，等這一輪結束後再還原。";
    mockApi(
      versionRoutes({
        [`POST ${WS}/versions/3/restore`]: respond(409, { error: { code: "conflict", message: WHY } }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    const dialog = await openDialog(user);
    const list = await within(dialog).findByRole("list", { name: "學習單的版本" });
    await user.click(within(list).getByRole("button", { name: /第 3 版/ }));
    await user.click(await within(dialog).findByRole("button", { name: "還原成這一版" }));
    await user.click(within(dialog).getByRole("button", { name: "還原" }));
    expect(await within(dialog).findByText(WHY)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "版本紀錄" })).toBeInTheDocument();
  });

  it("is disabled with a reason while a chat turn runs", async () => {
    const api = mockApi(versionRoutes({ [`GET ${S7}`]: session([chatTurn("running")]) }));
    const user = userEvent.setup();
    renderApp("/prep/7");
    const menu = await versionMenu(user);
    const button = menu.getByRole("button", { name: "版本紀錄" });
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveAccessibleDescription(/備課對話正在處理/);
    expect(menu.getByRole("button", { name: "為這一版命名…" })).toHaveAttribute("aria-disabled", "true");
    await user.click(button);
    expect(screen.queryByRole("dialog", { name: "版本紀錄" })).not.toBeInTheDocument();
    expect(api.callsTo("GET", `${WS}/versions`)).toHaveLength(0);
  });

  it("in the editor: saves pending edits first, then shows the restored version", async () => {
    window.localStorage.setItem(MODE_KEY, "edit");
    const api = mockApi(
      versionRoutes({
        [`POST ${WS}/versions/3/restore`]: { version_no: 5, from_version_no: 3, worksheet: worksheet("Back to the old one", 5) },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    fireEvent.change(await screen.findByRole("textbox", { name: "題目 1" }), { target: { value: "Typed, not saved yet" } });
    expect(api.callsTo("PUT", WS)).toHaveLength(0);
    const dialog = await openDialog(user);
    // The pending edit became a version before the list was read.
    const order = api.calls.map((c) => `${c.method} ${c.path}`);
    expect(order.indexOf(`PUT ${WS}`)).toBeGreaterThan(-1);
    expect(order.indexOf(`PUT ${WS}`)).toBeLessThan(order.indexOf(`GET ${WS}/versions`));
    const list = await within(dialog).findByRole("list", { name: "學習單的版本" });
    await user.click(within(list).getByRole("button", { name: /第 3 版/ }));
    await user.click(await within(dialog).findByRole("button", { name: "還原成這一版" }));
    await user.click(within(dialog).getByRole("button", { name: "還原" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "題目 1" })).toHaveValue("Back to the old one"));
  });

  it("describes what an older version changed against the current one", () => {
    const base = sheet("student");
    const c = base.blocks[0]!;
    const d = { ...c, id: "b3", label: "D", title: "Paragraph 2" };
    const wrap = { ...c, id: "b4", label: "", title: "Wrap-up" };
    const older: WsSheet = { ...base, blocks: [c, d] };
    const current: WsSheet = {
      ...base,
      blocks: [{ ...c, items: c.items.map((it, j) => (j === 0 ? { ...it, prompt: "Changed." } : it)) }, wrap],
    };
    expect(sheetChanges(older, current, 4)).toBe(
      "和目前的第 4 版比：C 區改了第 1 題；目前版本沒有 D 區；目前版本多了「Wrap-up」。",
    );
    expect(sheetChanges(older, older, 4)).toBeNull();
    // Only the instructions differ: said as such, with no question numbers.
    const reworded: WsSheet = { ...base, blocks: [{ ...c, title: "Paragraph one" }, d] };
    expect(sheetChanges(older, reworded, 4)).toBe("和目前的第 4 版比：C 區的說明或步驟不同。");
    // The rule's own last page (句型學習單) counts too.
    const rule = { ...c, id: "ps-rule", label: "", title: "The Rule", items: [] };
    const withRule: WsSheet = { ...older, last_page: rule };
    const newRule: WsSheet = { ...older, last_page: { ...rule, instructions: "Read the rule twice." } };
    expect(sheetChanges(withRule, newRule, 4)).toBe("和目前的第 4 版比：「The Rule」的說明或步驟不同。");
  });

  it("folds consecutive small automatic changes into one group", () => {
    const rows: WsVersionRow[] = [
      { version_no: 5, cause: "edit", source: null, snapshot: null, empty: false, created_at: "2026-11-25T10:00:00Z" },
      { version_no: 4, cause: "edit", source: null, snapshot: null, empty: false, created_at: "2026-11-25T09:30:00Z" },
      { version_no: 3, cause: "vocabulary", source: null, snapshot: null, empty: false, created_at: "2026-11-25T09:00:00Z" },
      { version_no: 2, cause: "generate", source: null, snapshot: null, empty: false, created_at: "2026-11-25T08:30:00Z" },
    ];
    const entries = groupVersions(rows);
    expect(entries.map((e) => e.kind)).toEqual(["row", "group", "row"]);
    expect(entries[1]).toMatchObject({ kind: "group", key: 4, rows: [{ version_no: 4 }, { version_no: 3 }] });
  });
});
