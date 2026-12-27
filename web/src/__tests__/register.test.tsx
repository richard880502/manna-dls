import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { CONTACT_EMAIL, CONTACT_PERSON } from "../lib/contact";
import { TERMS_VERSION } from "../lib/terms";
import { baseRoutes, mockApi, renderApp, respond, teacher } from "../test/mockApi";

const RESEARCH_STATEMENT = {
  version_no: 2,
  body: "這是研究說明全文。\n第二行：使用紀錄只用研究編號。",
  published_at: "2026-01-15T12:00:00.000Z",
};

describe("registration terms and research consent", () => {
  it("requires the terms before registering, and sends no research_consent when nothing is published", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "GET /api/research-statement": { statement: null },
      "POST /api/auth/google/register": { token: "tok-new", teacher: { ...teacher, school_track: "vocational" } },
    });
    const user = userEvent.setup();
    renderApp("/login/google?next=%2Fclasses");

    expect(await screen.findByRole("heading", { name: "完成註冊" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "服務條款" })).toHaveAttribute("href", "/terms");
    expect(screen.getByRole("link", { name: "服務條款" })).toHaveAttribute("target", "_blank");
    expect(screen.getByRole("link", { name: "隱私說明" })).toHaveAttribute("href", "/privacy");
    expect(screen.getByRole("link", { name: "隱私說明" })).toHaveAttribute("target", "_blank");
    expect(screen.queryByRole("checkbox", { name: "我同意把我在平台上的使用紀錄用於研究（選填）" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "查看研究說明" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "完成註冊" }));
    expect(screen.getByRole("alert")).toHaveTextContent("請選擇學校類型。");

    await user.click(screen.getByRole("radio", { name: "技高（技術型高中）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));
    expect(screen.getByRole("alert")).toHaveTextContent("請先同意服務條款。");
    expect(api.callsTo("POST", "/api/auth/google/register")).toHaveLength(0);

    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));

    expect(await screen.findByRole("heading", { name: "歡迎來到 Manna", level: 1 })).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "vocational",
      terms_version: TERMS_VERSION,
    });
  });

  it("sends agreed false when a statement is published and the research box is left unticked", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "GET /api/research-statement": { statement: RESEARCH_STATEMENT },
      "POST /api/auth/google/register": { token: "tok-new", teacher: { ...teacher, school_track: "general" } },
    });
    const user = userEvent.setup();
    renderApp("/login/google?next=%2Fclasses");

    expect(await screen.findByRole("heading", { name: "完成註冊" })).toBeInTheDocument();
    const researchBox = await screen.findByRole("checkbox", {
      name: "我同意把我在平台上的使用紀錄用於研究（選填）",
    });
    expect(researchBox).not.toBeChecked();
    expect(screen.getByRole("link", { name: "查看研究說明" })).toHaveAttribute("href", "/research-info");
    expect(screen.getByRole("link", { name: "查看研究說明" })).toHaveAttribute("target", "_blank");
    expect(screen.getByText(/不勾選也能正常使用，之後可以在「個人設定」更改。/)).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "普高（普通型高中）" }));
    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));

    expect(await screen.findByRole("heading", { name: "歡迎來到 Manna", level: 1 })).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "general",
      terms_version: TERMS_VERSION,
      research_consent: { agreed: false, version_no: 2 },
    });
  });

  it("sends agreed true when the research box is ticked", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "GET /api/research-statement": { statement: RESEARCH_STATEMENT },
      "POST /api/auth/google/register": { token: "tok-new", teacher: { ...teacher, school_track: "comprehensive" } },
    });
    const user = userEvent.setup();
    renderApp("/login/google?next=%2Fclasses");

    expect(await screen.findByRole("heading", { name: "完成註冊" })).toBeInTheDocument();
    await user.click(
      await screen.findByRole("checkbox", { name: "我同意把我在平台上的使用紀錄用於研究（選填）" }),
    );
    await user.click(screen.getByRole("radio", { name: "綜高（綜合型高中）" }));
    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));

    expect(await screen.findByRole("heading", { name: "歡迎來到 Manna", level: 1 })).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "comprehensive",
      terms_version: TERMS_VERSION,
      research_consent: { agreed: true, version_no: 2 },
    });
  });

  it("still lets her register when the research statement cannot be loaded", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "POST /api/auth/google/finish": { needs_registration: true },
      "GET /api/research-statement": respond(500, {
        error: { code: "internal", message: "伺服器錯誤。" },
      }),
      "POST /api/auth/google/register": { token: "tok-new", teacher: { ...teacher, school_track: "general" } },
    });
    const user = userEvent.setup();
    renderApp("/login/google?next=%2Fclasses");

    expect(await screen.findByRole("heading", { name: "完成註冊" })).toBeInTheDocument();
    await waitFor(() => expect(api.callsTo("GET", "/api/research-statement")).toHaveLength(1));
    expect(screen.queryByRole("checkbox", { name: "我同意把我在平台上的使用紀錄用於研究（選填）" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "普高（普通型高中）" }));
    await user.click(screen.getByRole("checkbox", { name: "我同意服務條款（必填）" }));
    await user.click(screen.getByRole("button", { name: "完成註冊" }));

    expect(await screen.findByRole("heading", { name: "歡迎來到 Manna", level: 1 })).toBeInTheDocument();
    expect(api.lastBody("POST", "/api/auth/google/register")).toEqual({
      school_track: "general",
      terms_version: TERMS_VERSION,
    });
  });

  it("shows the terms without a sign-in", async () => {
    mockApi({ ...baseRoutes() });
    renderApp("/terms");

    expect(await screen.findByRole("heading", { name: "服務條款", level: 1 })).toBeInTheDocument();
    expect(screen.getByText(`版本：${TERMS_VERSION}`)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "帳號" })).toBeInTheDocument();
    expect(screen.getByText(/Manna DLS 是國科會蔓娜計畫的研究型備課平台/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "研究使用另外問你" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "聯絡我們" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: CONTACT_EMAIL })).toHaveAttribute("href", `mailto:${CONTACT_EMAIL}`);
    expect(screen.getByText(new RegExp(CONTACT_PERSON))).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "隱私說明" })).toHaveAttribute("href", "/privacy");
    expect(screen.getByRole("link", { name: "關於蔓娜" })).toHaveAttribute("href", "/about");
    expect(screen.getByRole("link", { name: "回到登入頁" })).toHaveAttribute("href", "/login");
  });

  it("shows the published research statement without a sign-in", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/research-statement": { statement: RESEARCH_STATEMENT },
    });
    renderApp("/research-info");

    expect(await screen.findByRole("heading", { name: "研究說明", level: 1 })).toBeInTheDocument();
    expect(await screen.findByText("第 2 版，2026/01/15 發布")).toBeInTheDocument();
    expect(screen.getByText(/這是研究說明全文。/)).toBeInTheDocument();
    expect(screen.getByText(/第二行：使用紀錄只用研究編號。/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "回到登入頁" })).toHaveAttribute("href", "/login");
    expect(screen.getByRole("link", { name: "關於蔓娜" })).toHaveAttribute("href", "/about");
  });

  it("says there is no research statement yet when none is published", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/research-statement": { statement: null },
    });
    renderApp("/research-info");

    expect(await screen.findByRole("heading", { name: "研究說明", level: 1 })).toBeInTheDocument();
    expect(await screen.findByText("目前還沒有研究說明。")).toBeInTheDocument();
  });
});
