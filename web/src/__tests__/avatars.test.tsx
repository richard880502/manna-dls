// 大頭貼: a preset or an uploaded picture, chosen in 個人設定 (the camera on her card at the top) and
// saved at once (the account is read again right after, so the previews never show a stale face). The same face is drawn
// next to a named owner in the community; 「一位老師」 never gets one.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CommunityCard, WsSheet } from "../api/types";
import { Avatar } from "../components/avatar/Avatar";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, signIn, teacher, type MockCall } from "../test/mockApi";

const sheet = (): WsSheet => wsSheet("student", {
  title: "雨傘架的故事",
  level: "standard",
  version_code: null,
  blocks: [],
});

const card = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id: 11,
  title: "雨傘架的故事",
  owner_name: "T-2026-007",
  owner_key: "k1",
  owner_avatar: { preset: "leaf" },
  shared_at: "2026-11-20T08:00:00Z",
  saves: 2,
  remixes: 1,
  is_mine: false,
  saved: false,
  allow_remix: true,
  output: "worksheet",
  levels: ["standard"],
  has_note: false,
  cover: sheet(),
  ...overrides,
});

const page = (items: CommunityCard[]) => ({ items, total: items.length, limit: 24, offset: 0 });

/** 個人設定 keeps the picker folded under her 大頭貼, which is one button named 換大頭貼. */
async function openPicker(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "換大頭貼" }));
}

/**
 * 個人設定 with the community on (大頭貼 is only offered then). The account keeps the 大頭貼 the picker last saved, so reading it
 * again after a save gives the new one, as the server does.
 */
const settings = (start: { avatar_preset?: string | null; avatar_image?: string | null } = {}) => {
  let face = { avatar_preset: start.avatar_preset ?? null, avatar_image: start.avatar_image ?? null };
  return {
    ...baseRoutes({ community_enabled: true }),
    "GET /api/me/setup": { dismissed: false, items: [] },
    "GET /api/me": () => ({ ...teacher, ...face }),
    "GET /api/community/my-card": {
      research_id: "T-2026-001",
      public_name: null,
      card_key: "c1",
      avatar: null,
      intro: "", show_intro: false, stage: "", show_stage: false, subject: "", show_subject: false,
      show_years: false, years: null, tags: [], hidden: false, text_shown: true,
    },
    "PUT /api/me/avatar": (call: MockCall) => {
      const preset = (call.body as { preset: string | null }).preset;
      face = { avatar_preset: preset, avatar_image: null };
      return { avatar: preset ? { preset } : null };
    },
    "POST /api/me/avatar": () => {
      face = { avatar_preset: null, avatar_image: "v1" };
      return { avatar: { image: "v1" } };
    },
  };
};

describe("個人設定: 大頭貼", () => {
  it("picking a preset saves it, reads the account again and marks the button", async () => {
    signIn();
    const api = mockApi(settings());
    const user = userEvent.setup();
    renderApp("/settings");
    await openPicker(user);

    const sun = await screen.findByRole("button", { name: "太陽" });
    expect(sun).toHaveAttribute("aria-pressed", "false");
    await user.click(sun);

    await waitFor(() => expect(api.lastBody("PUT", "/api/me/avatar")).toEqual({ preset: "sun" }));
    // The picker saves first and then reads the account, so the new face shows up everywhere.
    await waitFor(() => expect(api.callsTo("GET", "/api/me").length).toBeGreaterThan(1));
    await waitFor(() => expect(sun).toHaveAttribute("aria-pressed", "true"));
    // Her card at the top and the account menu's button both show it now.
    const faces = screen.getAllByRole("img", { name: "T-2026-001的大頭貼" });
    expect(faces.length).toBeGreaterThanOrEqual(2);
    expect(faces.every((face) => face.tagName.toLowerCase() === "svg")).toBe(true);
  });

  it("uploads a picture as multipart form data", async () => {
    signIn();
    const api = mockApi(settings());
    const user = userEvent.setup();
    renderApp("/settings");
    await openPicker(user);

    const file = new File(["x"], "me.png", { type: "image/png" });
    await user.upload(await screen.findByLabelText("上傳圖片"), file);

    await waitFor(() => expect(api.callsTo("POST", "/api/me/avatar")).toHaveLength(1));
    await waitFor(() => expect(api.callsTo("GET", "/api/me").length).toBeGreaterThan(1));
  });

  it("removes the 大頭貼 with a null preset", async () => {
    signIn();
    const api = mockApi(settings({ avatar_preset: "leaf" }));
    const user = userEvent.setup();
    renderApp("/settings");
    await openPicker(user);

    await user.click(await screen.findByRole("button", { name: "移除大頭貼" }));

    await waitFor(() => expect(api.lastBody("PUT", "/api/me/avatar")).toEqual({ preset: null }));
    await waitFor(() => expect(api.callsTo("GET", "/api/me").length).toBeGreaterThan(1));
  });
});

describe("社群: the owner's 大頭貼", () => {
  it("a named owner's tile shows her face; 「一位老師」 shows none", async () => {
    signIn();
    mockApi({
      ...baseRoutes({ community_enabled: true }),
      "GET /api/community/worksheets": page([
        card(),
        card({ id: 12, owner_name: "一位老師", owner_key: null, owner_avatar: null }),
      ]),
      "GET /api/community/saves": page([]),
      "GET /api/community/mine": { items: [], total: 0, limit: 24, offset: 0 },
    });
    renderApp("/community");

    const link = await screen.findByRole("link", { name: /T-2026-007/ });
    expect(link.getAttribute("href")).toBe("/community/teachers/k1");
    expect(within(link).getByRole("img", { name: "T-2026-007的大頭貼" }).tagName.toLowerCase()).toBe("svg");
    // Only the named owner has a face on this page.
    expect(screen.getAllByRole("img", { name: /的大頭貼/ })).toHaveLength(1);
  });
});

describe("Avatar without a picture", () => {
  it("shows the first letter of a name", () => {
    const { container } = render(<Avatar name="小林老師" avatar={null} />);
    expect(container.textContent).toBe("小");
    expect(container.querySelector(".is-blank")).toBeNull();
  });

  it("shows a plain figure, not punctuation, when the name has no letter first (#317)", () => {
    // Without a 公開名稱 a caller may pass a placeholder like 「（還沒有公開名稱）」: no 「（」 face.
    for (const name of ["（還沒有公開名稱）", "", "  "]) {
      const { container, unmount } = render(<Avatar name={name} avatar={null} />);
      expect(container.textContent).toBe("");
      expect(container.querySelector(".avatar.is-blank svg")).not.toBeNull();
      unmount();
    }
  });
});
