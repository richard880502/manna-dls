// 「這是哪個單元的？」 where a 備課對話 starts, on the home page and on 更多設定: optional, kept from
// the one to the other, and sent only when a listed unit is picked.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emptyHomeDraft, saveHomeDraft } from "../lib/longMaterial";
import { beforeEach, describe, expect, it } from "vitest";
import { prepSession } from "../test/fixtures/prep";
import { baseRoutes, mockApi, renderApp, respond, signIn, unitWith } from "../test/mockApi";

const PICK = "這是哪個單元的？（可以不選）";
const SESSIONS = "/api/prep-sessions";

const units = [
  unitWith({ id: 1, title: "倒裝句單元", last_activity_at: "2026-11-01T08:00:00Z" }),
  unitWith({ id: 2, title: "假設語氣", last_activity_at: "2026-11-20T08:00:00Z" }),
];

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  "GET /api/units": units,
  [`POST ${SESSIONS}`]: prepSession([]),
  [`GET ${SESSIONS}/7`]: prepSession([]),
  ...extra,
});

const pick = () => screen.findByRole("combobox", { name: PICK });
const asks = () => screen.queryByRole("combobox", { name: PICK });
const box = () => screen.getByRole("textbox", { name: "給 Manna 的要求" });
const tile = (name: string) => screen.getByRole("radio", { name });
/** 「Manna 幫我設計」 with a pasted text and the words: a card is the only way into the box (#288). */
async function startDesign(user: ReturnType<typeof userEvent.setup>, text: string) {
  await user.click(await screen.findByRole("radio", { name: "Manna 幫我設計" }));
  await user.click(screen.getByRole("button", { name: "附上文章" }));
  await user.click(within(screen.getByRole("group", { name: "附上文章" })).getByRole("button", { name: "貼上文字" }));
  const dialog = within(await screen.findByRole("dialog"));
  await user.type(dialog.getByRole("textbox", { name: /內容|文字|課文/ }), "Bees help plants grow.");
  await user.click(dialog.getByRole("button", { name: /^(加入|附上|用這段|確定)/ }));
  await user.type(box(), text);
}

beforeEach(() => signIn());

describe("「這是哪個單元的？」", () => {
  it("is asked on the home page, with the unit worked on last first, and nothing is sent unpicked", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await startDesign(user, "怎麼讓學生開口？");
    const select = await pick();
    expect(select).toHaveValue("");
    expect([...select.querySelectorAll("option")].map((o) => o.textContent)).toEqual(["不選", "假設語氣", "倒裝句單元"]);
    expect(select).toHaveAccessibleDescription("選了單元，Manna 設計學習單時會參考你寫的單元想法。");

    await user.click(screen.getByRole("button", { name: "送出" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).not.toHaveProperty("unit_id");
  });

  it("sends the picked unit with the conversation", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await startDesign(user, "怎麼讓學生開口？");
    await user.selectOptions(await pick(), "倒裝句單元");
    await user.click(screen.getByRole("button", { name: "送出" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ entry: "home", kind: "worksheet", unit_id: 1 });
  });

  it("is not asked where no worksheet comes of it: 逐步設計 and a 課堂活動", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    // With 「Manna 幫我設計」 the question is there (so the units have loaded) ...
    await user.click(await screen.findByRole("radio", { name: "Manna 幫我設計" }));
    expect(await pick()).toBeInTheDocument();
    await waitFor(() => expect(api.callsTo("GET", "/api/units")).toHaveLength(1));
    // 逐步設計 asks for its unit itself.
    await user.click(tile("我想逐步設計"));
    expect(asks()).not.toBeInTheDocument();
  });

  it("shows nothing when there are no units", async () => {
    mockApi(routes({ "GET /api/units": [] }));
    renderApp("/");
    await screen.findByText("還沒有單元。");
    expect(asks()).not.toBeInTheDocument();
  });

  it("goes along to 更多設定, which sends it too", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await user.click(await screen.findByRole("radio", { name: "Manna 幫我設計" }));
    await user.selectOptions(await pick(), "倒裝句單元");
    await user.click(screen.getByRole("link", { name: /更多設定/ }));
    await screen.findByRole("textbox", { name: "文章或主題" });
    expect(await pick()).toHaveValue("1");

    await user.type(screen.getByRole("textbox", { name: "文章或主題" }), "Bees are busy.");
    await user.type(screen.getByRole("textbox", { name: "內容目標（選填）" }), "目標");
    await user.click(screen.getByRole("button", { name: "產生" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ entry: "create", kind: "worksheet", unit_id: 1 });
  });

  it("is not asked on the activity page, which makes no worksheet", async () => {
    mockApi(routes());
    renderApp("/create/activity");
    await screen.findByRole("textbox", { name: "文章或主題" });
    await screen.findByRole("combobox", { name: "班級／程度" });
    expect(asks()).not.toBeInTheDocument();
  });

  it.each([
    ["is still coming", () => new Promise(() => {})],
    ["did not come", () => respond(500, { error: { code: "internal", message: "讀取失敗" } })],
  ])("keeps the pick while the unit list %s: 更多設定 carries it and sends it", async (_, list) => {
    const api = mockApi(routes({ "GET /api/units": list }));
    const user = userEvent.setup();
    saveHomeDraft("default", { ...emptyHomeDraft(), unitId: 1 });
    renderApp("/");
    await user.click(await screen.findByRole("radio", { name: "Manna 幫我設計" }));
    await user.click(screen.getByRole("link", { name: /更多設定/ }));
    await user.type(await screen.findByRole("textbox", { name: "文章或主題" }), "Bees are busy.");
    await user.type(screen.getByRole("textbox", { name: "內容目標（選填）" }), "目標");
    await user.click(screen.getByRole("button", { name: "產生" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ entry: "create", unit_id: 1 });
  });

  it("sends the kept pick from the home page while the unit list is still coming", async () => {
    const api = mockApi(routes({ "GET /api/units": () => new Promise(() => {}) }));
    const user = userEvent.setup();
    saveHomeDraft("default", { ...emptyHomeDraft(), text: "怎麼讓學生開口？", unitId: 1 });
    renderApp("/");
    await user.click(await screen.findByRole("button", { name: "送出" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({ entry: "home", unit_id: 1 });
  });

  it("forgets a kept pick of a unit that is gone", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    // The box as it was left (回上一步), naming a unit deleted since.
    saveHomeDraft("default", { ...emptyHomeDraft(), text: "怎麼讓學生開口？", unitId: 99 });
    renderApp("/");
    expect(await pick()).toHaveValue("");
    expect(box()).toHaveValue("怎麼讓學生開口？");
    await user.click(screen.getByRole("button", { name: "送出" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    expect(api.lastBody("POST", SESSIONS)).not.toHaveProperty("unit_id");
  });
});
