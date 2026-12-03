// 社群貼文與資源 (the second research switch): notes, links and pictures in the share dialog and the
// preview, the 資源 wall and its dialogs, 我的分享 for resources, and the PI's switch and list. The
// server is mocked from the contract (docs/COMMUNITY.md); with the switch off nothing of this shows.
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type {
  CommunityCard,
  CommunityMine,
  CommunityPreview,
  ResourceCard,
  ResourceDetail,
  ResourceMine,
} from "../api/types";
import { wsSheet } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, piTeacher, renderApp, respond, signIn } from "../test/mockApi";

const sheet = wsSheet("student", { title: "The Umbrella Stand", level: "standard", version_code: null, blocks: [] });

const card = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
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
  cover: sheet,
  ...overrides,
});

const mine = (overrides: Partial<CommunityMine> = {}): CommunityMine => ({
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
  cover: sheet,
  ...overrides,
});

const resource = (overrides: Partial<ResourceCard> = {}): ResourceCard => ({
  id: 51,
  title: "光合作用影片",
  owner_name: "一位老師",
  shared_at: "2026-12-01T08:00:00Z",
  saves: 4,
  is_mine: false,
  saved: false,
  excerpt: "上課前放三分鐘，學生很專心。",
  links: [{ url: "https://www.youtube.com/watch?v=abc", label: "三分鐘動畫", kind: "video" }],
  images: [],
  ...overrides,
});

