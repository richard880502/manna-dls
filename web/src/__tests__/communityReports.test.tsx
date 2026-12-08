// 回報 (docs/COMMUNITY.md「回報」): the report dialog on a worksheet preview and a resource, and the
// PI's 有回報 list. The server is mocked from the contract.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { AdminCommunityPost, CommunityCard, CommunityPreview, ResourceCard, ResourceDetail } from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, piTeacher, renderApp, signIn } from "../test/mockApi";

const sheet = wsSheet("student", { title: "The Umbrella Stand", level: "standard", version_code: null, blocks: [] });
const NOTE = "點開是別的網站";

const card = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id: 11, title: "雨傘架的故事", owner_name: "一位老師", shared_at: "2026-11-20T08:00:00Z", saves: 2, remixes: 1,
  is_mine: false, saved: false, allow_remix: true, output: "worksheet", levels: ["standard"], has_note: false,
  cover: sheet, ...overrides,
});
const resource = (overrides: Partial<ResourceCard> = {}): ResourceCard => ({
  id: 51, title: "光合作用影片", owner_name: "一位老師", shared_at: "2026-12-01T08:00:00Z", saves: 4,
  is_mine: false, saved: false, excerpt: "上課前放三分鐘。", links: [], images: [], ...overrides,
});
const page = <T,>(items: T[]) => ({ items, total: items.length, limit: 24, offset: 0 });
const on = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes({ community_enabled: true, community_resources_enabled: true }),
  "GET /api/community/worksheets": page([card()]),
  "GET /api/community/saves": page([]),
  "GET /api/community/mine": page([]),
  "GET /api/community/resources": page([resource()]),
  "GET /api/community/resources/saves": page([]),
  "GET /api/community/resources/mine": page([]),
  ...extra,
});
const detail = (c: ResourceCard): ResourceDetail => ({ ...c, body: "內容", shared: true, hidden: false });

describe("回報: teachers", () => {
  it("reports a resource with a reason and an optional note, and says who reads it", async () => {
    signIn();
    const api = mockApi(
      on({
        "GET /api/community/resources/51": detail(resource()),
        "POST /api/community/resources/51/report": { reported: true, already: false },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "打開：光合作用影片" }));
    const detailDialog = await screen.findByRole("dialog", { name: "光合作用影片" });
    await user.click(within(detailDialog).getByRole("button", { name: "回報" }));
    const dialog = await screen.findByRole("region", { name: "回報這則分享" });
    expect(within(dialog).getByText(/作者不會知道是誰回報的/)).toBeInTheDocument();
    // A reason is needed before anything is sent.
    await user.click(within(dialog).getByRole("button", { name: "送出回報" }));
    expect(await within(dialog).findByText("請先選一個原因。")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/community/resources/51/report")).toHaveLength(0);
    await user.click(within(dialog).getByRole("radio", { name: /連結打不開/ }));
    await user.type(within(dialog).getByRole("textbox", { name: /補充說明/ }), NOTE);
    await user.click(within(dialog).getByRole("button", { name: "送出回報" }));
    expect(await within(dialog).findByText(/已經送給主持人/)).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/community/resources/51/report")).toEqual({ reason: "broken_link", note: NOTE });
  });

  it("reports a worksheet from its preview, without a note", async () => {
    signIn();
    const { cover: _cover, has_note: _note, ...meta } = card();
    const p: CommunityPreview = { ...meta, level: "standard", sheet, note: "", links: [], images: [], blocks: [] };
    const api = mockApi(
      on({
        "GET /api/community/worksheets/11": p,
        "POST /api/community/worksheets/11/report": { reported: true, already: true },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "預覽：雨傘架的故事" }));
    const preview = await screen.findByRole("dialog");
    await user.click(await within(preview).findByRole("button", { name: "回報" }));
    const dialog = await screen.findByRole("region", { name: "回報這則分享" });
    await user.click(within(dialog).getByRole("radio", { name: /可能侵犯著作權/ }));
    await user.click(within(dialog).getByRole("button", { name: "送出回報" }));
    // A repeat is answered like a first report.
    expect(await within(dialog).findByText(/已經送給主持人/)).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/community/worksheets/11/report")).toEqual({ reason: "copyright" });
  });

  it("has no 回報 on your own resource", async () => {
    signIn();
    const mineCard = resource({ is_mine: true, owner_name: "T-2026-007" });
    mockApi(on({ "GET /api/community/resources": page([mineCard]), "GET /api/community/resources/51": detail(mineCard) }));
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "打開：光合作用影片" }));
    const dialog = await screen.findByRole("dialog", { name: "光合作用影片" });
    expect(await within(dialog).findByText(/這是你分享的資源/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "回報" })).toBeNull();
  });
});

