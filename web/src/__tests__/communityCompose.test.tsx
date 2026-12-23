// 挑大題合成 (docs/COMMUNITY.md): ticking blocks in the preview fills the 組合籃, which is kept in
// localStorage per teacher, shown as a bar, reordered in a dialog and sent in one request.
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { CommunityCard, CommunityMine, CommunityPreview, Material } from "../api/types";
import { resetBasketMemory } from "../components/community/useBasket";
import { wsBlock, worksheetContent, worksheetState, wsSheet } from "../test/fixtures/worksheet";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { chooseRemix } from "../test/menus";
import { NO_OCR, baseRoutes, emptyLibrary, renderApp, respond, signIn } from "../test/mockApi";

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
  const group = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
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
    const group = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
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

  it("offers no block picking on a worksheet that is not open to remixing", async () => {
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
    expect(within(dialog).queryByRole("group", { name: "只挑幾個大題" })).toBeNull();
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

const libraryMaterial: Material = {
  looks_like_worksheet: false,
  scope: "personal",
  purpose: "material",
  category: "",
  tags: [],
  ocr: NO_OCR,
  text_source: "file",
  id: 5,
  kind: "text",
  origin: "paste",
  title: "新的課文",
  source_note: "",
  url: null,
  filename: null,
  content_type: null,
  size_bytes: 300,
  sha256: null,
  has_file: false,
  text_status: "ready",
  text_truncated: false,
  page_count: null,
  paragraph_count: 3,
  word_count: 120,
  revision: 1,
  created_at: "2026-11-14T08:00:00Z",
  updated_at: "2026-11-14T08:00:00Z",
  lessons: [],
  worksheet_count: 0,
  annotation_count: 0,
};

async function openBasket(user: ReturnType<typeof userEvent.setup>) {
  renderApp("/community");
  await pick(user, "雨傘架的故事", [/Find/]);
  await user.click(within(screen.getByRole("region", { name: "組合籃" })).getByRole("button", { name: "查看" }));
  return screen.findByRole("dialog", { name: "組合籃" });
}

describe("社群: 合成時請 Manna 配合新課文調整", () => {
  it("says what adapting does, and needs a text before it composes", async () => {
    signIn();
    const api = mockApi(
      routes({
        "GET /api/materials": { ...emptyLibrary(), materials: [libraryMaterial] },
        "POST /api/community/compose": { worksheet_id: 90, adapting: true },
      }),
    );
    const user = userEvent.setup();
    const dialog = await openBasket(user);
    expect(within(dialog).getByRole("radio", { name: "照原樣搬過來" })).toBeChecked();
    await user.click(within(dialog).getByRole("radio", { name: "請 Manna 配合新課文調整" }));
    // Applied by Manna itself; failures stay as they were; the composed version is in the history.
    expect(within(dialog).getByText(/並自己套用，你不用一個一個按採用/)).toBeInTheDocument();
    expect(within(dialog).getByText(/沒有調整成功的區塊會維持原本的內容/)).toBeInTheDocument();
    expect(within(dialog).getByText(/版本紀錄/)).toBeInTheDocument();
    const go = within(dialog).getByRole("button", { name: "合成並調整" });
    expect(go).toBeDisabled();
    await user.click(await within(dialog).findByRole("button", { name: "選用「新的課文」" }));
    expect(within(dialog).getByText("已選：「新的課文」")).toBeInTheDocument();
    await user.click(go);
    await waitFor(() =>
      expect(api.lastBody("POST", "/api/community/compose")).toEqual({
        parts: [{ worksheet_id: 11, block_ids: ["r1b1"] }],
        mode: "adapt",
        material_id: 5,
      }),
    );
  });

  it("can take a pasted text, and the quick 合成 stays as is", async () => {
    signIn();
    const api = mockApi(routes({ "POST /api/community/compose": { worksheet_id: 90, adapting: true } }));
    const user = userEvent.setup();
    const dialog = await openBasket(user);
    await user.click(within(dialog).getByRole("radio", { name: "請 Manna 配合新課文調整" }));
    await user.click(within(dialog).getByRole("button", { name: "貼上課文" }));
    const go = within(dialog).getByRole("button", { name: "合成並調整" });
    expect(go).toBeDisabled();
    await user.type(within(dialog).getByLabelText("課文"), "A new text.");
    await user.click(go);
    await waitFor(() =>
      expect(api.lastBody("POST", "/api/community/compose")).toEqual({
        parts: [{ worksheet_id: 11, block_ids: ["r1b1"] }],
        mode: "adapt",
        material: { text: "A new text." },
      }),
    );
  });
});

/** 我的分享 holding one worksheet of her own, with two blocks on its student sheet. */
const ownRoutes = () => {
  const own: CommunityMine = {
    id: 31,
    title: "我的學習單",
    updated_at: "2026-11-21T08:00:00Z",
    shared: false,
    shared_at: null,
    name: null,
    allow_remix: true,
    saves: 0,
    remixes: 0,
    output: "worksheet",
    levels: ["standard"],
    cover: wsSheet("student", { title: "我的學習單" }),
    hidden: false,
    note: "",
    links: [],
    images: [],
  };
  return routes({
    "GET /api/community/mine": { items: [own], total: 1, limit: 24, offset: 0 },
    "GET /api/worksheets/31/sheet": wsSheet("student", {
      blocks: [
        { ...wsSheet("student").blocks[0], id: "b1", label: "A", title: "Mine one" },
        { ...wsSheet("student").blocks[0], id: "b2", label: "B", title: "Mine two" },
      ].map((b) => b as never),
    }),
  });
};

describe("社群: 挑自己的學習單", () => {
  it("offers 挑大題 on her own worksheet, shared or not, from its student sheet", async () => {
    signIn();
    mockApi(ownRoutes());
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("button", { name: "挑大題：我的學習單" }));
    const dialog = await screen.findByRole("dialog");
    const group = await within(dialog).findByRole("group", { name: "挑大題" });
    await user.click(within(group).getByRole("checkbox", { name: /Mine two/ }));
    expect(stored()).toEqual([expect.objectContaining({ block_id: "b2", worksheet_id: 31, owner_name: "你自己" })]);
  });
});

describe("合成的學習單: 來源", () => {
  it("says where each block came from, and nothing for a block without a source", async () => {
    signIn();
    const state = worksheetState({
      id: 90,
      title: "合成的",
      generated: true,
      levels: ["standard"],
      content: worksheetContent([wsBlock("b1", { title: "One" }), wsBlock("b2", { title: "Two" }), wsBlock("b3", { title: "Three" })], {
        show_objectives: false,
        levels: ["standard"],
      }),
      block_sources: [
        { block_id: "b1", id: 11, title: "雨傘架的故事", owner_name: "一位老師", owner_key: null, is_mine: false },
        { block_id: "b2", id: 31, title: "我的學習單", is_mine: true },
      ],
    });
    mockApi({ ...baseRoutes({ community_enabled: true }), "GET /api/worksheets/90": state });
    renderApp("/worksheets/90");
    expect(
      await screen.findByText((_, el) => el?.tagName === "P" && el.textContent === "來源：「雨傘架的故事」（一位老師）"),
    ).toBeInTheDocument();
    expect(screen.getByText("來源：你的學習單「我的學習單」")).toBeInTheDocument();
    expect(screen.getAllByText(/^來源：/)).toHaveLength(2);
  });
});

describe("社群: 挑大題 on a tile (#647)", () => {
  const tileOf = async (title: string) =>
    within((await screen.findByRole("heading", { name: title })).closest("li")!);
  const actions = (tile: Awaited<ReturnType<typeof tileOf>>) =>
    tile.queryAllByRole("button", { name: /^(收藏|拿來改|挑大題)$/ }).map((b) => b.textContent);

  it("has 收藏 and 拿來改 on an open one, 收藏 on a closed one and 挑大題 on her own", async () => {
    signIn();
    const items = [A, card(13, "不開放改編", { allow_remix: false }), card(14, "我自己的", { is_mine: true })];
    mockApi(routes({ "GET /api/community/worksheets": { items, total: 3, limit: 24, offset: 0 } }));
    renderApp("/community");
    expect(actions(await tileOf("雨傘架的故事"))).toEqual(["收藏", "拿來改"]);
    expect(actions(await tileOf("不開放改編"))).toEqual(["收藏"]);
    expect(actions(await tileOf("我自己的"))).toEqual(["挑大題"]);
  });

  it("opens the preview on the focused group, fills the basket and gives the focus back", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    const tile = await tileOf("雨傘架的故事");
    const opener = tile.getByRole("button", { name: "拿來改" });
    await user.click(opener);
    const some = tile.getByRole("button", { name: "只挑幾個大題" });
    expect(some).toHaveAttribute("aria-haspopup", "dialog");
    await user.click(some);
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    const group = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
    await waitFor(() => expect(group).toHaveFocus());
    await user.click(within(group).getByRole("checkbox", { name: /Find/ }));
    expect(stored().map((b) => b.block_id)).toEqual(["r1b1"]);
    expect(group).not.toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(opener).toHaveFocus();
    expect(screen.getByRole("region", { name: "組合籃" })).toBeInTheDocument();
  });

  it("does not take the focus again after another 版本", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    await chooseRemix(user, await tileOf("第二份學習單"), "只挑幾個大題");
    const dialog = await screen.findByRole("dialog");
    const first = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
    await waitFor(() => expect(first).toHaveFocus());
    const level = within(within(dialog).getByRole("group", { name: "版本" })).getByRole("button", { name: "基礎版" });
    await user.click(level);
    const again = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
    expect(again).not.toBe(first);
    await act(async () => {});
    expect(level).toHaveFocus();
  });

  it("says so when there is nothing to pick", async () => {
    signIn();
    mockApi(routes({ "GET /api/community/worksheets/11": preview(A, []) }));
    const user = userEvent.setup();
    renderApp("/community");
    await chooseRemix(user, await tileOf("雨傘架的故事"), "只挑幾個大題");
    const line = await within(await screen.findByRole("dialog")).findByText("這份學習單沒有可以挑的大題。");
    await waitFor(() => expect(line).toHaveFocus());
  });

  it("leaves the focus alone when the cover opens the preview", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const group = await within(await screen.findByRole("dialog")).findByRole("group", { name: "只挑幾個大題" });
    await act(async () => {});
    expect(group).not.toHaveFocus();
  });
});

