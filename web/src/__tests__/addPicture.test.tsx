// 「加一張圖」 (docs/API.md「學習單的圖片」): a block's 更多… menu adds a NEW picture slot to the
// worksheet — the teacher's uploaded picture, or one Manna draws. The dialog checks the file and
// the description before sending, shows a refusal from the server and stays open, and only
// explains when pictures are off or the block already has two slots.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  WorksheetContent,
  WorksheetImages,
  WorksheetState,
  WsBlock,
  WsSlotImage,
} from "../api/types";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { autosaveConfig } from "../lib/useAutosave";
import { worksheetContent, worksheetState, wsBlock, wsItem } from "../test/fixtures/worksheet";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { baseRoutes, renderApp, respond, signIn } from "../test/mockApi";

const WS = "/api/worksheets/5";
const UPLOAD = `${WS}/blocks/b1/pictures/upload`;
const DRAW = `${WS}/blocks/b1/pictures`;

const block = (id: string, extra: Partial<WsBlock>): WsBlock => wsBlock(id, {
  items: [
    wsItem(`${id}-i1`, `Question of ${id}`, {
      answer_format: "簡答題",
      levels: ["standard"],
    }),
  ],
  ...extra,
});

function content(): WorksheetContent {
  return worksheetContent([
    block("b1", {
      title: "Paragraph 1: Find",
      instructions: "Read paragraph 1.",
      image_slots: [
        {
          id: "b1-p1",
          kind: "scene",
          purpose_zh: "幫助學生想像下雨的店門口",
          prompt_en: "A girl with an umbrella outside a small shop.",
          alt_en: "A girl with an umbrella outside a shop",
          caption: "Look at the umbrella stand.",
        },
      ],
    }),
    block("b2", {
      title: "Paragraph 2: Where",
      image_slots: [
        {
          id: "b2-p1",
          kind: "photo_needed",
          purpose_zh: "讓學生看出故事發生的城市",
          prompt_en: "A map of the town.",
          alt_en: "A map of the town",
          caption: "",
        },
        {
          id: "b2-p2",
          kind: "object",
          purpose_zh: "一把傘",
          prompt_en: "An umbrella.",
          alt_en: "An umbrella",
          caption: "",
        },
      ],
    }),
  ], {
    show_objectives: false,
    levels: ["standard"],
  });
}

const slotImage = (slot_id: string, block_id: string, extra: Partial<WsSlotImage>): WsSlotImage => ({
  slot_id,
  block_id,
  status: "done",
  source: "generated",
  image_id: null,
  width: 48,
  height: 32,
  message: null,
  updated_at: "2026-11-17T08:00:00Z",
  ...extra,
});

const images = (slots: WsSlotImage[], extra: Partial<WorksheetImages> = {}): WorksheetImages => ({
  enabled: true,
  regenerations_left: 3,
  slots,
  ...extra,
});

const initialImages = () =>
  images([
    slotImage("b1-p1", "b1", { image_id: 31 }),
    slotImage("b2-p1", "b2", {
      status: "skipped",
      source: "none",
      message: "這裡需要真實、準確的照片（地圖、國旗、真實人物或地標、歷史照片），Manna 不會自己畫；請上傳一張。",
    }),
    slotImage("b2-p2", "b2", { status: "failed", message: "產圖服務暫時無法使用（HTTP 503）；可以稍後按「重畫」，或上傳自己的圖。" }),
  ]);

function wsState(overrides: Partial<WorksheetState> = {}): WorksheetState {
  return worksheetState({
    id: 5,
    title: "The Umbrella Stand",
    filename: "The Umbrella Stand_學習單",
    generated: true,
    levels: ["standard"],
    version_no: 2,
    created_at: "2026-11-17T08:00:00Z",
    updated_at: "2026-11-17T08:00:00Z",
    material: {
      title: "The Umbrella Stand",
      paragraphs: [{ id: "p1", text: "Mrs. Lin put an umbrella stand outside her shop." }],
      source: { kind: "pasted", lesson_id: null, material_version_no: null, note: "" },
    },
    versions_count: 2,
    saved_at: "2026-11-17T08:00:00Z",
    content: content(),
    images: initialImages(),
    ...overrides,
  });
}