describe("回報: the PI", () => {
  const NONE = { reports_open: 0, report_reasons: { broken_link: 0, inappropriate: 0, copyright: 0 }, last_reported_at: null };
  const admin = (extra: Record<string, unknown> = {}) => ({
    ...baseRoutes({ community_enabled: true, community_resources_enabled: true }),
    "GET /api/me": piTeacher,
    "GET /api/admin/community-settings": { enabled: true, resources_enabled: true },
    "GET /api/admin/ai-model": {
      active: { provider: "fake", model: "fake", effort: "low", timeout_secs: 60 },
      source: "env", changed_by: null, changed_at: null,
      env_default: { provider: "fake", model: "fake", effort: "low", timeout_secs: 60 },
      providers: [], efforts: ["low"], timeout_range: { min: 30, max: 900 },
    },
    "GET /api/admin/settings": { route_choice_enabled: true },
    "GET /api/admin/memory-settings": { enabled: false, graph_enabled: false },
    "GET /api/admin/memory-index": { pending: 0, failed: 0 },
    ...extra,
  });
  const reported = (id: number, title: string): AdminCommunityPost => ({
    post_id: id, kind: "resource", worksheet_id: null, title, research_id: "T-2026-008", name: "name",
    shared_at: "2026-12-02T08:00:00Z", hidden: false, hidden_at: null,
    reports_open: 2, report_reasons: { broken_link: 1, inappropriate: 0, copyright: 1 },
    last_reported_at: "2026-12-03T08:00:00Z",
  });

  it("lists reported posts, shows who said what, and dismisses or hides them", async () => {
    signIn();
    const posts = [reported(2, "光合作用影片"), reported(3, "另一則")];
    const quiet: AdminCommunityPost = { ...reported(4, "沒人回報"), ...NONE };
    const api = mockApi(
      admin({
        "GET /api/admin/community/posts": (call: { url: string }) =>
          page(call.url.includes("reported=true") ? posts : [...posts, quiet]),
        "GET /api/admin/community/posts/2/reports": {
          items: [
            { id: 1, reason: "broken_link", note: NOTE, research_id: "T-2026-021", status: "open", created_at: "2026-12-03T08:00:00Z" },
            { id: 2, reason: "copyright", note: "", research_id: "T-2026-022", status: "open", created_at: "2026-12-03T07:00:00Z" },
          ],
        },
        "PUT /api/admin/community/posts/2/reports": { id: 2, dismissed: 2 },
        "PUT /api/admin/community/posts/3/hidden": { id: 3, hidden: true },
        "GET /api/community/resources/2": detail(resource({ id: 2, title: "光合作用影片" })),
      }),
    );
    const user = userEvent.setup();
    renderApp("/admin?tab=settings");
    const section = within(await screen.findByRole("region", { name: "社群貼文" }));
    await user.click(section.getByRole("button", { name: "有回報" }));
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("reported=true"));
    const list = within(await section.findByRole("list", { name: "社群貼文" }));
    expect(list.queryByText(/沒人回報/)).toBeNull();
    expect(list.getAllByText(/2 則回報：連結打不開 1、可能侵犯著作權 1/)).toHaveLength(2);

    await user.click(list.getByRole("button", { name: "看回報：光合作用影片（T-2026-008）" }));
    const reports = within(await list.findByRole("list", { name: "這則貼文的回報" }));
    expect(reports.getByText(/T-2026-021・連結打不開/)).toBeInTheDocument();
    expect(reports.getByText(`說明：${NOTE}`)).toBeInTheDocument();

    // 查看 opens the post as a teacher sees it, with nothing to save or report.
    await user.click(list.getByRole("button", { name: "查看：光合作用影片（T-2026-008）" }));
    const view = await screen.findByRole("dialog", { name: "光合作用影片" });
    expect(await within(view).findByText("內容")).toBeInTheDocument();
    expect(within(view).queryByRole("button", { name: "收藏" })).toBeNull();
    expect(within(view).queryByRole("button", { name: "回報" })).toBeNull();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    await user.click(list.getByRole("button", { name: "不處理：光合作用影片（T-2026-008）" }));
    await waitFor(() => expect(list.queryByText(/光合作用影片/)).toBeNull());
    expect(api.lastBody("PUT", "/api/admin/community/posts/2/reports")).toEqual({ action: "dismiss" });

    await user.click(list.getByRole("button", { name: "隱藏：另一則（T-2026-008）" }));
    await waitFor(() => expect(section.queryByText(/另一則/)).toBeNull());
    expect(api.lastBody("PUT", "/api/admin/community/posts/3/hidden")).toEqual({ hidden: true });
    expect(await section.findByText("沒有等著處理的回報。")).toBeInTheDocument();
  });
});
