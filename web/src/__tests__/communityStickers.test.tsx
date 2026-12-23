// 貼紙 (docs/COMMUNITY.md「貼紙」): preset stickers on a shared worksheet, given from the preview or
// offered after 拿來改. The server is mocked from the contract.
import { fireEvent, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityCard, CommunityPreview } from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, signIn } from "../test/mockApi";

const sheet = wsSheet("student", { title: "The Umbrella Stand", level: "standard", version_code: null, blocks: [] });
const card = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id: 11, title: "雨傘架的故事", owner_name: "一位老師", shared_at: "2026-11-20T08:00:00Z", saves: 2, remixes: 1,
  stickers: 3, my_sticker: null, is_mine: false, saved: false, allow_remix: true, output: "worksheet",
  levels: ["standard"], has_note: false, cover: sheet, ...overrides,
});
const preview = (c: CommunityCard): CommunityPreview => ({
  ...c, level: "standard", sheet, blocks: [], note: "", links: [], images: [], resources: [],
});
const page = <T,>(items: T[]) => ({ items, total: items.length, limit: 24, offset: 0 });
const on = (c: CommunityCard, extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true, community_resources_enabled: true }),
  "GET /api/community/worksheets": page([c]),
  "GET /api/community/saves": page([]),
  "GET /api/community/mine": page([]),
  [`GET /api/community/worksheets/${c.id}`]: preview(c),
  ...extra,
});

describe("貼紙", () => {
  it("shows the count on the tile and gives, changes and takes back a sticker from the preview", async () => {
    signIn();
    const api = mockApi(
      on(card(), {
        "PUT /api/community/worksheets/11/sticker": { id: 11, my_sticker: "thank_you", stickers: 4 },
        "DELETE /api/community/worksheets/11/sticker": { id: 11, my_sticker: null, stickers: 3 },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    expect(await screen.findByLabelText("3 張貼紙")).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    const row = await within(dialog).findByRole("group", { name: "送一張貼紙給作者" });
    await user.click(within(row).getByRole("button", { name: "謝謝分享" }));
    expect(api.lastBody("PUT", "/api/community/worksheets/11/sticker")).toEqual({ sticker: "thank_you" });
    expect(await within(row).findByRole("button", { name: "謝謝分享", pressed: true })).toBeInTheDocument();
    expect(await within(dialog).findByLabelText("4 張貼紙")).toBeInTheDocument();
    // Pressing the chosen one again takes it back.
    await user.click(within(row).getByRole("button", { name: "謝謝分享", pressed: true }));
    expect(api.callsTo("DELETE", "/api/community/worksheets/11/sticker")).toHaveLength(1);
    expect(await within(dialog).findByLabelText("3 張貼紙")).toBeInTheDocument();
  });

  it("does not offer stickers on your own work", async () => {
    signIn();
    mockApi(on(card({ is_mine: true, owner_name: "T-ME" })));
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    expect(await within(dialog).findByLabelText("3 張貼紙")).toBeInTheDocument();
    expect(within(dialog).queryByRole("group", { name: "送一張貼紙給作者" })).not.toBeInTheDocument();
  });

  it("offers a sticker after 拿來改 and can be skipped", async () => {
    signIn();
    const api = mockApi(
      on(card(), {
        "POST /api/community/worksheets/11/remix": { worksheet_id: 77 },
        "PUT /api/community/worksheets/11/sticker": { id: 11, my_sticker: "so_useful", stickers: 4 },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    await user.click(await within(dialog).findByRole("button", { name: "整份拿來改" }));
    const offer = await screen.findByRole("dialog", { name: "已放進你的作品" });
    expect(within(offer).getByText(/不會知道是誰送的/)).toBeInTheDocument();
    await user.click(within(offer).getByRole("button", { name: "好用" }));
    expect(api.lastBody("PUT", "/api/community/worksheets/11/sticker")).toEqual({ sticker: "so_useful" });
  });

  it("disables 不用了 while the sticker is being sent", async () => {
    signIn();
    const api = mockApi(
      on(card(), {
        "POST /api/community/worksheets/11/remix": { worksheet_id: 77 },
        "PUT /api/community/worksheets/11/sticker": { id: 11, my_sticker: "so_useful", stickers: 4 },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    await user.click(await within(dialog).findByRole("button", { name: "整份拿來改" }));
    const offer = await screen.findByRole("dialog", { name: "已放進你的作品" });
    const skip = within(offer).getByRole("button", { name: "不用了，去看副本" });
    expect(skip).toBeEnabled();
    // The send is in flight: fireEvent, so the check runs before the mocked reply lands.
    fireEvent.click(within(offer).getByRole("button", { name: "好用" }));
    expect(within(offer).getByRole("button", { name: "不用了，去看副本" })).toBeDisabled();
    expect(api.callsTo("PUT", "/api/community/worksheets/11/sticker")).toHaveLength(1);
  });

  it("skipping the offer sends nothing", async () => {
    signIn();
    const api = mockApi(on(card(), { "POST /api/community/worksheets/11/remix": { worksheet_id: 77 } }));
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog", { name: "雨傘架的故事" });
    await user.click(await within(dialog).findByRole("button", { name: "整份拿來改" }));
    const offer = await screen.findByRole("dialog", { name: "已放進你的作品" });
    await user.click(within(offer).getByRole("button", { name: "不用了，去看副本" }));
    expect(api.callsTo("PUT", "/api/community/worksheets/11/sticker")).toHaveLength(0);
  });
});