describe("社群: what is picked, under the picker", () => {
  const openPicker = async (user: ReturnType<typeof userEvent.setup>, title: string) => {
    const tile = (await screen.findByRole("heading", { name: title })).closest("li")!;
    const opener = within(tile).getByRole("button", { name: "拿來改" });
    await chooseRemix(user, within(tile), "只挑幾個大題");
    const dialog = await screen.findByRole("dialog", { name: title });
    const group = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
    return { opener, group };
  };

  it("counts the whole 組合籃, across worksheets", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    const { group } = await openPicker(user, "雨傘架的故事");
    expect(within(group).getByText("還沒有挑大題。")).toHaveAttribute("aria-live", "polite");
    expect(within(group).queryByRole("button", { name: "完成" })).toBeNull();
    await user.click(within(group).getByRole("checkbox", { name: /Find/ }));
    expect(within(group).getByText("已挑 1 個大題，來自 1 份學習單")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    const second = await openPicker(user, "第二份學習單");
    await user.click(within(second.group).getByRole("checkbox", { name: /Compare/ }));
    expect(within(second.group).getByText("已挑 2 個大題，來自 2 份學習單")).toBeInTheDocument();
  });

  it("closes with 完成, back on the tile's button, with the bar saying the same", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    const { opener, group } = await openPicker(user, "雨傘架的故事");
    await user.click(within(group).getByRole("checkbox", { name: /Find/ }));
    await user.click(within(group).getByRole("button", { name: "完成" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(opener).toHaveFocus();
    const bar = screen.getByRole("region", { name: "組合籃" });
    expect(within(bar).getByText("已挑 1 個大題，來自 1 份學習單")).toBeInTheDocument();
  });

  it("adds no second 完成 to the picker of her own worksheet", async () => {
    signIn();
    mockApi(ownRoutes());
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("button", { name: "挑大題：我的學習單" }));
    const dialog = await screen.findByRole("dialog");
    const group = await within(dialog).findByRole("group", { name: "挑大題" });
    await user.click(within(group).getByRole("checkbox", { name: /Mine two/ }));
    expect(within(group).getByText("已挑 1 個大題，來自 1 份學習單")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: "完成" })).toHaveLength(1);
  });
});

