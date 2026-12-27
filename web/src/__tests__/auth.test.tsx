import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { TOKEN_STORAGE_KEY } from "../lib/storage";
import { TERMS_VERSION } from "../lib/terms";
import { baseRoutes, config, mockApi, renderApp, respond, signIn, teacher } from "../test/mockApi";
import { openAccountMenu } from "../test/menus";

describe("login", () => {
  it("signs in through Google, stores the token and uses it for later requests", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/auth/config": { google: true, registration_open: true },
      "POST /api/auth/google/finish": { token: "tok-123", teacher: { ...teacher, capabilities: ["use_materials", "manage_knowledge"] } },
      "POST /api/auth/logout": { ok: true },
    });
    const user = userEvent.setup();
    renderApp("/login/google");

    expect(await screen.findByRole("heading", { name: "今天想準備什麼？" })).toBeInTheDocument();
    expect((await openAccountMenu(user)).getByRole("link", { name: "知識庫" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(api.callsTo("GET", "/api/me")).toHaveLength(0);
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBe("tok-123");

    // The home page is read with the new token.
    await waitFor(() => expect(api.callsTo("GET", "/api/home").length).toBeGreaterThan(0));
    expect(api.callsTo("GET", "/api/home")[0]?.headers.Authorization).toBe("Bearer tok-123");

    // logout clears the token and returns to the login page
    await user.click((await openAccountMenu(user)).getByRole("button", { name: "登出" }));
    expect(await screen.findByRole("link", { name: "使用 Google 帳戶繼續" })).toBeInTheDocument();
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBeNull();
    expect(api.callsTo("POST", "/api/auth/logout")).toHaveLength(1);
  });

  it("says sign-in is unavailable without Google sign-in, and offers no code box", async () => {
    mockApi({ "GET /api/config": config(), "GET /api/auth/config": { google: false, registration_open: true } });
    renderApp("/login");
    expect(await screen.findByRole("alert")).toHaveTextContent("目前無法登入：這個站還沒有設定 Google 登入。請聯絡計畫團隊。");
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "使用 Google 帳戶繼續" })).not.toBeInTheDocument();
  });

  it("says when the server cannot be asked", async () => {
    mockApi({ "GET /api/config": config() });
    renderApp("/login");
    expect(await screen.findByRole("alert")).toHaveTextContent("暫時無法連線，請稍後再試。");
    expect(screen.getByRole("button", { name: "再試一次" })).toBeEnabled();
  });

  it("redirects to login without a token, and drops an expired token", async () => {
    mockApi({ "GET /api/config": config(), "GET /api/me": respond(401, { error: { code: "unauthorized", message: "請重新登入" } }) });
    renderApp("/");
    expect(await screen.findByRole("heading", { name: "教師登入" })).toBeInTheDocument();

    signIn("expired");
    renderApp("/");
    expect(await screen.findByText("登入已過期，請重新登入。")).toBeInTheDocument();
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBeNull();
  });
});

