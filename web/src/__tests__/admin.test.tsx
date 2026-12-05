import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { api as client } from "../api/client";
import { logScaffold } from "../lib/scaffold";
import type { Account } from "../api/types";
import { piTeacher, baseRoutes, mockApi, renderApp, respond, signIn, teacher, type MockCall } from "../test/mockApi";
import { openAccountMenu } from "../test/menus";

const pi = { ...piTeacher, research_id: "PI-01" };

const accounts: Account[] = [
  { id: 1, research_id: "PI-01", school_track: "general", role: "pi", created_at: "2026-11-01T08:00:00Z", is_self: true },
  {
    id: 7,
    research_id: "T-2026-007",
    school_track: "vocational",
    role: "teacher",
    created_at: "2026-11-12T08:00:00Z",
    is_self: false,
  },
];

describe("admin page (pi)", () => {
  it("creates invite codes, saves a new prompt version and uploads CSV as text/csv", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me": pi,
      "GET /api/admin/settings": { route_choice_enabled: true },
      "GET /api/admin/accounts": accounts,
      "GET /api/admin/prompts": {
        groups: [],
        registry: [],
        try_keys: [],
        prompts: [
          {
            id: 1,
            prompt_key: "core_assist",
            version_no: 2,
            system_text: "你是 Manna",
            user_template: "{{question}}",
            created_at: "2026-11-11T08:00:00Z",
          },
        ],
      },
      "POST /api/admin/prompts": (call: MockCall) => ({
        id: 2,
        version_no: 3,
        created_at: "2026-11-12T08:00:00Z",
        ...(call.body as object),
      }),
      "POST /api/admin/invites": { code: "ABCD-EFGH" },
      "POST /api/admin/teacher-cases/import": { imported: 2, sha256: "deadbeef" },
    });
    const user = userEvent.setup();
    renderApp("/admin");

    expect(await screen.findByRole("heading", { name: "後台管理", level: 1 })).toBeInTheDocument();
    expect((await openAccountMenu(user)).getByRole("link", { name: /後台管理/ })).toBeInTheDocument();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("tab", { name: "帳號" }));
    await user.type(await screen.findByLabelText("研究編號"), "T-2026-009");
    await user.selectOptions(screen.getByLabelText("學校類型"), "vocational");
    await user.click(screen.getByRole("button", { name: "建立邀請碼" }));
    expect(await screen.findByText("ABCD-EFGH")).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/admin/invites")).toEqual({
      research_id: "T-2026-009",
      school_track: "vocational",
      role: "teacher",
    });

    await user.click(screen.getByRole("tab", { name: "提示詞" }));
    await user.click(await screen.findByText("core_assist", { selector: "summary code" }));
    const system = await screen.findByLabelText(/系統提示詞/);
    await user.type(system, "，不提供答案");
    await user.click(screen.getByRole("button", { name: "儲存為新版本" }));
    await waitFor(() =>
      expect(api.lastBody("POST", "/api/admin/prompts")).toEqual({
        prompt_key: "core_assist",
        system_text: "你是 Manna，不提供答案",
        user_template: "{{question}}",
      }),
    );
    expect(await screen.findByText(/已儲存為 v3/)).toBeInTheDocument();

    const csv = "case_code,school_track,grade,topic,summary,details,approved\nC-1,both,高二,閱讀,摘要,細節,true\n";
    await user.click(screen.getByRole("tab", { name: "匯入" }));
    const cases = within(await screen.findByRole("region", { name: "匯入教師備課經驗" }));
    await user.upload(cases.getByLabelText("選擇 CSV 檔案"), new File([csv], "cases.csv", { type: "text/csv" }));
    await user.click(cases.getByRole("button", { name: "匯入" }));
    expect(await cases.findByText(/已匯入 2 筆/)).toBeInTheDocument();
    const upload = api.callsTo("POST", "/api/admin/teacher-cases/import")[0];
    expect(upload?.headers["Content-Type"]).toBe("text/csv");
    expect(upload?.rawBody).toBe(csv);

    // the knowledge base has its own page; the PI reaches it from the bar and from here
    expect(screen.queryByRole("region", { name: "匯入知識庫條目" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "知識庫" }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: "知識庫" }).map((a) => a.getAttribute("href"))).toContain(
      "/knowledge?tab=curriculum",
    );
  });

  it("lets the PI invite a 知識庫管理員 and a comprehensive-school teacher", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me": pi,
      "GET /api/admin/settings": { route_choice_enabled: true },
      "GET /api/admin/accounts": accounts,
      "GET /api/admin/prompts": { prompts: [], groups: [], registry: [], try_keys: [] },
      "POST /api/admin/invites": { code: "KBKB-1234" },
    });
    const user = userEvent.setup();
    renderApp("/admin?tab=accounts");
    await user.type(await screen.findByLabelText("研究編號"), "KB-2026-001");
    await user.selectOptions(screen.getByLabelText("學校類型"), "綜高");
    await user.selectOptions(screen.getByLabelText("角色"), "知識庫管理員");
    await user.click(screen.getByRole("button", { name: "建立邀請碼" }));
    expect(await screen.findByText("KBKB-1234")).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/admin/invites")).toEqual({
      research_id: "KB-2026-001",
      school_track: "comprehensive",
      role: "kb_manager",
    });
  });

  it("toggles route_choice_enabled (自選備課菜單) for the whole platform", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me": pi,
      "GET /api/admin/settings": { route_choice_enabled: true },
      "GET /api/admin/accounts": accounts,
      "PUT /api/admin/settings": (call: MockCall) => call.body,
      "GET /api/admin/prompts": { prompts: [], groups: [], registry: [], try_keys: [] },
    });
    const user = userEvent.setup();
    renderApp("/admin?tab=settings");

    const toggle = await screen.findByRole("checkbox", { name: /允許教師自選備課菜單/ });
    expect(toggle).toBeChecked();
    await user.click(toggle);
    await waitFor(() => expect(api.lastBody("PUT", "/api/admin/settings")).toEqual({ route_choice_enabled: false }));
    expect(await screen.findByText(/已關閉：所有單元改用固定的「目標優先」順序/)).toBeInTheDocument();
    expect(toggle).not.toBeChecked();
  });

  it("hides the admin page from teachers", async () => {
    signIn();
    const api = mockApi(baseRoutes());
    renderApp("/admin");
    expect(await screen.findByText("這個頁面只開放給計畫主持人。")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /後台管理/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "帳號與角色" })).not.toBeInTheDocument();
    expect(api.callsTo("GET", "/api/admin/accounts")).toHaveLength(0);
  });

  it("hides 帳號與角色 from a 知識庫管理員", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me": { ...teacher, role: "kb_manager", capabilities: ["manage_knowledge", "use_materials"] },
    });
    renderApp("/admin");
    expect(await screen.findByText("這個頁面只開放給計畫主持人。")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "帳號與角色" })).not.toBeInTheDocument();
    expect(api.callsTo("GET", "/api/admin/accounts")).toHaveLength(0);
  });
});

