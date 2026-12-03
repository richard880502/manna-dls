// 挑大題合成 (docs/COMMUNITY.md): ticking blocks in the preview fills the 組合籃, which is kept in
// localStorage per teacher, shown as a bar, reordered in a dialog and sent in one request.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { CommunityCard, CommunityPreview } from "../api/types";
import { resetBasketMemory } from "../components/community/useBasket";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const BASKET_PREFIX = "manna.community.basket:";

const card = (id: number, title: string, overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id,
  title,
  owner_name: id === 11 ? "T-2026-007" : "一位老師",
  shared_at: "2026-11-20T08:00:00Z",
  saves: 0,
  remixes: 0,
  is_mine: false,
  saved: false,
  allow_remix: true,
  output: "worksheet",
  levels: ["standard"],
  has_note: false,
  cover: null,
  ...overrides,
});

const preview = (c: CommunityCard, blocks: { id: string; label: string; title: string }[]): CommunityPreview => {
  const { cover: _cover, has_note: _note, ...meta } = c;
  return {
    ...meta,
    level: "standard",
    sheet: wsSheet("student", { title: c.title, blocks: [] }),
    blocks,
    note: "",
    links: [],
    images: [],
  };
};

const A = card(11, "雨傘架的故事");
const B = card(12, "第二份學習單", { levels: ["basic", "standard", "advanced"] });
const blocksA = [
  { id: "r1b1", label: "A", title: "Find" },
  { id: "r1b2", label: "B", title: "Organize" },
];
const blocksB = [{ id: "x1", label: "A", title: "Compare" }];

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true }),
  "GET /api/community/worksheets": { items: [A, B], total: 2, limit: 24, offset: 0 },
  "GET /api/community/saves": { items: [], total: 0, limit: 24, offset: 0 },
  "GET /api/community/mine": { items: [], total: 0, limit: 24, offset: 0 },
  "GET /api/community/worksheets/11": preview(A, blocksA),
  "GET /api/community/worksheets/12": preview(B, blocksB),
  "POST /api/community/compose/availability": { available: [11, 12], unavailable: [] },
  ...extra,
});

const stored = () => {
  const key = Object.keys(window.localStorage).find((k) => k.startsWith(BASKET_PREFIX));
  return key ? (JSON.parse(window.localStorage.getItem(key) ?? "[]") as { block_id: string }[]) : [];
};