/** The answer of an add: the new slot at the end of the block, and its picture in images.slots. */
const withNewSlot = (base: WorksheetState, blockId: string, picture: Partial<WsSlotImage> = {}): WorksheetState => {
  const slot = {
    id: `${blockId}-p3`,
    kind: "scene" as const,
    purpose_zh: "讓學生看著地圖討論",
    prompt_en: "Two students looking at a map.",
    alt_en: "Two students looking at a map",
    caption: "Talk about the trip.",
  };
  const blocks = base.content.blocks.map((b) =>
    b.id === blockId ? { ...b, image_slots: [...(b.image_slots ?? []), slot] } : b,
  );
  return {
    ...base,
    content: { ...base.content, blocks },
    images: images([...base.images.slots, slotImage(slot.id, blockId, { image_id: 61, ...picture })]),
  };
};

/** Stored pictures answer a small JPEG, shown as `blob:img-<id>`. */
function stubPictures() {
  const mocked = globalThis.fetch;
  const urls = new Map<Blob, string>();
  vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
    const id = /\/api\/worksheets\/\d+\/images\/(\d+)$/.exec(String(input))?.[1];
    if (id === undefined) return mocked(input, init);
    await mocked(input, init);
    const blob = new Blob(["jpeg"], { type: "image/jpeg" });
    urls.set(blob, `blob:img-${id}`);
    return { ok: true, status: 200, blob: async () => blob, headers: { get: () => null } } as unknown as Response;
  });
  vi.stubGlobal(
    "URL",
    Object.assign(URL, { createObjectURL: (b: Blob) => urls.get(b) ?? "blob:unknown", revokeObjectURL: vi.fn() }),
  );
}

/** The editor shows 「正在確認登入狀態…」 first: wait for the block's region before using it. */
const region = async (name: string) => within(await screen.findByRole("region", { name: `區塊 ${name}` }));

/** Opens a block's 「更多…」 menu, clicks 「加一張圖」, and waits for the dialog. */
async function openAddPicture(user: ReturnType<typeof userEvent.setup>, regionName: string) {
  const area = await region(regionName);
  await user.click(area.getByRole("button", { name: /更多/ }));
  // The menu's items are plain buttons (className "popover-item"), not menuitems.
  const item = await screen.findByRole("button", { name: /加一張圖/ });
  await user.click(item);
  return screen.findByRole("dialog", { name: `在 ${regionName} 區 加一張圖` });
}

beforeEach(() => {
  signIn();
  worksheetConfig.pollMs = 20;
  autosaveConfig.delayMs = 20;
});
afterEach(() => {
  vi.unstubAllGlobals();
});