describe("Google sign-in", () => {
  const googleOn = { google: true, registration_open: true };

  it("keeps a deep link through a failed config read and a retry", async () => {
    let offline = true;
    mockApi({
      ...baseRoutes(),
      "GET /api/auth/config": () => offline ? respond(503, {}) : googleOn,
    });
    const user = userEvent.setup();
    const next = "/units/3?tab=core#notes";
    renderApp(next);
    const retry = await screen.findByRole("button", { name: "再試一次" });
    offline = false;
    await user.click(retry);
    expect(await screen.findByRole("link", { name: "使用 Google 帳戶繼續" }))
      .toHaveAttribute("href", "/api/auth/google/start?next=" + encodeURIComponent(next));
  });

  it("offers Google sign-in, links the privacy page and explains a refusal", async () => {
    mockApi({ "GET /api/config": config(), "GET /api/auth/config": googleOn });
    renderApp("/login?error=registration_closed&next=%2Fdashboard");

    const button = await screen.findByRole("link", { name: "使用 Google 帳戶繼續" });
    expect(button).toHaveAttribute("href", "/api/auth/google/start?next=%2Fdashboard");
    expect(screen.queryByText(/第一次使用會建立新帳號/)).toBeNull();
    expect(screen.queryByText(/研究編號/)).toBeNull();
    expect(screen.queryByText(/我們存了什麼/)).toBeNull();
    expect(screen.getByRole("link", { name: "隱私說明" }).closest("p")).toHaveTextContent(/^隱私說明$/);
    expect(screen.getByRole("alert")).toHaveTextContent("目前不開放註冊，請聯絡計畫團隊。");
    expect(screen.getByRole("link", { name: "隱私說明" })).toHaveAttribute("href", "/privacy");
  });

  it("says when registration is closed and never sends an unsafe next", async () => {
    mockApi({ "GET /api/config": config(), "GET /api/auth/config": { google: true, registration_open: false } });
    renderApp("/login?next=%2F%2Fevil.example");
    expect(await screen.findByText(/目前不開放註冊，只有已經有帳號的老師可以登入/)).toBeInTheDocument();
    expect(screen.queryByText(/研究編號/)).toBeNull();
    expect(screen.getByRole("link", { name: "使用 Google 帳戶繼續" })).toHaveAttribute("href", "/api/auth/google/start");
  });

  it("signs an existing account in on /login/google and goes to next", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { token: "tok-google", teacher },
    });
    renderApp("/login/google?next=%2Fclasses");

    expect(await screen.findByRole("heading", { name: "班級" })).toBeInTheDocument();
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBe("tok-google");
    const finish = api.callsTo("POST", "/api/auth/google/finish");
    expect(finish).toHaveLength(1);
    expect(finish[0]?.headers.Authorization).toBeUndefined();
  });

  it("asks a new Google account to finish registering, then signs it in", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "POST /api/auth/google/register": { token: "tok-new", teacher: { ...teacher, school_track: "vocational" } },
    });
    const user = userEvent.setup();
    renderApp("/login/google?next=%2Fclasses");

    expect(await screen.findByRole("heading", { name: "完成註冊" })).toBeInTheDocument();
    expect(screen.getByText(/我們只存你的 Email（加密，只有計畫主持人看得到）/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "完整的隱私說明" })).toHaveAttribute("href", "/privacy");
    await user.click(screen.getByRole("button", { name: "完成註冊" }));
    expect(screen.getByRole("alert")).toHaveTextContent("請選擇學校類型。");
    expect(api.callsTo("POST", "/api/auth/google/register")).toHaveLength(0);

    await user.click(screen.getByRole("radio", { name: "技高（技術型高中）" }));
    await user.type(screen.getByLabelText("稱呼（選填）"), " 林老師 ");
    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));

    // A new account goes on to the welcome steps (#313 B), not straight home.
    expect(await screen.findByRole("heading", { name: "歡迎來到 Manna", level: 1 })).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "vocational",
      display_name: "林老師",
      terms_version: TERMS_VERSION,
    });
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBe("tok-new");
  });

  it("sends the 公開名稱 when one is typed at registration", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "POST /api/auth/google/register": { token: "tok-new", teacher: { ...teacher, school_track: "general" } },
    });
    const user = userEvent.setup();
    renderApp("/login/google?next=%2Fclasses");
    expect(await screen.findByRole("heading", { name: "完成註冊" })).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "普高（普通型高中）" }));
    await user.type(screen.getByLabelText("公開名稱（選填）"), " 王老師 ");
    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));
    expect(await screen.findByRole("heading", { name: "歡迎來到 Manna", level: 1 })).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "general",
      public_name: "王老師",
      terms_version: TERMS_VERSION,
    });
  });

  it("leaves out an empty 稱呼 and shows why a registration was refused", async () => {
    const api = mockApi({
      "GET /api/config": config(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "POST /api/auth/google/register": respond(401, {
        error: { code: "unauthorized", message: "登入已逾時或已使用過，請重新用 Google 登入。" },
      }),
    });
    const user = userEvent.setup();
    renderApp("/login/google");
    await user.click(await screen.findByRole("radio", { name: "普高（普通型高中）" }));
    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("登入已逾時或已使用過");
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "general",
      terms_version: TERMS_VERSION,
    });
    expect(screen.getByRole("link", { name: /回到登入頁/ })).toHaveAttribute("href", "/login");
    expect(screen.queryByRole("button", { name: "完成註冊" })).not.toBeInTheDocument();
    expect(window.localStorage.getItem(TOKEN_STORAGE_KEY)).toBeNull();
  });

  it("shows an expired ticket's message with a way back", async () => {
    mockApi({
      "GET /api/config": config(),
      "POST /api/auth/google/finish": respond(401, {
        error: { code: "unauthorized", message: "登入已逾時或已使用過，請重新用 Google 登入。" },
      }),
    });
    renderApp("/login/google?next=%2Fdashboard");
    expect(await screen.findByRole("alert")).toHaveTextContent("登入已逾時或已使用過");
    expect(screen.getByRole("link", { name: "回到登入頁" })).toHaveAttribute("href", "/login?next=%2Fdashboard");
  });

  it("shows the privacy page without signing in", async () => {
    mockApi({ "GET /api/config": config() });
    renderApp("/privacy");
    expect(await screen.findByRole("heading", { name: "隱私說明" })).toBeInTheDocument();
    expect(screen.getByText(/你的 Google 密碼/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "回到登入頁" })).toHaveAttribute("href", "/login");
  });

  it("the privacy page explains research use once a 研究說明 is published", async () => {
    mockApi({
      "GET /api/config": config(),
      "GET /api/research-statement": {
        statement: { version_no: 1, body: "研究目的", published_at: "2026-12-20T02:00:00Z" },
      },
    });
    renderApp("/privacy");
    expect(await screen.findByRole("heading", { name: "研究使用" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "研究說明" })).toHaveAttribute("href", "/research-info");
    expect(screen.getByRole("link", { name: "服務條款" })).toHaveAttribute("href", "/terms");
  });

  it("shows the about page without signing in, with the Google sign-in and the privacy page", async () => {
    const aboutGoogle = { google: true, registration_open: true };
    mockApi({ "GET /api/config": config(), "GET /api/auth/config": aboutGoogle });
    renderApp("/about");
    expect(await screen.findByRole("heading", { name: "關於蔓娜", level: 1 })).toBeInTheDocument();
    expect(screen.getByText(/In Lak'ech Ala K'in!/)).toBeInTheDocument();
    expect(screen.getByText("本平台由國科會研究計畫支持。")).toBeInTheDocument();
    const contact = screen.getByRole("link", { name: "jochi@gm.ntpu.edu.tw" });
    expect(contact).toHaveAttribute("href", "mailto:jochi@gm.ntpu.edu.tw");
    const google = await screen.findByRole("link", { name: "用 Google 帳號登入" });
    expect(google).toHaveAttribute("href", "/api/auth/google/start");
    const privacy = screen.getByRole("link", { name: "隱私說明" });
    expect(privacy).toHaveAttribute("href", "/privacy");
  });

  it("the about page sends a signed-in teacher back to Manna", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/about");
    const home = await screen.findByRole("link", { name: "回到 Manna" });
    expect(home).toHaveAttribute("href", "/");
    expect(screen.queryByRole("link", { name: "用 Google 帳號登入" })).toBeNull();
  });

  it("the login page offers the about pop-up", async () => {
    const aboutGoogle = { google: true, registration_open: true };
    mockApi({ "GET /api/config": config(), "GET /api/auth/config": aboutGoogle });
    renderApp("/login");
    expect(await screen.findByRole("button", { name: "蔓娜是什麼" })).toBeInTheDocument();
  });

  it("the privacy page names the project's contact", async () => {
    mockApi({ "GET /api/config": config() });
    renderApp("/privacy");
    const contact = await screen.findByRole("link", { name: "jochi@gm.ntpu.edu.tw" });
    expect(contact).toHaveAttribute("href", "mailto:jochi@gm.ntpu.edu.tw");
    const about = screen.getByRole("link", { name: "關於蔓娜" });
    expect(about).toHaveAttribute("href", "/about");
  });
});

describe("demo banner", () => {
  it("shows the demo-environment warning when demo_mode is true", async () => {
    mockApi({ "GET /api/config": config({ demo_mode: true }) });
    renderApp("/login");
    expect(await screen.findByText("示範環境：請勿輸入真實教師或學生資料")).toBeInTheDocument();
  });

  it("stays on every page after login", async () => {
    signIn();
    mockApi(baseRoutes({ demo_mode: true }));
    renderApp("/classes");
    expect(await screen.findByRole("heading", { name: "班級" })).toBeInTheDocument();
    expect(await screen.findByText("示範環境：請勿輸入真實教師或學生資料")).toBeInTheDocument();
  });

  it("is hidden when demo_mode is false", async () => {
    const api = mockApi({ "GET /api/config": config({ demo_mode: false }) });
    renderApp("/login");
    await waitFor(() => expect(api.callsTo("GET", "/api/config")).toHaveLength(1));
    await screen.findByRole("heading", { name: "教師登入" });
    expect(screen.queryByText("示範環境：請勿輸入真實教師或學生資料")).not.toBeInTheDocument();
  });
});
