// The chat page has what only the full editor page had (#345, step 1): 調整設定, the settings form
// for a worksheet not made yet, 搭配資源, the worksheet's own 課文 with its tools, where it came
// from, and the form and the conversation waiting for each other. One test per acceptance item.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { PrepSession, WorksheetResource, WorksheetState, WsAudience } from "../api/types";
import { OPTIONS_BLOCKED } from "../components/prep/PrepSheetPane";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { autosaveConfig } from "../lib/useAutosave";
import { prepConfig } from "../lib/prep";
import { prepSession, prepTurn } from "../test/fixtures/prep";
import { versionedPrepSheet, versionedPrepWorksheet } from "../test/fixtures/worksheet";
import { openBarPopover } from "../test/menus";
import { baseRoutes, mockApi, renderApp, respond, signIn, type MockCall } from "../test/mockApi";

const WS = "/api/worksheets/11";
const S7 = "/api/prep-sessions/7";
const PROMPT = "Why did she start it?";
const PASTED = "Mrs. Lin put an umbrella stand outside her shop.";

beforeEach(() => {
  signIn();
  prepConfig.pollMs = 20;
  worksheetConfig.pollMs = 20;
  autosaveConfig.delayMs = 20;
});

/** Worksheet 11, made (unless overridden), in conversation 7; its text is pasted, not in the library. */
const sheet = (overrides: Partial<WorksheetState> = {}): WorksheetState => ({
  ...versionedPrepWorksheet(PROMPT),
  material: {
    title: "The Umbrella Stand",
    paragraphs: [{ id: "p1", text: PASTED }],
    source: { kind: "pasted", lesson_id: null, material_version_no: null, note: "" },
  },
  ...overrides,
});

/** A text in the library (material 5), as a worksheet made from a library material carries it. */
const libraryText: WorksheetState["material"] = {
  title: "The Umbrella Stand",
  paragraphs: [{ id: "p1", text: PASTED }],
  source: { kind: "library", lesson_id: null, material_version_no: null, note: "", material_id: 5 },
};

/** Conversation 7, opened for worksheet 11 and without a turn yet. */
const opened = (overrides: Partial<PrepSession> = {}): PrepSession =>
  prepSession([], {
    title: "學習單一",
    material: null,
    last_kind: null,
    source_worksheet_id: 11,
    source_worksheet: { id: 11, title: "學習單一", version_no: 3, running: false, entry: "lesson" },
    ...overrides,
  });

/** Everything the page asks for, with the worksheet and the conversation given. */
const routes = (
  ws: WorksheetState | ((call: MockCall) => unknown) = sheet(),
  conversation: PrepSession = opened(),
  extra: Record<string, unknown> = {},
  cfg = {},
) => ({
  ...baseRoutes(cfg),
  [`GET ${WS}`]: ws,
  [`PUT ${WS}`]: (call: MockCall) => ({ ...(typeof ws === "function" ? {} : ws), ...(call.body as object) }),
  [`GET ${WS}/sheet`]: (c: MockCall) =>
    versionedPrepSheet((new URL(c.url, "http://x").searchParams.get("audience") ?? "student") as WsAudience),
  [`GET ${WS}/checks`]: [],
  [`GET ${WS}/comments`]: [],
  [`GET ${WS}/proposals`]: [],
  "GET /api/worksheets": [],
  [`GET ${S7}`]: conversation,
  ...extra,
});

/** The worksheet column beside the conversation. */
const pane = () => within(screen.getByRole("complementary", { name: "目前的學習單" }));

/** Until the conversation has loaded, there is no column. */
const loaded = () => screen.findByRole("complementary", { name: "目前的學習單" });

const RESOURCE: WorksheetResource = {
  post_id: 51,
  block_id: null,
  resource: {
    id: 51,
    title: "光合作用影片",
    owner_name: "一位老師",
    shared_at: "2026-12-01T08:00:00Z",
    saves: 0,
    is_mine: false,
    saved: false,
    excerpt: "",
    links: [],
    images: [],
    related_lesson: null,
    related_worksheet: null,
  },
};

const RESOURCES_ON = { community_enabled: true, community_resources_enabled: true };