describe("社群: the 拿來改 menu (#653)", () => {
  const WHOLE_ABOUT = "複製一份成為你的學習單，原版會加入「我的收藏」";
  const SOME_ABOUT = "勾選想用的大題，可以和其他學習單的合成一份";
  const tileOf = async (title: string) =>
    within((await screen.findByRole("heading", { name: title })).closest("li")!);
  const teacherCard = {
    key: "card-7",
    name: "王老師",
    avatar: { preset: "leaf" },
    is_mine: false,
    profile: { intro: "", stage: null, subject: "英文", years: null, tags: [] },
    worksheets: 1,
    resources: 0,
  };
  const posts = (api: ReturnType<typeof mockApi>) => api.calls.filter((c) => c.method === "POST");

  it("shows both ways, each with its explanation, and posts nothing by opening", async () => {
    signIn();
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    const tile = await tileOf("雨傘架的故事");
    const trigger = tile.getByRole("button", { name: "拿來改" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    await user.click(trigger);
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    const menu = within(tile.getByRole("group", { name: "要拿多少" }));
    expect(menu.getByRole("button", { name: "整份拿來改" })).toHaveAccessibleDescription(WHOLE_ABOUT);
    expect(menu.getByRole("button", { name: "只挑幾個大題" })).toHaveAccessibleDescription(SOME_ABOUT);
    expect(posts(api)).toEqual([]);
  });

  it("works with the keyboard alone", async () => {
    signIn();
    const api = mockApi(routes({ "POST /api/community/worksheets/11/remix": { worksheet_id: 90 } }));
    const user = userEvent.setup();
    renderApp("/community");
    const tile = await tileOf("雨傘架的故事");
    const trigger = tile.getByRole("button", { name: "拿來改" });
    trigger.focus();
    await user.keyboard("{Enter}");
    await user.tab();
    expect(tile.getByRole("button", { name: "整份拿來改" })).toHaveFocus();
    await user.tab();
    expect(tile.getByRole("button", { name: "只挑幾個大題" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(tile.queryByRole("group", { name: "要拿多少" })).toBeNull();
    expect(trigger).toHaveFocus();
    expect(posts(api)).toEqual([]);
    await user.keyboard("{Enter}");
    await user.tab();
    await user.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "已放進你的作品" });
    expect(api.callsTo("POST", "/api/community/worksheets/11/remix")).toHaveLength(1);
  });

  it.each([
    ["我的收藏", "/community?tab=saved", {}],
    [
      "a teacher's card page",
      "/community/teachers/card-7",
      {
        "GET /api/community/teachers/card-7": teacherCard,
        "GET /api/community/teachers/card-7/worksheets": { items: [A], total: 1, limit: 24, offset: 0 },
      },
    ],
  ])("is the same menu on %s", async (_, path, extra) => {
    signIn();
    mockApi(routes({ "GET /api/community/saves": { items: [A], total: 1, limit: 24, offset: 0 }, ...extra }));
    const user = userEvent.setup();
    renderApp(path);
    const tile = await tileOf("雨傘架的故事");
    await chooseRemix(user, tile, "只挑幾個大題");
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    const group = await within(dialog).findByRole("group", { name: "只挑幾個大題" });
    await waitFor(() => expect(group).toHaveFocus());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(tile.getByRole("button", { name: "拿來改" })).toHaveFocus();
  });

  it("puts both ways in the preview's 拿來改 area", async () => {
    signIn();
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const area = within(await within(await screen.findByRole("dialog")).findByRole("region", { name: "拿來改" }));
    expect(area.getByRole("button", { name: "整份拿來改" })).toHaveAccessibleDescription(new RegExp(WHOLE_ABOUT));
    expect(await area.findByRole("group", { name: "只挑幾個大題" })).toBeInTheDocument();
  });

  it.each([
    ["her own", { is_mine: true }],
    ["a closed one", { allow_remix: false }],
  ])("has no 拿來改 area in the preview of %s", async (_, overrides) => {
    signIn();
    const one = card(11, "雨傘架的故事", overrides);
    mockApi(
      routes({
        "GET /api/community/worksheets": { items: [one], total: 1, limit: 24, offset: 0 },
        "GET /api/community/worksheets/11": preview(one, blocksA),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).queryByText("正在打開學習單…")).toBeNull());
    expect(within(dialog).queryByRole("region", { name: "拿來改" })).toBeNull();
    expect(within(dialog).queryByRole("button", { name: "整份拿來改" })).toBeNull();
  });
});