async function pick(user: ReturnType<typeof userEvent.setup>, tile: string, boxes: (string | RegExp)[]) {
  await user.click(await screen.findByRole("button", { name: `預覽：${tile}` }));
  const dialog = await screen.findByRole("dialog", { name: tile });
  const group = await within(dialog).findByRole("group", { name: "挑大題" });
  for (const name of boxes) await user.click(within(group).getByRole("checkbox", { name }));
  await user.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

beforeEach(() => resetBasketMemory());

describe("社群: 挑大題", () => {
  it("fills the basket from the preview, with 全選, and shows the bar", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    expect(screen.queryByRole("region", { name: "組合籃" })).toBeNull();
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog");
    const group = await within(dialog).findByRole("group", { name: "挑大題" });
    await user.click(within(group).getByRole("checkbox", { name: "全選" }));
    expect(within(group).getByRole("checkbox", { name: /Find/ })).toBeChecked();
    expect(within(group).getByRole("checkbox", { name: /Organize/ })).toBeChecked();
    // Untick one: 全選 follows.
    await user.click(within(group).getByRole("checkbox", { name: /Organize/ }));
    expect(within(group).getByRole("checkbox", { name: "全選" })).not.toBeChecked();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const bar = screen.getByRole("region", { name: "組合籃" });
    expect(within(bar).getByText("已挑 1 個大題，來自 1 份學習單")).toBeInTheDocument();
    expect(stored().map((b) => b.block_id)).toEqual(["r1b1"]);
  });

  it("offers no 挑大題 on a worksheet that is not open to remixing", async () => {
    signIn();
    const closed = card(11, "雨傘架的故事", { allow_remix: false });
    mockApi(
      routes({
        "GET /api/community/worksheets": { items: [closed], total: 1, limit: 24, offset: 0 },
        "GET /api/community/worksheets/11": preview(closed, blocksA),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText("T-2026-007");
    expect(within(dialog).queryByRole("group", { name: "挑大題" })).toBeNull();
  });

  it("keeps the basket for the next visit", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    const first = renderApp("/community");
    await pick(user, "雨傘架的故事", [/Find/]);
    first.unmount();
    resetBasketMemory();
    mockApi(routes());
    renderApp("/community");
    expect(await screen.findByText("已挑 1 個大題，來自 1 份學習單")).toBeInTheDocument();
  });

  it("reorders, removes and composes in the order shown, then goes to the new worksheet", async () => {
    signIn();
    const api = mockApi(routes({ "POST /api/community/compose": { worksheet_id: 90 } }));
    const user = userEvent.setup();
    const { router } = renderApp("/community");
    await pick(user, "雨傘架的故事", ["全選"]);
    await pick(user, "第二份學習單", ["全選"]);
    const bar = screen.getByRole("region", { name: "組合籃" });
    expect(within(bar).getByText("已挑 3 個大題，來自 2 份學習單")).toBeInTheDocument();

    await user.click(within(bar).getByRole("button", { name: "查看" }));
    const dialog = await screen.findByRole("dialog", { name: "組合籃" });
    expect(within(dialog).getByText("合成的學習單是你自己的副本，原作者不會知道是誰改的。")).toBeInTheDocument();
    // The versions of the two worksheets differ: said once.
    expect(within(dialog).getByText(/版本不一樣，合成後會以第一份的版本為準/)).toBeInTheDocument();
    expect(within(dialog).getByText("雨傘架的故事")).toBeInTheDocument();
    expect(within(dialog).getByText("T-2026-007")).toBeInTheDocument();
    // Move B's block up (before A's second one), then remove A's second: A's first, B's.
    await user.click(within(dialog).getByRole("button", { name: /上移：A Compare/ }));
    await user.click(within(dialog).getByRole("button", { name: /移除：B Organize/ }));
    expect(within(dialog).getByRole("button", { name: /上移：A Find/ })).toBeDisabled();
    await user.type(within(dialog).getByLabelText("標題"), "  我的組合 ");
    await user.click(within(dialog).getByRole("button", { name: "合成" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/worksheets/90"));
    expect(api.lastBody("POST", "/api/community/compose")).toEqual({
      title: "我的組合",
      parts: [
        { worksheet_id: 11, block_ids: ["r1b1"] },
        { worksheet_id: 12, block_ids: ["x1"] },
      ],
    });
    expect(stored()).toEqual([]);
  });

  it("shows the server's words, and drops a source that was withdrawn", async () => {
    signIn();
    let withdrawn = false;
    mockApi(
      routes({
        "POST /api/community/compose": () =>
          respond(404, { error: { code: "not_found", message: "你挑的學習單裡有一份已經取消分享或被刪除，沒辦法合成。" } }),
        "POST /api/community/compose/availability": () => ({
          available: withdrawn ? [12] : [11, 12],
          unavailable: withdrawn ? [11] : [],
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await pick(user, "雨傘架的故事", ["全選"]);
    await pick(user, "第二份學習單", ["全選"]);
    withdrawn = true;
    await user.click(within(screen.getByRole("region", { name: "組合籃" })).getByRole("button", { name: "合成一份學習單" }));
    const dialog = await screen.findByRole("dialog", { name: "組合籃" });
    expect(await within(dialog).findByText(/已經取消分享或被刪除，沒辦法合成/)).toBeInTheDocument();
    await user.click(await within(dialog).findByRole("button", { name: "從組合籃拿掉這份學習單" }));
    expect(within(dialog).queryByText("雨傘架的故事")).toBeNull();
    expect(stored().map((b) => b.block_id)).toEqual(["x1"]);
  });

  it("clears the basket with 清空", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    await pick(user, "雨傘架的故事", ["全選"]);
    await user.click(screen.getByRole("button", { name: "清空" }));
    expect(screen.queryByRole("region", { name: "組合籃" })).toBeNull();
    expect(stored()).toEqual([]);
  });
});