const myResource = (overrides: Partial<ResourceMine> = {}): ResourceMine => ({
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

const on = (extra: Record<string, unknown> = {}, resources = true) => ({
  ...baseRoutes({ community_enabled: true, community_resources_enabled: resources }),
  "GET /api/community/worksheets": page([card()]),
  "GET /api/community/saves": page([]),
  "GET /api/community/mine": page([mine()]),
  "GET /api/community/resources": page([resource()]),
  "GET /api/community/resources/saves": page([]),
  "GET /api/community/resources/mine": page([myResource()]),
  ...extra,
});

const png = () => new File(["x"], "pic.png", { type: "image/png" });

describe("社群貼文: the switch is off", () => {
  it("looks like before: no 分享資源, no 學習單｜資源, no note fields, a share request without notes", async () => {
    signIn();
    const api = mockApi(
      on(
        {
          "PUT /api/worksheets/31/share": {
            id: 31, shared: true, shared_at: "2026-12-03T08:00:00Z", name: "anonymous", allow_remix: true,
          },
        },
        false,
      ),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await screen.findByRole("list", { name: "分享的學習單" });
    expect(screen.queryByRole("button", { name: "分享資源" })).toBeNull();
    expect(screen.queryByRole("group", { name: "看哪一種分享" })).toBeNull();
    await user.click(screen.getByRole("tab", { name: "我的分享" }));
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = await screen.findByRole("dialog", { name: "分享這份學習單" });
    expect(within(dialog).queryByLabelText(/想跟其他老師說的話/)).toBeNull();
    expect(within(dialog).queryByText(/請不要放學生的姓名/)).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({ shared: true, name: "anonymous", allow_remix: true });
    expect(api.calls.filter((c) => c.path.startsWith("/api/community/resources"))).toEqual([]);
    expect(screen.queryByText("我的資源")).toBeNull();
  });
});

describe("社群貼文: the share dialog", () => {
  const state = {
    id: 31, shared: true, shared_at: "2026-12-03T08:00:00Z", name: "anonymous", allow_remix: true,
    post_id: 7, note: "", links: [], images: [],
  };

  it("sends the note and the links, guesses the type from the host and says what not to put in", async () => {
    signIn();
    const api = mockApi(on({ "PUT /api/worksheets/31/share": state }));
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = await screen.findByRole("dialog", { name: "分享這份學習單" });
    expect(within(dialog).getByText("說明、連結和圖片所有老師都看得到，請不要放學生的姓名、照片或成績。")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("想跟其他老師說的話（可以不填）"), "第一節課用，很順。\n第二行");
    await user.click(within(dialog).getByRole("button", { name: "＋ 新增連結" }));
    await user.type(within(dialog).getByLabelText("連結 1 的網址"), "https://youtu.be/xyz");
    expect(within(dialog).getByLabelText("連結 1 的類型")).toHaveValue("video");
    await user.selectOptions(within(dialog).getByLabelText("連結 1 的類型"), "article");
    await user.clear(within(dialog).getByLabelText("連結 1 的網址"));
    await user.type(within(dialog).getByLabelText("連結 1 的網址"), "https://vimeo.com/1");
    // The teacher's own choice of type stays.
    expect(within(dialog).getByLabelText("連結 1 的類型")).toHaveValue("article");
    await user.type(within(dialog).getByLabelText("連結 1 的名稱（可以不填）"), "示範");
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/worksheets/31/share")).toEqual({
      shared: true,
      name: "anonymous",
      allow_remix: true,
      note: "第一節課用，很順。\n第二行",
      links: [{ url: "https://vimeo.com/1", label: "示範", kind: "article" }],
    });
  });

  it("refuses an address that is not http(s) before anything is sent, and allows only five links", async () => {
    signIn();
    const api = mockApi(on({ "PUT /api/worksheets/31/share": state }));
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "＋ 新增連結" }));
    await user.type(within(dialog).getByLabelText("連結 1 的網址"), "javascript:alert(1)");
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("網址要以 http:// 或 https:// 開頭");
    expect(api.callsTo("PUT", "/api/worksheets/31/share")).toHaveLength(0);
    for (let i = 0; i < 4; i++) await user.click(within(dialog).getByRole("button", { name: "＋ 新增連結" }));
    expect(within(dialog).queryByRole("button", { name: "＋ 新增連結" })).toBeNull();
    expect(within(dialog).getAllByRole("group", { name: /^連結 \d$/ })).toHaveLength(5);
  });

  it("uploads a picture pasted into the note at once, and removes it on the server", async () => {
    signIn();
    const api = mockApi(
      on({
        "POST /api/worksheets/31/share/images": { id: 900, width: 40, height: 30 },
        "DELETE /api/community/post-images/900": { ok: true },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.paste(within(dialog).getByLabelText("想跟其他老師說的話（可以不填）"), {
      clipboardData: { files: [png()], items: [], types: ["Files"] },
    });
    await waitFor(() => expect(api.callsTo("POST", "/api/worksheets/31/share/images")).toHaveLength(1));
    const remove = await within(dialog).findByRole("button", { name: "移除圖片 1" });
    await waitFor(() => expect(remove).toBeEnabled());
    await user.click(remove);
    await waitFor(() => expect(within(dialog).queryByRole("button", { name: "移除圖片 1" })).toBeNull());
    expect(api.callsTo("DELETE", "/api/community/post-images/900")).toHaveLength(1);
  });

  it("shows the server's words when a picture is refused, and offers another try", async () => {
    signIn();
    mockApi(
      on({
        "POST /api/worksheets/31/share/images": respond(400, { error: { code: "bad", message: "這張圖片太大了。" } }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = await screen.findByRole("dialog");
    await user.upload(within(dialog).getByLabelText("選擇圖片檔"), png());
    expect(await within(dialog).findByText("這張圖片太大了。")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "再試一次" })).toBeInTheDocument();
  });

  it("rejects a file that is not a picture without asking the server", async () => {
    signIn();
    const api = mockApi(on());
    const user = userEvent.setup({ applyAccept: false });
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("switch", { name: "分享：我的學習單" }));
    const dialog = await screen.findByRole("dialog");
    await user.upload(within(dialog).getByLabelText("選擇圖片檔"), new File(["x"], "a.gif", { type: "image/gif" }));
    expect(await within(dialog).findByText("圖片只能是 PNG、JPEG 或 WebP。")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/worksheets/31/share/images")).toHaveLength(0);
  });
});

describe("社群貼文: the preview and the tiles", () => {
  it("tags a tile that has a note and shows note, links and pictures in the side column", async () => {
    signIn();
    const c = card({ has_note: true });
    const { cover: _cover, ...meta } = c;
    const p: CommunityPreview = {
      ...meta,
      level: "standard",
      sheet,
      note: "第一行\n請看 https://example.org/a。\n<b>不是標籤</b> javascript:alert(1) ftp://example.org/x",
      links: [
        { url: "https://www.youtube.com/watch?v=1", label: "", kind: "video" },
        { url: "javascript:alert(1)", label: "壞連結", kind: "other" },
      ],
      images: [{ id: 5, width: 10, height: 10 }],
      blocks: [],
    };
    mockApi(on({ "GET /api/community/worksheets": page([c]), "GET /api/community/worksheets/11": p }));
    const user = userEvent.setup();
    renderApp("/community");
    const grid = within(await screen.findByRole("list", { name: "分享的學習單" }));
    expect(grid.getByText("有說明")).toBeInTheDocument();
    await user.click(grid.getByRole("button", { name: "預覽：雨傘架的故事" }));
    const dialog = await screen.findByRole("dialog");
    const extras = await within(dialog).findByRole("region", { name: "作者的說明" });
    const inNote = within(extras).getByRole("link", { name: "https://example.org/a" });
    expect(inNote).toHaveAttribute("href", "https://example.org/a");
    expect(inNote).toHaveAttribute("target", "_blank");
    expect(inNote).toHaveAttribute("rel", "noopener noreferrer nofollow");
    // Text stays text: the tag is shown as typed, and only http(s) addresses are links.
    expect(within(extras).getByText(/<b>不是標籤<\/b>/)).toBeInTheDocument();
    expect(extras.querySelector("b")).toBeNull();
    const links = within(extras).getByRole("list", { name: "連結" });
    expect(within(links).getByRole("link", { name: "youtube.com" })).toHaveAttribute("href", "https://www.youtube.com/watch?v=1");
    expect(within(links).queryByText("壞連結")).toBeNull();
    expect(extras.querySelectorAll("a")).toHaveLength(2);
    expect(within(extras).getByRole("button", { name: "放大第 1 張圖片" })).toBeInTheDocument();
  });
});

describe("社群貼文: 資源", () => {
  it("switches between 學習單 and 資源 in ?kind= and draws the resource tiles", async () => {
    signIn();
    mockApi(on());
    const user = userEvent.setup();
    const { router } = renderApp("/community");
    const kinds = within(await screen.findByRole("group", { name: "看哪一種分享" }));
    expect(kinds.getByRole("button", { name: "學習單" })).toHaveAttribute("aria-pressed", "true");
    await user.click(kinds.getByRole("button", { name: "資源" }));
    expect(router.state.location.search).toBe("?kind=resources");
    const grid = within(await screen.findByRole("list", { name: "分享的資源" }));
    expect(grid.getByRole("heading", { name: "光合作用影片" })).toBeInTheDocument();
    expect(grid.getByText("上課前放三分鐘，學生很專心。")).toBeInTheDocument();
    expect(within(grid.getByRole("list", { name: "連結" })).getByText("影片")).toBeInTheDocument();
    expect(grid.getByText("三分鐘動畫")).toBeInTheDocument();
    expect(grid.getByLabelText("4 次收藏")).toBeInTheDocument();
    // The tabs keep the kind; the third tab has none.
    await user.click(screen.getByRole("tab", { name: "我的收藏" }));
    expect(router.state.location.search).toBe("?tab=saved&kind=resources");
    await user.click(screen.getByRole("tab", { name: "我的分享" }));
    expect(router.state.location.search).toBe("?tab=mine");
  });

  it("opens on 資源 from the URL, searches and sorts by asking the server, and shows where words were found", async () => {
    signIn();
    const api = mockApi(
      on({
        "GET /api/community/resources": (call: { url: string }) =>
          page([
            call.url.includes("q=")
              ? resource({ match: { fields: ["body"], snippet: "放三分鐘動畫", similar: false } as never })
              : resource(),
          ]),
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await screen.findByRole("list", { name: "分享的資源" });
    await user.selectOptions(screen.getByLabelText("排序"), "saved");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("sort=saved"));
    await user.type(screen.getByRole("searchbox"), "動畫{Enter}");
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("sort=relevance"));
    const note = (await screen.findByText("內文：")).closest("p")!;
    expect(note.querySelector("mark")?.textContent).toBe("動畫");
  });

  it("opens the detail with the full text, links, a way to enlarge pictures, and 收藏", async () => {
    signIn();
    const c = resource({ images: [{ id: 8, width: 20, height: 10 }, { id: 9, width: 20, height: 10 }] });
    const detail: ResourceDetail = { ...c, body: "完整內容 https://example.org/more\n第二段" };
    const api = mockApi(
      on({
        "GET /api/community/resources": page([c]),
        "GET /api/community/resources/51": detail,
        "POST /api/community/resources/51/save": { id: 51, saved: true },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?kind=resources");
    await user.click(await screen.findByRole("button", { name: "打開：光合作用影片" }));
    const dialog = await screen.findByRole("dialog", { name: "光合作用影片" });
    expect(await within(dialog).findByText(/完整內容/)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "https://example.org/more" })).toHaveAttribute(
      "rel",
      "noopener noreferrer nofollow",
    );
    const link = within(dialog).getByRole("link", { name: "三分鐘動畫" });
    expect(link).toHaveAttribute("href", "https://www.youtube.com/watch?v=abc");
    expect(link).toHaveAttribute("target", "_blank");
    const second = within(dialog).getByRole("button", { name: "放大第 2 張圖片" });
    await user.click(second);
    expect(second).toHaveAttribute("aria-pressed", "true");
    expect(within(dialog).getByRole("button", { name: "縮小圖片" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "縮小圖片" }));
    expect(within(dialog).queryByRole("button", { name: "縮小圖片" })).toBeNull();

    await user.click(within(dialog).getByRole("button", { name: "收藏" }));
    expect(await within(dialog).findByRole("button", { name: "收藏", pressed: true })).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/community/resources/51/save")).toHaveLength(1);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByLabelText("5 次收藏")).toBeInTheDocument();
  });

  it("lists saved resources and how many are gone", async () => {
    signIn();
    mockApi(on({ "GET /api/community/resources/saves": { ...page([resource({ saved: true })]), unavailable: 1 } }));
    renderApp("/community?tab=saved&kind=resources");
    expect(await screen.findByRole("heading", { name: "光合作用影片" })).toBeInTheDocument();
    expect(screen.getByText(/有 1 則收藏的資源已經取消分享/)).toBeInTheDocument();
  });

  it("falls back to worksheets when ?kind=resources is asked while the switch is off", async () => {
    signIn();
    mockApi(on({}, false));
    renderApp("/community?kind=resources");
    expect(await screen.findByRole("list", { name: "分享的學習單" })).toBeInTheDocument();
  });
});

describe("社群貼文: 分享資源", () => {
  it("shares a resource with only text in one request", async () => {
    signIn();
    const api = mockApi(on({ "POST /api/community/resources": respond(201, { id: 70 }) }));
    const user = userEvent.setup();
    const { router } = renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "分享資源" }));
    const dialog = await screen.findByRole("dialog", { name: "分享資源" });
    expect(within(dialog).getByText("說明、連結和圖片所有老師都看得到，請不要放學生的姓名、照片或成績。")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("請先寫一個標題");
    await user.type(within(dialog).getByLabelText("標題"), "分組小技巧");
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("請至少寫一些內容");
    await user.type(within(dialog).getByLabelText("內容"), "先寫便利貼");
    await user.click(within(dialog).getByRole("radio", { name: /代號/ }));
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.callsTo("POST", "/api/community/resources")).toHaveLength(1);
    expect(api.lastBody("POST", "/api/community/resources")).toEqual({
      title: "分組小技巧",
      body: "先寫便利貼",
      links: [],
      shared: true,
      name: "code",
    });
    expect(router.state.location.search).toBe("?tab=mine");
    expect(await screen.findByRole("list", { name: "我的資源" })).toBeInTheDocument();
  });

  it("creates a draft first when there are pictures, sends them, then publishes", async () => {
    signIn();
    const api = mockApi(
      on({
        "POST /api/community/resources": respond(201, { id: 70 }),
        "POST /api/community/resources/70/images": { id: 1, width: 4, height: 4 },
        "PUT /api/community/resources/70": {},
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "分享資源" }));
    const dialog = await screen.findByRole("dialog", { name: "分享資源" });
    await user.type(within(dialog).getByLabelText("標題"), "板書照片");
    await user.upload(within(dialog).getByLabelText("選擇圖片檔"), [png(), png()]);
    expect(await within(dialog).findAllByText("會在分享時上傳")).toHaveLength(2);
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("POST", "/api/community/resources")).toEqual({
      title: "板書照片",
      body: "",
      links: [],
      shared: false,
    });
    expect(api.callsTo("POST", "/api/community/resources/70/images")).toHaveLength(2);
    expect(api.lastBody("PUT", "/api/community/resources/70")).toEqual({ shared: true, name: "anonymous" });
    // Order: draft, pictures, publish.
    const order = api.calls
      .filter((c) => c.path.startsWith("/api/community/resources/70") || (c.method === "POST" && c.path === "/api/community/resources"))
      .map((c) => `${c.method} ${c.path}`);
    expect(order).toEqual([
      "POST /api/community/resources",
      "POST /api/community/resources/70/images",
      "POST /api/community/resources/70/images",
      "PUT /api/community/resources/70",
    ]);
  });

  it("keeps the post it made when a picture fails and continues from it on the next try", async () => {
    signIn();
    let attempts = 0;
    const api = mockApi(
      on({
        "POST /api/community/resources": respond(201, { id: 70 }),
        "POST /api/community/resources/70/images": () =>
          ++attempts === 1 ? respond(400, { error: { code: "bad", message: "圖片壞掉了。" } }) : { id: 1, width: 4, height: 4 },
        "PUT /api/community/resources/70": {},
      }),
    );
    const user = userEvent.setup();
    renderApp("/community");
    await user.click(await screen.findByRole("button", { name: "分享資源" }));
    const dialog = await screen.findByRole("dialog", { name: "分享資源" });
    await user.type(within(dialog).getByLabelText("標題"), "板書照片");
    await user.upload(within(dialog).getByLabelText("選擇圖片檔"), png());
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    expect(await within(dialog).findByText(/有圖片沒有傳成功/)).toBeInTheDocument();
    expect(within(dialog).getByText("圖片壞掉了。")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    // One post only: the second try updated it.
    expect(api.callsTo("POST", "/api/community/resources")).toHaveLength(1);
    expect(api.lastBody("PUT", "/api/community/resources/70")).toEqual({ shared: true, name: "anonymous" });
  });
});

describe("社群貼文: 我的分享 for resources", () => {
  it("lists them under the worksheets, with the PI's note on a hidden one", async () => {
    signIn();
    mockApi(
      on({
        "GET /api/community/mine": page([mine({ shared: true, name: "code", hidden: true })]),
        "GET /api/community/resources/mine": page([
          myResource(),
          myResource({ id: 62, title: "被隱藏的", hidden: true }),
          myResource({ id: 63, title: "還沒分享", shared: false, shared_at: null, name: null }),
        ]),
      }),
    );
    renderApp("/community?tab=mine");
    const list = within(await screen.findByRole("list", { name: "我的資源" }));
    expect(list.getAllByRole("heading").map((h) => h.textContent)).toEqual(["我的小技巧", "被隱藏的", "還沒分享"]);
    expect(list.getAllByText("主持人已將這則分享隱藏")).toHaveLength(1);
    // The worksheet row says so too.
    expect(screen.getAllByText("主持人已將這則分享隱藏")).toHaveLength(2);
    expect(list.getByRole("button", { name: "分享：還沒分享" })).toBeInTheDocument();
    expect(list.queryByRole("button", { name: "分享：被隱藏的" })).toBeNull();
  });

  it("edits, unshares and deletes after a confirmation", async () => {
    signIn();
    let resources = [myResource()];
    const api = mockApi(
      on({
        "GET /api/community/resources/mine": () => page(resources),
        "PUT /api/community/resources/61": () => {
          resources = [myResource({ title: "改過的標題" })];
          return {};
        },
        "DELETE /api/community/resources/61": () => {
          resources = [];
          return { ok: true };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/community?tab=mine");
    await user.click(await screen.findByRole("button", { name: "編輯：我的小技巧" }));
    const dialog = await screen.findByRole("dialog", { name: "編輯資源" });
    expect(within(dialog).getByLabelText("標題")).toHaveValue("我的小技巧");
    expect(within(dialog).getByLabelText("內容")).toHaveValue("分組討論前先寫便利貼。");
    await user.clear(within(dialog).getByLabelText("標題"));
    await user.type(within(dialog).getByLabelText("標題"), "改過的標題");
    await user.click(within(dialog).getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", "/api/community/resources/61")).toEqual({
      title: "改過的標題",
      body: "分組討論前先寫便利貼。",
      links: [],
      shared: true,
      name: "anonymous",
    });
    expect(await screen.findByRole("heading", { name: "改過的標題" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "取消分享：改過的標題" }));
    await waitFor(() => expect(api.lastBody("PUT", "/api/community/resources/61")).toEqual({ shared: false }));

    await user.click(screen.getByRole("button", { name: "刪除：改過的標題" }));
    const confirm = await screen.findByRole("alertdialog");
    expect(api.callsTo("DELETE", "/api/community/resources/61")).toHaveLength(0);
    await user.click(within(confirm).getByRole("button", { name: "刪除這則資源" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(api.callsTo("DELETE", "/api/community/resources/61")).toHaveLength(1);
    expect(await screen.findByText(/還沒有分享過資源/)).toBeInTheDocument();
  });
});

describe("社群貼文: the PI", () => {
  const admin = (extra: Record<string, unknown> = {}) => ({
    ...baseRoutes({ community_enabled: true, community_resources_enabled: true }),
    "GET /api/me": piTeacher,
    "GET /api/admin/community-settings": { enabled: true, resources_enabled: true },
    "PUT /api/admin/community-settings": (call: { body: unknown }) => ({
      enabled: true,
      resources_enabled: (call.body as { resources_enabled: boolean }).resources_enabled,
    }),
    "GET /api/admin/ai-model": {
      active: { provider: "fake", model: "fake", effort: "low", timeout_secs: 60 },
      source: "env",
      changed_by: null,
      changed_at: null,
      env_default: { provider: "fake", model: "fake", effort: "low", timeout_secs: 60 },
      providers: [],
      efforts: ["low"],
      timeout_range: { min: 30, max: 900 },
    },
    "GET /api/admin/settings": { route_choice_enabled: true },
    "GET /api/admin/memory-settings": { enabled: false, graph_enabled: false },
    "GET /api/admin/memory-index": { pending: 0, failed: 0 },
    ...extra,
  });

  it("has the second switch in the 社群 card", async () => {
    signIn();
    const api = mockApi(admin({ "GET /api/admin/community/posts": [] }));
    const user = userEvent.setup();
    renderApp("/admin?tab=settings");
    const card = await screen.findByRole("region", { name: "社群" });
    const box = await within(card).findByRole("checkbox", { name: "說明文字與資源分享" });
    expect(box).toBeChecked();
    expect(within(card).getByText(/關閉後老師就不能再寫說明、附連結與圖片，也看不到資源分享/)).toBeInTheDocument();
    await user.click(box);
    await waitFor(() => expect(within(card).getByRole("checkbox", { name: "說明文字與資源分享" })).not.toBeChecked());
    expect(api.lastBody("PUT", "/api/admin/community-settings")).toEqual({ resources_enabled: false });
    // With the switch off the moderation list goes away again.
    await waitFor(() => expect(screen.queryByRole("region", { name: "社群貼文" })).toBeNull());
  });

  it("lists the posts and hides and restores one", async () => {
    signIn();
    const posts = [
      { post_id: 1, kind: "worksheet", title: "雨傘架", research_id: "T-2026-007", shared_at: "2026-12-01T08:00:00Z", hidden: false },
      { post_id: 2, kind: "resource", title: "光合作用影片", research_id: "T-2026-008", shared_at: "2026-12-02T08:00:00Z", hidden: false },
    ];
    const api = mockApi(
      admin({
        "GET /api/admin/community/posts": (call: { url: string }) =>
          call.url.includes("hidden=true") ? { items: posts.filter((p) => p.hidden) } : posts,
        "PUT /api/admin/community/posts/2/hidden": (call: { body: unknown }) => {
          posts[1] = { ...posts[1]!, hidden: (call.body as { hidden: boolean }).hidden };
          return {};
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/admin?tab=settings");
    const section = within(await screen.findByRole("region", { name: "社群貼文" }));
    const list = within(await section.findByRole("list", { name: "社群貼文" }));
    expect(list.getByText("T-2026-008", { exact: false })).toBeInTheDocument();
    await user.click(list.getByRole("button", { name: "隱藏：光合作用影片（T-2026-008）" }));
    expect(await list.findByRole("button", { name: "恢復：光合作用影片（T-2026-008）" })).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/admin/community/posts/2/hidden")).toEqual({ hidden: true });

    await user.click(section.getByRole("button", { name: "已隱藏" }));
    await waitFor(() => expect(api.calls.at(-1)?.url).toContain("hidden=true"));
    const hiddenList = within(await section.findByRole("list", { name: "社群貼文" }));
    await user.click(await hiddenList.findByRole("button", { name: "恢復：光合作用影片（T-2026-008）" }));
    await waitFor(() => expect(section.queryByRole("list", { name: "社群貼文" })).toBeNull());
    expect(api.lastBody("PUT", "/api/admin/community/posts/2/hidden")).toEqual({ hidden: false });
  });
});
