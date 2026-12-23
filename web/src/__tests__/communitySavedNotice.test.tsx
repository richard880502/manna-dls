// 「已收藏」 (#646): said once the server has accepted a save, from a tile, the preview or a
// resource; not for a refused save or one taken back; gone after 3 seconds.
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { CommunityCard, CommunityPreview, ResourceCard } from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const sheet = wsSheet("student", { title: "The Umbrella Stand", level: "standard", version_code: null, blocks: [] });

const card: CommunityCard = {
  id: 11,
  title: "雨傘架的故事",
  owner_name: "T-2026-007",
  shared_at: "2026-11-20T08:00:00Z",
  saves: 2,
  remixes: 1,
  is_mine: false,
  saved: false,
  allow_remix: true,
  output: "worksheet",
  levels: ["standard"],
  has_note: false,
  cover: sheet,
};

const resource: ResourceCard = {
  id: 41,
  title: "繪本共讀",
  owner_name: "林老師",
  shared_at: "2026-11-21T08:00:00Z",
  saves: 0,
  is_mine: false,
  saved: false,
  excerpt: "先看封面。",
  links: [],
  images: [],
};

const { cover: _cover, has_note: _note, ...meta } = card;
const preview: CommunityPreview = { ...meta, level: "standard", sheet, blocks: [], note: "", links: [], images: [] };

const SAVE = "POST /api/community/worksheets/11/save";
const on = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true, community_resources_enabled: true }),
  "GET /api/community/worksheets": { items: [card], total: 1, limit: 24, offset: 0 },
  "GET /api/community/worksheets/11": preview,
  "GET /api/community/resources": { items: [resource], total: 1, limit: 24, offset: 0 },
  [SAVE]: { id: 11, saved: true },
  "DELETE /api/community/worksheets/11/save": { id: 11, saved: false },
  ...extra,
});

const notice = () => screen.queryByText("已收藏");
const grid = async () => within(await screen.findByRole("list", { name: "分享的學習單" }));

afterEach(() => vi.useRealTimers());

describe("社群: 「已收藏」 (#646)", () => {
  it("says so from a tile only once the server has answered", async () => {
    signIn();
    let answer: (value: unknown) => void = () => {};
    mockApi(on({ [SAVE]: () => new Promise((resolve) => (answer = resolve)) }));
    const user = userEvent.setup();
    renderApp("/community");
    const list = await grid();
    await user.click(list.getByRole("button", { name: "收藏" }));
    expect(list.getByRole("button", { name: "收藏", pressed: true })).toBeInTheDocument();
    expect(notice()).toBeNull();
    await act(async () => answer({ id: 11, saved: true }));
    expect((await screen.findByText("已收藏")).closest("[role=status]")).not.toBeNull();
  });

  it("says nothing when the save is refused", async () => {
    signIn();
    mockApi(on({ [SAVE]: respond(500, { error: { code: "boom", message: "收藏失敗了。" } }) }));
    const user = userEvent.setup();
    renderApp("/community");
    await user.click((await grid()).getByRole("button", { name: "收藏" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("收藏失敗了。");
    expect(notice()).toBeNull();
  });

  it("says nothing when a save is taken back", async () => {
    signIn();
    const api = mockApi(on({ "GET /api/community/worksheets": { items: [{ ...card, saved: true }], total: 1 } }));
    const user = userEvent.setup();
    renderApp("/community");
    const list = await grid();
    await user.click(list.getByRole("button", { name: "收藏", pressed: true }));
    await act(async () => {});
    expect(api.callsTo("DELETE", "/api/community/worksheets/11/save")).toHaveLength(1);
    expect(notice()).toBeNull();
  });

  it("goes at once when the save is taken back", async () => {
    signIn();
    mockApi(on());
    const user = userEvent.setup();
    renderApp("/community");
    const list = await grid();
    await user.click(list.getByRole("button", { name: "收藏" }));
    expect(await screen.findByText("已收藏")).toBeInTheDocument();
    await user.click(list.getByRole("button", { name: "收藏", pressed: true }));
    await waitFor(() => expect(notice()).toBeNull());
  });

  it("goes after 3 seconds, counted again from a second save", async () => {
    signIn();
    mockApi(on());
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTimeAsync });
    renderApp("/community");
    const list = await grid();
    const press = () => user.click(list.getByRole("button", { name: "收藏" }));
    await press();
    expect(await screen.findByText("已收藏")).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(2_000));
    // Taken back and saved again while the first notice is still up.
    await press();
    await press();
    await act(() => vi.advanceTimersByTimeAsync(2_000));
    expect(notice()).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(1_500));
    expect(notice()).toBeNull();
  });

  it("says so for a save in the preview dialog", async () => {
    signIn();
    mockApi(on());
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "收藏" }));
    expect(await screen.findByText("已收藏")).toBeInTheDocument();
  });

  it("says so for a saved resource", async () => {
    signIn();
    mockApi(on({ "POST /api/community/resources/41/save": { id: 41, saved: true } }));
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "收藏" }));
    expect(await screen.findByText("已收藏")).toBeInTheDocument();
  });
});