describe("the chat page has what the full editor page had (#345)", () => {
  it("調整設定 in 更多… opens the settings form in the sheet's place, and 回到學習單 brings the sheet back", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/prep/7");
    await loaded();
    expect(await pane().findByRole("textbox", { name: "題目 1" })).toHaveValue(PROMPT);

    const more = await openBarPopover(user, "更多…");
    await user.click(more.getByRole("button", { name: "調整設定" }));
    expect(pane().getByRole("heading", { level: 2, name: "調整設定" })).toBeInTheDocument();
    expect(pane().getByRole("heading", { name: "要做什麼" })).toBeInTheDocument();
    expect(pane().queryByRole("textbox", { name: "題目 1" })).not.toBeInTheDocument();

    await user.click(pane().getAllByRole("button", { name: "回到學習單" })[0]!);
    expect(await pane().findByRole("textbox", { name: "題目 1" })).toHaveValue(PROMPT);
    expect(pane().queryByRole("heading", { name: "調整設定" })).not.toBeInTheDocument();
  });

  it("a worksheet not made yet is its settings form; 產生學習單 shows the progress, then the editor", async () => {
    let made = false;
    const api = mockApi(
      routes(() => (made ? sheet() : sheet({ generated: false })), opened(), {
        [`POST ${WS}/generate`]: () => {
          made = true;
          return respond(202, sheet({ generated: false, running: true }));
        },
        [`GET ${WS}/jobs`]: { running: false, jobs: [], version_no: 3 },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    await loaded();
    expect(await pane().findByRole("heading", { level: 2, name: "做一份學習單" })).toBeInTheDocument();
    expect(pane().queryByText(/這份學習單還沒做好/)).not.toBeInTheDocument();
    // The conversation says what comes first, and waits for it.
    expect(screen.getByText(/這份學習單還沒產生/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "送出" })).toBeDisabled();

    await user.click(pane().getByRole("button", { name: "產生學習單" }));
    await waitFor(() => expect(api.callsTo("POST", `${WS}/generate`)).toHaveLength(1));
    expect(await pane().findByRole("status", { name: "產生進度" })).toBeInTheDocument();
    expect(await pane().findByRole("textbox", { name: "題目 1" })).toHaveValue(PROMPT);
    expect(pane().queryByRole("heading", { name: "做一份學習單" })).not.toBeInTheDocument();
  });

  it.each([[true], [false]])("搭配資源 is a tab beside 學習單 only while the community's resources are on (%s)", async (on) => {
    let items: WorksheetResource[] = [RESOURCE];
    const api = mockApi(
      routes(
        sheet(),
        opened(),
        {
          [`GET ${WS}/resources`]: () => ({ items, unavailable: 0 }),
          [`POST ${WS}/resources`]: (call: MockCall) => {
            const body = call.body as { post_id: number; block_id: string | null };
            items = items.map((i) => (i.post_id === body.post_id ? { ...i, block_id: body.block_id } : i));
            return respond(201, items.find((i) => i.post_id === body.post_id));
          },
          [`DELETE ${WS}/resources/51`]: () => {
            items = items.filter((i) => i.post_id !== 51);
            return { post_id: 51, used: false };
          },
        },
        on ? RESOURCES_ON : {},
      ),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    await loaded();
    await pane().findByRole("textbox", { name: "題目 1" });
    if (!on) {
      expect(pane().queryByRole("tab", { name: "搭配資源" })).not.toBeInTheDocument();
      expect(api.callsTo("GET", `${WS}/resources`)).toHaveLength(0);
      return;
    }
    expect(pane().getByRole("tab", { name: "學習單" })).toHaveAttribute("aria-selected", "true");
    await user.click(pane().getByRole("tab", { name: "搭配資源" }));
    const panel = within(pane().getByRole("region", { name: "搭配資源" }));
    expect(await panel.findByText("光合作用影片")).toBeInTheDocument();

    await user.selectOptions(panel.getByLabelText("放在：光合作用影片"), "b2");
    await waitFor(() => expect(api.lastBody("POST", `${WS}/resources`)).toEqual({ post_id: 51, block_id: "b2" }));
    await user.click(panel.getByRole("button", { name: "移除：光合作用影片" }));
    await waitFor(() => expect(api.callsTo("DELETE", `${WS}/resources/51`)).toHaveLength(1));
    await waitFor(() => expect(panel.queryByText("光合作用影片")).not.toBeInTheDocument());
  });

  it("課文 opens the worksheet's own text even when it is not in the library", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/prep/7");
    await loaded();
    await pane().findByRole("textbox", { name: "題目 1" });
    const toggle = pane().getByRole("button", { name: "課文" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");

    await user.click(toggle);
    const text = within(screen.getByRole("complementary", { name: "課文" }));
    expect(text.getByText(PASTED)).toBeInTheDocument();
    expect(text.getByRole("button", { name: "收起課文" })).toHaveFocus();
    expect(toggle).toHaveAttribute("aria-expanded", "true");

    await user.click(text.getByRole("button", { name: "收起課文" }));
    expect(screen.queryByRole("complementary", { name: "課文" })).not.toBeInTheDocument();
    await waitFor(() => expect(toggle).toHaveFocus());
    expect(toggle).toHaveAttribute("aria-expanded", "false");
  });

  it("換教材, 修改課文 and 只選要用的段落 work from the 課文 panel", async () => {
    const api = mockApi(
      routes(sheet({ material: libraryText }), opened(), {
        "GET /api/materials/5": {
          id: 5,
          title: "The Umbrella Stand",
          text: PASTED,
          paragraphs: [{ id: "p1", no: 1, text: PASTED }],
          origin: "paste",
          kind: "text",
          paragraph_count: 1,
        },
        "GET /api/materials/5/annotations": [],
        [`PUT ${WS}/material`]: sheet(),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    await loaded();
    await pane().findByRole("textbox", { name: "題目 1" });
    await user.click(pane().getByRole("button", { name: "課文" }));
    const text = within(screen.getByRole("complementary", { name: "課文" }));

    for (const name of ["修改課文", "只選要用的段落"]) {
      await user.click(text.getByRole("button", { name }));
      expect(await screen.findByRole("dialog", { name })).toBeInTheDocument();
      await user.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog", { name })).not.toBeInTheDocument());
    }

    await user.click(text.getByRole("button", { name: "換教材" }));
    await user.type(text.getByRole("textbox", { name: "貼上教材文字" }), "New text.");
    await user.click(text.getByRole("button", { name: "使用這份教材" }));
    await waitFor(() => expect(api.callsTo("PUT", `${WS}/material`)).toHaveLength(1));
    expect(api.lastBody("PUT", `${WS}/material`)).toMatchObject({ text: "New text." });
  });

  it("where the worksheet came from is in ⓘ, and a lesson's worksheet leads back to its unit and lesson", async () => {
    mockApi(
      routes(
        sheet({
          remixed_from: { id: 3, title: "原本的學習單", owner_name: "林老師", owner_key: "k3" },
          template: { id: 4, title: "我的版型", version_no: 2 },
          lesson: { id: 21, title: "第 1 課", unit_id: 31, unit_title: "測試單元" },
        }),
      ),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    await loaded();
    await pane().findByRole("textbox", { name: "題目 1" });
    const info = await openBarPopover(user, "關於這份學習單");
    expect(info.getByText(/改編自「原本的學習單」/)).toBeInTheDocument();
    expect(info.getByText(/依版型/)).toBeInTheDocument();
    expect(info.getByRole("link", { name: "我的版型" })).toHaveAttribute("href", "/templates/4");

    const unit = await screen.findByRole("link", { name: "測試單元" });
    expect(unit).toHaveAttribute("href", "/units/31");
    expect(within(unit.closest("p")!).getByRole("link", { name: "第 1 課" })).toHaveAttribute("href", "/lessons/21");
    expect(within(screen.getByRole("region", { name: "課例" })).getByRole("button", { name: "取消連結" })).toBeEnabled();
  });

  it("the settings form and the conversation wait for each other, and say why", async () => {
    // A turn runs: the form cannot generate, and says so.
    mockApi(
      routes(
        sheet({ generated: false }),
        opened({
          running: true,
          turns: [prepTurn({ id: 101, kind: "chat", request: "改一下", status: "running", worksheet: null })],
        }),
      ),
    );
    const { unmount } = renderApp("/prep/7");
    await loaded();
    const generate = await pane().findByRole("button", { name: "產生學習單" });
    expect(generate).toBeDisabled();
    expect(pane().getByText(OPTIONS_BLOCKED)).toBeInTheDocument();
    unmount();

    // The worksheet is being made from its form: the bar waits, and says so.
    mockApi(
      routes(sheet({ generated: false, running: true }), opened(), {
        [`GET ${WS}/jobs`]: { running: true, jobs: [], version_no: 3 },
      }),
    );
    renderApp("/prep/7");
    await loaded();
    expect(await screen.findByText("Manna 正在產生左邊的學習單，做好後就能送出。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "送出" })).toBeDisabled();
  });
});
