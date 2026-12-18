// 資源的關聯、著作權提醒、搭配資源 (docs/COMMUNITY.md): the link field of the resource dialog, what
// the detail says about a link, 用在我的學習單, and the 搭配資源 panel and block lines of a worksheet.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ResourceCard, ResourceDetail, ResourceMine, WorksheetResource } from "../api/types";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { autosaveConfig } from "../lib/useAutosave";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { unit, unitWith, teacher } from "../test/mockApi";
import { worksheetContent, worksheetState, wsBlock, wsItem } from "../test/fixtures/worksheet";
import { baseRoutes, renderApp, respond, signIn } from "../test/mockApi";

const COPYRIGHT = "著作權提醒：圖片請只放你自己拍的、畫的或做的；別人的影片、文章、圖片或講義請貼連結，不要截圖或上傳。";

const resource = (overrides: Partial<ResourceCard> = {}): ResourceCard => ({
  id: 51,
  title: "光合作用影片",
  owner_name: "一位老師",
  shared_at: "2026-12-01T08:00:00Z",
  saves: 4,
  is_mine: false,
  saved: false,
  excerpt: "上課前放三分鐘。",
  links: [{ url: "https://www.youtube.com/watch?v=abc", label: "三分鐘動畫", kind: "video" }],
  images: [],
  related_lesson: null,
  related_worksheet: null,
  ...overrides,
});

const mineResource = (overrides: Partial<ResourceMine> = {}): ResourceMine => ({
  id: 61,
  title: "我的小技巧",
  body: "分組討論前先寫便利貼。",
  links: [],
  images: [],
  name: "anonymous",
  shared: true,
  shared_at: "2026-12-02T08:00:00Z",
  hidden: false,
  saves: 1,
  updated_at: "2026-12-02T08:00:00Z",
  ...overrides,
});

const page = <T,>(items: T[]) => ({ items, total: items.length, limit: 24, offset: 0 });
const sheetSummary = (id: number, title: string) => ({ ...worksheetState({ id, title }), content: undefined });

const on = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true, community_resources_enabled: true }),
  // She shares under a 公開名稱, so choosing it needs nothing more.
  "GET /api/me": { ...teacher, public_name: "林老師" },
  "GET /api/community/worksheets": page([]),
  "GET /api/community/saves": page([]),
  "GET /api/community/mine": page([]),
  "GET /api/community/resources": page([resource()]),
  "GET /api/community/resources/saves": page([]),
  "GET /api/community/resources/mine": page([mineResource()]),
  ...extra,
});

beforeEach(() => signIn());
afterEach(() => vi.unstubAllGlobals());