describe("「加一張圖」", () => {
  it("上傳我的圖 sends the file and the caption, then the dialog closes", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: wsState(),
      [`POST ${UPLOAD}`]: () => withNewSlot(wsState(), "b1", { source: "upload" }),
    });
    stubPictures();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const dialog = await openAddPicture(user, "A");
    expect(within(dialog).getByRole("radio", { name: "上傳我的圖" })).toBeChecked();

    const file = new File([new Uint8Array([137, 80, 78, 71])], "map.png", { type: "image/png" });
    await user.upload(within(dialog).getByLabelText("選擇圖片"), file);
    await user.type(within(dialog).getByLabelText("圖說（印在圖下方，可不填）"), "Talk about the trip.");
    await user.click(within(dialog).getByRole("button", { name: "加上去" }));

    await waitFor(() => expect(api.callsTo("POST", UPLOAD)).toHaveLength(1));
    const sent = api.fetchMock.mock.calls.find(([url]) => String(url).endsWith("/pictures/upload"))?.[1]?.body;
    expect(sent).toBeInstanceOf(FormData);
    expect((sent as FormData).get("file")).toBe(file);
    expect((sent as FormData).get("caption")).toBe("Talk about the trip.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("請 Manna 畫 sends the description as JSON, then the dialog closes", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: wsState(),
      [`POST ${DRAW}`]: () => withNewSlot(wsState(), "b1", { status: "queued", image_id: null }),
    });
    stubPictures();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const dialog = await openAddPicture(user, "A");
    await user.click(within(dialog).getByRole("radio", { name: "請 Manna 畫" }));
    await user.type(within(dialog).getByRole("textbox", { name: "要畫什麼" }), "兩位學生在教室裡看著一張地圖討論");
    await user.type(within(dialog).getByLabelText("圖說（印在圖下方，可不填）"), "Talk about the trip.");
    await user.click(within(dialog).getByRole("button", { name: "加上去" }));

    await waitFor(() =>
      expect(api.lastBody("POST", DRAW)).toEqual({
        description: "兩位學生在教室裡看著一張地圖討論",
        caption: "Talk about the trip.",
      }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("checks before sending: no file, and an empty description", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: wsState(),
      [`POST ${UPLOAD}`]: () => withNewSlot(wsState(), "b1"),
      [`POST ${DRAW}`]: () => withNewSlot(wsState(), "b1"),
    });
    stubPictures();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const dialog = await openAddPicture(user, "A");

    await user.click(within(dialog).getByRole("button", { name: "加上去" }));
    expect(await within(dialog).findByText("請選擇要上傳的圖片。")).toBeInTheDocument();
    expect(api.callsTo("POST", UPLOAD)).toHaveLength(0);

    await user.click(within(dialog).getByRole("radio", { name: "請 Manna 畫" }));
    await user.click(within(dialog).getByRole("button", { name: "加上去" }));
    expect(await within(dialog).findByText("請寫一句要畫什麼。")).toBeInTheDocument();
    expect(api.callsTo("POST", DRAW)).toHaveLength(0);
  });

  it("a refusal from the server is shown in the dialog, which stays open", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: wsState(),
      [`POST ${UPLOAD}`]: respond(409, {
        error: {
          code: "conflict",
          message: "這一區已經有 2 個圖片位置了；可以在原本的圖上按「重畫」或「換成我的圖」。",
        },
      }),
    });
    stubPictures();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const dialog = await openAddPicture(user, "A");

    const file = new File([new Uint8Array([137, 80, 78, 71])], "map.png", { type: "image/png" });
    await user.upload(within(dialog).getByLabelText("選擇圖片"), file);
    await user.click(within(dialog).getByRole("button", { name: "加上去" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("已經有 2 個圖片位置了");
    expect(api.callsTo("POST", UPLOAD)).toHaveLength(1);
    expect(screen.getByRole("dialog", { name: "在 A 區 加一張圖" })).toBeInTheDocument();
  });

  it("with pictures off, the dialog has no 請 Manna 畫 and says so", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: wsState({ images: images(initialImages().slots, { enabled: false }) }),
    });
    stubPictures();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const dialog = await openAddPicture(user, "A");
    expect(within(dialog).queryByRole("radio", { name: "請 Manna 畫" })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("radio", { name: "上傳我的圖" })).not.toBeInTheDocument();
    expect(within(dialog).getByText("這個環境沒有開啟 AI 產圖，可以上傳自己的圖。")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("選擇圖片")).toBeInTheDocument();
  });

  it("a block that already has two slots only explains", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/worksheets": [],
      [`GET ${WS}`]: wsState(),
    });
    stubPictures();
    const user = userEvent.setup();
    renderApp("/worksheets/5");
    const dialog = await openAddPicture(user, "B");
    expect(
      within(dialog).getByText(/這一區已經有 2 個圖片位置了。可以在原本的圖上按「重畫」或「換成我的圖」。/),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "加上去" })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "知道了" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "在 B 區 加一張圖" })).not.toBeInTheDocument());
  });
});