describe("帳號與角色 (pi)", () => {
  const routes = (patch: (call: MockCall) => unknown) => ({
    ...baseRoutes(),
    "GET /api/me": pi,
    "GET /api/admin/settings": { route_choice_enabled: true },
    "GET /api/admin/prompts": { prompts: [], groups: [], registry: [], try_keys: [] },
    "GET /api/admin/accounts": accounts,
    "PATCH /api/admin/accounts/7": patch,
  });

  it("lists accounts, keeps the PI's own row read-only and explains 知識庫管理員", async () => {
    signIn();
    mockApi(routes(() => respond(500, null)));
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    expect(await section.findByText("T-2026-007")).toBeInTheDocument();
    expect(section.getByText("2 個帳號")).toBeInTheDocument();
    expect(
      screen.getByText(
        /「知識庫管理員」可以管理知識庫的教材、學習單範本、課綱條目與詞彙，但不能建立邀請碼或變更平台設定，也看不到其他教師的資料。/,
      ),
    ).toBeInTheDocument();

    const rows = section.getAllByRole("listitem");
    const own = within(rows[0]!);
    expect(own.getByRole("heading", { name: /PI-01/ })).toBeInTheDocument();
    expect(own.getByText("你")).toBeInTheDocument();
    expect(own.getByText("主持人")).toBeInTheDocument();
    expect(own.queryByRole("combobox")).not.toBeInTheDocument();
    expect(own.getByText(/普高 · 2026\/11\/01 加入/)).toBeInTheDocument();

    const other = within(rows[1]!);
    expect(other.queryByText("你")).not.toBeInTheDocument();
    expect(other.getByText(/技高 · 2026\/11\/12 加入/)).toBeInTheDocument();
    const select = other.getByRole("combobox", { name: "T-2026-007 的角色" });
    expect(select).toHaveValue("teacher");
    expect(within(select).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "教師",
      "主持人",
      "知識庫管理員",
      "研究助理",
      "評分者",
      "工程師",
    ]);
  });

  it("asks before changing a role, then saves it", async () => {
    signIn();
    const api = mockApi(
      routes((call) => ({ ...accounts[1], ...(call.body as { role: string }) })),
    );
    const user = userEvent.setup();
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    const select = await section.findByRole("combobox", { name: "T-2026-007 的角色" });

    // Choosing a role only asks; cancelling puts the old role back and sends nothing.
    await user.selectOptions(select, "知識庫管理員");
    let dialog = section.getByRole("alertdialog", { name: "確認變更 T-2026-007 的角色" });
    expect(dialog).toHaveTextContent("把 T-2026-007 的角色從「教師」改為「知識庫管理員」？");
    expect(dialog).toHaveTextContent("可以管理知識庫的教材、學習單範本、課綱條目與詞彙");
    expect(select).toHaveValue("kb_manager");
    await user.click(within(dialog).getByRole("button", { name: "取消" }));
    expect(section.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(select).toHaveValue("teacher");
    expect(api.callsTo("PATCH", "/api/admin/accounts/7")).toHaveLength(0);

    await user.selectOptions(select, "知識庫管理員");
    dialog = section.getByRole("alertdialog", { name: "確認變更 T-2026-007 的角色" });
    await user.click(within(dialog).getByRole("button", { name: "確定變更" }));
    expect(
      await section.findByText("已將 T-2026-007 的角色改為「知識庫管理員」。對方不必重新登入，重新整理網頁後畫面就會更新。"),
    ).toBeInTheDocument();
    expect(api.callsTo("PATCH", "/api/admin/accounts/7")).toHaveLength(1);
    expect(api.lastBody("PATCH", "/api/admin/accounts/7")).toEqual({ role: "kb_manager" });
    expect(section.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(select).toHaveValue("kb_manager");
  });

  it("shows the server's refusal and keeps the old role", async () => {
    signIn();
    // e.g. another PI took this account's PI role away a moment ago
    mockApi(routes(() => respond(403, { error: { code: "forbidden", message: "只有計畫主持人可以使用這個功能。" } })));
    const user = userEvent.setup();
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    const select = await section.findByRole("combobox", { name: "T-2026-007 的角色" });
    await user.selectOptions(select, "主持人");
    const dialog = section.getByRole("alertdialog");
    expect(dialog).toHaveTextContent("主持人可以使用全部後台功能");
    await user.click(within(dialog).getByRole("button", { name: "確定變更" }));
    expect(await section.findByRole("alert")).toHaveTextContent("只有計畫主持人可以使用這個功能。");
    expect(select).toHaveValue("teacher");
  });
});

describe("Google 登入的帳號管理 (pi)", () => {
  const googleAccounts: Account[] = [
    { ...accounts[0]!, email: "pi@example.com", assigned_email: null, google_linked: true, disabled: false },
    { ...accounts[1]!, email: null, assigned_email: null, google_linked: false, disabled: false },
    {
      id: 9, research_id: "T-2026-009", school_track: "general", role: "teacher", created_at: "2026-12-01T08:00:00Z",
      is_self: false, email: "lin@example.com", assigned_email: null, google_linked: true, disabled: false,
    },
  ];
  const routes = (extra: Record<string, unknown>) => ({
    ...baseRoutes(),
    "GET /api/me": pi,
    "GET /api/admin/settings": { route_choice_enabled: true, registration_open: true },
    "GET /api/admin/prompts": { prompts: [], groups: [], registry: [], try_keys: [] },
    "GET /api/admin/accounts": googleAccounts,
    ...extra,
  });

  it("shows each account's Google status and keeps unbind and disable off the PI's own row", async () => {
    signIn();
    mockApi(routes({}));
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    const rows = await section.findAllByRole("listitem");
    const own = within(rows[0]!);
    expect(own.getByText("Google：pi@example.com")).toBeInTheDocument();
    expect(own.queryByRole("button", { name: "解除綁定" })).not.toBeInTheDocument();
    expect(own.queryByRole("button", { name: "停用帳號" })).not.toBeInTheDocument();
    const old = within(rows[1]!);
    expect(old.getByText("尚未綁定 Google")).toBeInTheDocument();
    expect(old.getByRole("button", { name: "指定 Google Email" })).toBeInTheDocument();
    const linked = within(rows[2]!);
    expect(linked.getByText("Google：lin@example.com")).toBeInTheDocument();
    expect(linked.getByRole("button", { name: "解除綁定" })).toBeInTheDocument();
    expect(linked.queryByRole("button", { name: "指定 Google Email" })).not.toBeInTheDocument();
  });

  it("assigns a Google Email to an existing account", async () => {
    signIn();
    const api = mockApi(routes({
      "PUT /api/admin/accounts/7/google-email": { ...googleAccounts[1], assigned_email: "old@example.com" },
    }));
    const user = userEvent.setup();
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    const row = within((await section.findAllByRole("listitem"))[1]!);
    await user.click(row.getByRole("button", { name: "指定 Google Email" }));
    await user.type(row.getByLabelText("T-2026-007 的 Google Email"), "Old@Example.com");
    await user.click(row.getByRole("button", { name: "指定" }));

    expect(await row.findByText(/已指定 old@example.com：對方第一次用這個 Google 帳戶登入時，就會進到 T-2026-007/)).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/admin/accounts/7/google-email")).toEqual({ email: "Old@Example.com" });
    expect(row.getByText("已指定 old@example.com，等對方第一次用 Google 登入")).toBeInTheDocument();
    expect(row.getByRole("button", { name: "改指定的 Email" })).toBeInTheDocument();
  });

  it("asks before disabling, then lets the PI restore the account", async () => {
    signIn();
    const api = mockApi(routes({
      "PUT /api/admin/accounts/9/disabled": (call: MockCall) => ({
        ...googleAccounts[2], disabled: (call.body as { disabled: boolean }).disabled,
      }),
    }));
    const user = userEvent.setup();
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    const row = within((await section.findAllByRole("listitem"))[2]!);
    await user.click(row.getByRole("button", { name: "停用帳號" }));
    const confirm = within(row.getByRole("alertdialog", { name: "確認停用 T-2026-009" }));
    expect(confirm.getByText(/對方會立刻被登出，也不能再登入；帳號的內容會保留/)).toBeInTheDocument();
    expect(api.callsTo("PUT", "/api/admin/accounts/9/disabled")).toHaveLength(0);
    await user.click(confirm.getByRole("button", { name: "確定停用" }));

    expect(await row.findByText("已停用 T-2026-009。")).toBeInTheDocument();
    expect(row.getByText("已停用")).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/admin/accounts/9/disabled")).toEqual({ disabled: true });
    await user.click(row.getByRole("button", { name: "恢復帳號" }));
    expect(await row.findByText("已恢復 T-2026-009，對方可以再登入。")).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/admin/accounts/9/disabled")).toEqual({ disabled: false });
  });

  it("unbinds a Google account after asking", async () => {
    signIn();
    const api = mockApi(routes({
      "DELETE /api/admin/accounts/9/google": { ...googleAccounts[2], email: null, google_linked: false },
    }));
    const user = userEvent.setup();
    renderApp("/admin?tab=accounts");
    const section = within(await screen.findByRole("region", { name: "帳號與角色" }));
    const row = within((await section.findAllByRole("listitem"))[2]!);
    await user.click(row.getByRole("button", { name: "解除綁定" }));
    await user.click(row.getByRole("button", { name: "確定解除" }));
    expect(await row.findByText("已解除 T-2026-009 的 Google 綁定。")).toBeInTheDocument();
    expect(api.callsTo("DELETE", "/api/admin/accounts/9/google")).toHaveLength(1);
    expect(row.getByText("尚未綁定 Google")).toBeInTheDocument();
  });

  it("turns 開放註冊 off without touching the other switch", async () => {
    signIn();
    const api = mockApi(routes({
      "PUT /api/admin/settings": { route_choice_enabled: true, registration_open: false },
    }));
    const user = userEvent.setup();
    renderApp("/admin?tab=settings");
    const toggle = await screen.findByRole("checkbox", { name: /開放註冊/ });
    expect(toggle).toBeChecked();
    await user.click(toggle);
    await waitFor(() => expect(api.lastBody("PUT", "/api/admin/settings")).toEqual({ registration_open: false }));
    expect(await screen.findByText(/已關閉註冊：只有已經有帳號、或你在「帳號」指定了 Email 的老師能登入/)).toBeInTheDocument();
    expect(toggle).not.toBeChecked();
  });
});

describe("每日 AI 用量上限 (pi)", () => {
  it("shows the limit and who reached it today, and saves a new one", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me": pi,
      "GET /api/admin/settings": { route_choice_enabled: true },
      "GET /api/admin/ai-daily-limit": { limit: 200, default: 200, reached_today: 2 },
      "PUT /api/admin/ai-daily-limit": (call: MockCall) => ({
        limit: (call.body as { limit: number }).limit, default: 200, reached_today: 2,
      }),
    });
    const user = userEvent.setup();
    renderApp("/admin?tab=settings");
    const card = within(await screen.findByRole("region", { name: "每日 AI 用量上限" }));
    const input = await card.findByLabelText("每個教師帳號每天最多幾次");
    expect(input).toHaveValue(200);
    expect(card.getByText("每天 200 次")).toBeInTheDocument();
    expect(card.getByText("今天有 2 位老師達到上限。")).toBeInTheDocument();
    expect(card.getByRole("button", { name: "儲存" })).toBeDisabled();

    await user.clear(input);
    await user.type(input, "-1");
    expect(card.getByRole("alert")).toHaveTextContent("請輸入 0 到 100000 之間的整數。");
    expect(card.getByRole("button", { name: "儲存" })).toBeDisabled();

    await user.clear(input);
    await user.type(input, "50");
    await user.click(card.getByRole("button", { name: "儲存" }));
    expect(await card.findByText(/已設定：每個教師帳號每天最多 50 次 AI 呼叫/)).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/admin/ai-daily-limit")).toEqual({ limit: 50 });
    expect(card.getByText("每天 50 次")).toBeInTheDocument();
  });

  it("stays hidden on a server without the setting", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/me": pi,
      "GET /api/admin/settings": { route_choice_enabled: true },
    });
    renderApp("/admin?tab=settings");
    expect(await screen.findByRole("region", { name: "平台設定" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "每日 AI 用量上限" })).not.toBeInTheDocument();
  });
});

describe("api client", () => {
  it("logScaffold never throws, even when fetch rejects", async () => {
    const fetchMock = vi.fn(() => Promise.reject(new Error("offline")));
    vi.stubGlobal("fetch", fetchMock);
    expect(() => logScaffold("SC-RAG", "show")).not.toThrow();
    await waitFor(() => expect(fetchMock).toHaveBeenCalledTimes(1));
  });

  it("turns network failures into a friendly Chinese message", async () => {
    vi.stubGlobal("fetch", vi.fn(() => Promise.reject(new Error("offline"))));
    await expect(client.listUnits()).rejects.toThrow("無法連線到伺服器，請確認網路後再試一次。");
  });
});