describe("資源的關聯", () => {
  it("links a new resource to a lesson, says the name is read by the others, and reminds about copyright", async () => {
    const api = mockApi(
      on({
        "GET /api/units": [unitWith({ id: 3, title: "動物單元" }), unit],
        "GET /api/units/3/lessons": [{ id: 9, title: "第三課 動物園" }],
        "POST /api/community/resources": respond(201, { id: 70 }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "分享資源" }));
    const dialog = await screen.findByRole("dialog", { name: "分享資源" });
    expect(within(dialog).getByText(COPYRIGHT)).toBeInTheDocument();
    // Nothing about links is loaded until one is wanted.
    expect(api.callsTo("GET", "/api/units")).toHaveLength(0);
    await user.type(within(dialog).getByLabelText("標題"), "動物園影片");
    await user.type(within(dialog).getByLabelText("內容"), "先看三分鐘");
    await user.click(within(dialog).getByRole("radio", { name: "我的課例" }));
    expect(within(dialog).getByText(/連到某一課時，其他老師會看到那一課的名稱。/)).toBeInTheDocument();
    await user.selectOptions(await within(dialog).findByLabelText("單元"), "3");
    await user.selectOptions(await within(dialog).findByLabelText("課例"), "9");
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("POST", "/api/community/resources")).toMatchObject({
      title: "動物園影片",
      shared: true,
      link: { kind: "lesson", id: 9 },
    });
  });

  it("warns when the worksheet is not shared or is shared under another name, and sends the link", async () => {
    const api = mockApi(
      on({
        "GET /api/worksheets": [sheetSummary(21, "動物學習單"), sheetSummary(22, "植物學習單")],
        "GET /api/community/mine": page([
          { id: 21, title: "動物學習單", shared: true, name: "name" },
        ]),
        "POST /api/community/resources": respond(201, { id: 71 }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "分享資源" }));
    const dialog = await screen.findByRole("dialog", { name: "分享資源" });
    await user.type(within(dialog).getByLabelText("標題"), "搭配資源");
    await user.type(within(dialog).getByLabelText("內容"), "x");
    await user.click(within(dialog).getByRole("radio", { name: "我的學習單" }));
    const select = await within(dialog).findByLabelText("學習單");
    await user.selectOptions(select, "21");
    // She has a 公開名稱, so the dialog starts on it, like the worksheet; 匿名 would differ.
    expect(await within(dialog).findByText(/其他老師會在這則資源上看到這份學習單/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("radio", { name: /匿名/ }));
    expect(await within(dialog).findByText(/不同，其他老師看不到這個關聯/)).toBeInTheDocument();
    await user.selectOptions(select, "22");
    expect(await within(dialog).findByText(/這份學習單還沒有分享/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("POST", "/api/community/resources")).toMatchObject({ link: { kind: "worksheet", id: 22 } });
  });

  it("an edit sends the link only when it changed, and null when it is removed", async () => {
    const withLink = mineResource({
      link: { kind: "lesson", id: 9, title: "第三課 動物園", unit_title: "動物單元", shown_to_others: true },
    });
    const api = mockApi(
      on({
        "GET /api/community/resources/mine": page([withLink]),
        "PUT /api/community/resources/61": respond(200, { id: 61 }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    expect(await screen.findByText(/連到課例：第三課 動物園/)).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: /^編輯/ }));
    let dialog = await screen.findByRole("dialog", { name: "編輯資源" });
    expect(within(dialog).getByText(/目前連到：「第三課 動物園」（動物單元）/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/community/resources/61")).not.toHaveProperty("link");

    await user.click(await screen.findByRole("button", { name: /^編輯/ }));
    dialog = await screen.findByRole("dialog", { name: "編輯資源" });
    await user.click(within(dialog).getByRole("radio", { name: "不關聯" }));
    await user.click(within(dialog).getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/community/resources/61")).toMatchObject({ link: null });
  });
});

describe("the resource detail", () => {
  it("shows the lesson's name and opens the linked worksheet's preview for another teacher", async () => {
    const card = resource({
      related_lesson: { title: "第三課 動物園", unit_title: "動物單元" },
      related_worksheet: { id: 21, title: "動物學習單" },
    });
    const detail: ResourceDetail = { ...card, body: "完整內容", shared: true, hidden: false };
    mockApi(
      on({
        "GET /api/community/resources": page([card]),
        "GET /api/community/resources/51": detail,
        "GET /api/community/worksheets/21": {
          id: 21,
          title: "動物學習單",
          owner_name: "一位老師",
          shared_at: "2026-12-01T08:00:00Z",
          saves: 0,
          remixes: 0,
          is_mine: false,
          saved: false,
          allow_remix: true,
          output: "worksheet",
          levels: ["standard"],
          has_note: false,
          cover: null,
          level: "standard",
          blocks: [],
          sheet: { title: "動物學習單", level: "standard", audience: "student", version_code: null, objectives: [], blocks: [] },
          note: "",
          links: [],
          images: [],
          resources: [{ id: 51, title: "光合作用影片", links: resource({}).links }],
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "打開：光合作用影片" }));
    const dialog = await screen.findByRole("dialog", { name: "光合作用影片" });
    expect(await within(dialog).findByText(/用在這一課：「第三課 動物園」（動物單元）/)).toBeInTheDocument();
    expect(within(dialog).getByText(/搭配學習單：「動物學習單」/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "看學習單" }));
    const peek = await screen.findByRole("dialog", { name: "動物學習單" });
    // The worksheet's preview lists the resources shared with it.
    expect(await within(peek).findByText(/搭配這份學習單的資源/)).toBeInTheDocument();
    expect(within(peek).getByText("光合作用影片")).toBeInTheDocument();
    expect(within(peek).getByRole("link", { name: "三分鐘動畫" })).toHaveAttribute("href", "https://www.youtube.com/watch?v=abc");
    // The resource's dialog gave way to it, and comes back when it is closed.
    expect(screen.queryByRole("dialog", { name: "光合作用影片" })).toBeNull();
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("dialog", { name: "光合作用影片" })).toBeInTheDocument();
  });

  it("tells the owner where the link points and whether the others see it", async () => {
    const card = resource({ id: 61, title: "我的資源", is_mine: true });
    const detail: ResourceDetail = {
      ...card,
      body: "x",
      shared: true,
      hidden: false,
      link: { kind: "worksheet", id: 21, title: "動物學習單", shown_to_others: false },
    };
    mockApi(
      on({
        "GET /api/community/resources": page([card]),
        "GET /api/community/resources/61": detail,
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "打開：我的資源" }));
    const dialog = await screen.findByRole("dialog", { name: "我的資源" });
    expect(await within(dialog).findByText(/你把這則資源連到學習單「動物學習單」/)).toBeInTheDocument();
    expect(within(dialog).getByText(/其他老師現在看不到/)).toBeInTheDocument();
  });

  it("用在我的學習單 puts the resource on a worksheet, with what that means", async () => {
    const card = resource();
    const api = mockApi(
      on({
        "GET /api/community/resources/51": { ...card, body: "x", shared: true, hidden: false },
        "GET /api/worksheets": [sheetSummary(21, "動物學習單"), sheetSummary(22, "植物學習單")],
        "POST /api/worksheets/22/resources": respond(201, { post_id: 51, block_id: null, resource: card }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "打開：光合作用影片" }));
    const detail = await screen.findByRole("dialog", { name: "光合作用影片" });
    await user.click(await within(detail).findByRole("button", { name: "用在我的學習單" }));
    const form = within(await within(detail).findByRole("group", { name: "用在我的學習單" }));
    expect(form.getByText(/不會印在學習單上、不會匯出，也不會跟著分享出去/)).toBeInTheDocument();
    await user.selectOptions(await form.findByLabelText("要放在哪一份學習單？"), "22");
    await user.click(form.getByRole("button", { name: "放上去" }));
    expect(await form.findByText(/已經放在「植物學習單」/)).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/worksheets/22/resources")).toEqual({ post_id: 51 });
  });
});

describe("搭配資源 on a worksheet", () => {
  const WS = "/api/worksheets/5";
  const attached = (post_id: number, block_id: string | null, title: string): WorksheetResource => ({
    post_id,
    block_id,
    resource: resource({ id: post_id, title }),
  });
  const content = () =>
    worksheetContent([
      wsBlock("b1", { title: "Warm up", items: [wsItem("b1-i1", "Q1", { answer_format: "簡答題", levels: ["standard"] })] }),
      wsBlock("b2", { title: "Read", items: [wsItem("b2-i1", "Q2", { answer_format: "簡答題", levels: ["standard"] })] }),
    ], { show_objectives: false, levels: ["standard"] });
  const state = () =>
    worksheetState({
      id: 5,
      generated: true,
      levels: ["standard"],
      version_no: 2,
      versions_count: 2,
      content: content(),
    });

  beforeEach(() => {
    worksheetConfig.pollMs = 20;
    autosaveConfig.delayMs = 20;
  });

  it("lists them, shows the one of a block there, moves, removes and says how many are gone", async () => {
    let items = [attached(51, null, "光合作用影片"), attached(52, "b2", "植物圖鑑")];
    const api = mockApi(
      on({
        "GET /api/worksheets": [],
        [`GET ${WS}`]: state(),
        [`GET ${WS}/resources`]: () => ({ items, unavailable: 2, original_links: [{ url: "https://youtu.be/abcdefghijk", label: "原版影片", kind: "video" }] }),
        [`POST ${WS}/resources`]: (call: { body: unknown }) => {
          const body = call.body as { post_id: number; block_id: string | null };
          items = items.map((i) => (i.post_id === body.post_id ? { ...i, block_id: body.block_id } : i));
          return respond(201, items.find((i) => i.post_id === body.post_id));
        },
        [`DELETE ${WS}/resources/52`]: () => {
          items = items.filter((i) => i.post_id !== 52);
          return { post_id: 52, used: false };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const b2 = within(await screen.findByRole("region", { name: /^區塊 B/ }));
    expect(await b2.findByText(/搭配資源（只有你看得到，不會印出）/)).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: /^區塊 A/ })).queryByText(/搭配資源（/)).toBeNull();

    await user.click(await screen.findByRole("tab", { name: "搭配資源" }));
    const panel = await screen.findByRole("region", { name: "搭配資源" });
    expect(await within(panel).findByTitle("播放：原版影片")).toHaveAttribute("src", "https://www.youtube-nocookie.com/embed/abcdefghijk");
    expect(await within(panel).findByText("光合作用影片")).toBeInTheDocument();
    expect(within(panel).getAllByRole("link", { name: "三分鐘動畫" })[0]).toHaveAttribute(
      "rel",
      expect.stringContaining("noopener"),
    );
    expect(within(panel).getByText(/有 2 則資源已經取消分享或被隱藏/)).toBeInTheDocument();
    expect(within(panel).getByText(/不會印在學習單上，也不會匯出或分享/)).toBeInTheDocument();
    // 放在: another block, then the whole worksheet again.
    await user.selectOptions(within(panel).getByLabelText("放在：光合作用影片"), "b1");
    await waitFor(() => expect(api.lastBody("POST", `${WS}/resources`)).toEqual({ post_id: 51, block_id: "b1" }));
    await user.selectOptions(within(panel).getByLabelText("放在：光合作用影片"), "");
    await waitFor(() => expect(api.lastBody("POST", `${WS}/resources`)).toEqual({ post_id: 51, block_id: null }));

    await user.click(within(panel).getByRole("button", { name: "移除：植物圖鑑" }));
    await waitFor(() => expect(api.callsTo("DELETE", `${WS}/resources/52`)).toHaveLength(1));
    await waitFor(() => expect(within(panel).queryByText("植物圖鑑")).toBeNull());
    expect(b2.queryByText(/搭配資源（/)).toBeNull();
  });
});
