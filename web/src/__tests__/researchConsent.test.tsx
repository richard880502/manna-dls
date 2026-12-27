import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { MyResearchConsent, ResearchStatement } from "../api/types";
import { ResearchConsentSection } from "../components/consent/ResearchConsentSection";
import { date } from "../lib/time";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const CONSENT = "/api/me/research-consent";

const statement = (overrides: Partial<ResearchStatement> = {}): ResearchStatement => ({
  version_no: 3,
  body: "研究說明內容\n第二行",
  published_at: "2026-01-15T04:00:00Z",
  ...overrides,
});

const consent = (overrides: Partial<MyResearchConsent> = {}): MyResearchConsent => ({
  status: "pending",
  decided_at: null,
  version_no: null,
  statement: statement(),
  ...overrides,
});

const decided = (status: "agreed" | "declined", overrides: Partial<MyResearchConsent> = {}): MyResearchConsent =>
  consent({
    status,
    decided_at: "2026-01-15T04:00:00Z",
    version_no: 3,
    ...overrides,
  });

/** The home page, where the question is asked. */
function openHome(value: MyResearchConsent, put: MyResearchConsent | ReturnType<typeof respond>) {
  signIn();
  const api = mockApi({ ...baseRoutes(), [`GET ${CONSENT}`]: value, [`PUT ${CONSENT}`]: put });
  const view = renderApp("/");
  return { ...view, api, user: userEvent.setup() };
}

function renderSection(
  value: MyResearchConsent,
  put: MyResearchConsent | ReturnType<typeof respond> = value,
) {
  signIn();
  const api = mockApi({ [`PUT ${CONSENT}`]: put });
  const onChange = vi.fn();
  const view = render(<ResearchConsentSection consent={value} onChange={onChange} />);
  return { ...view, api, onChange, user: userEvent.setup() };
}

const dialog = () => screen.queryByRole("dialog", { name: "研究資料使用" });
const findDialog = async () => within(await screen.findByRole("dialog", { name: "研究資料使用" }));

describe("首頁詢問研究資料使用", () => {
  it("asks a pending teacher and sends the PUT body for 同意", async () => {
    const { api, user } = openHome(consent(), decided("agreed"));
    const box = await findDialog();
    expect(
      box.getByText("你願意讓我們把你在平台上的使用紀錄用於研究嗎？同意或不同意都可以，不影響你使用 Manna。"),
    ).toBeInTheDocument();
    expect(box.getByRole("region", { name: "研究說明" })).toHaveTextContent("研究說明內容");
    expect(box.getByText("之後可以在「個人設定」更改。")).toBeInTheDocument();
    await user.click(box.getByRole("button", { name: "同意" }));
    expect(api.lastBody("PUT", CONSENT)).toEqual({ agreed: true, version_no: 3, source: "prompt" });
    await waitFor(() => expect(dialog()).not.toBeInTheDocument());
  });

  it("sends the PUT body for 不同意", async () => {
    const { api, user } = openHome(consent(), decided("declined"));
    const box = await findDialog();
    await user.click(box.getByRole("button", { name: "不同意" }));
    expect(api.lastBody("PUT", CONSENT)).toEqual({ agreed: false, version_no: 3, source: "prompt" });
    await waitFor(() => expect(dialog()).not.toBeInTheDocument());
  });

  it("does not appear when nothing is published", async () => {
    const { api } = openHome(consent({ statement: null }), decided("agreed"));
    await waitFor(() => expect(api.callsTo("GET", CONSENT)).toHaveLength(1));
    expect(dialog()).not.toBeInTheDocument();
  });

  it("does not appear when already decided", async () => {
    const { api } = openHome(decided("agreed"), decided("agreed"));
    await waitFor(() => expect(api.callsTo("GET", CONSENT)).toHaveLength(1));
    expect(dialog()).not.toBeInTheDocument();
  });

  it("之後再說 is no answer, and the question does not come back in the same tab", async () => {
    const { api, user, router } = openHome(consent(), decided("agreed"));
    const box = await findDialog();
    await user.click(box.getByRole("button", { name: "之後再說" }));
    expect(dialog()).not.toBeInTheDocument();
    expect(api.callsTo("PUT", CONSENT)).toHaveLength(0);
    await act(() => router.navigate("/classes"));
    await act(() => router.navigate("/"));
    await waitFor(() => expect(api.callsTo("GET", CONSENT)).toHaveLength(2));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toBeInTheDocument());
    expect(dialog()).not.toBeInTheDocument();
  });

  it("keeps the window open on an error", async () => {
    const { api, user } = openHome(
      consent(),
      respond(500, { error: { code: "internal", message: "伺服器發生錯誤" } }),
    );
    const box = await findDialog();
    await user.click(box.getByRole("button", { name: "同意" }));
    expect(await screen.findByText("伺服器發生錯誤")).toBeInTheDocument();
    expect(dialog()).toBeInTheDocument();
    expect(api.callsTo("PUT", CONSENT)).toHaveLength(1);
  });
});

describe("個人設定的研究資料使用", () => {
  it("shows the pending state", () => {
    renderSection(consent());
    expect(screen.getByText("你還沒有回答要不要把使用紀錄用於研究。")).toBeInTheDocument();
    expect(
      screen.getByText("同意或不同意都不影響你使用 Manna。撤回之後，新的研究匯出不會再包含你的資料。"),
    ).toBeInTheDocument();
    expect(screen.getByText("研究說明（第 3 版）")).toBeInTheDocument();
    expect(screen.getByText(/研究說明內容/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "同意" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "不同意" })).toBeInTheDocument();
  });

  it("shows the agreed state", () => {
    renderSection(decided("agreed"));
    expect(
      screen.getByText(`你同意把使用紀錄用於研究（${date("2026-01-15T04:00:00Z")}，研究說明第 3 版）。`),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "撤回同意" })).toBeInTheDocument();
  });

  it("shows the declined state", () => {
    renderSection(decided("declined"));
    expect(
      screen.getByText(`你沒有同意把使用紀錄用於研究（${date("2026-01-15T04:00:00Z")}，研究說明第 3 版）。`),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "改成同意" })).toBeInTheDocument();
  });

  it("renders only the state line when there is no statement", () => {
    renderSection(decided("agreed", { statement: null }));
    expect(
      screen.getByText(`你同意把使用紀錄用於研究（${date("2026-01-15T04:00:00Z")}，研究說明第 3 版）。`),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByText("研究說明（第 3 版）")).not.toBeInTheDocument();
  });

  it("withdraws with the settings PUT body", async () => {
    const next = decided("declined");
    const { api, onChange, user } = renderSection(decided("agreed"), next);
    await user.click(screen.getByRole("button", { name: "撤回同意" }));
    expect(api.lastBody("PUT", CONSENT)).toEqual({ agreed: false, version_no: 3, source: "settings" });
    expect(onChange).toHaveBeenCalledWith(next);
    expect(await screen.findByRole("status")).toHaveTextContent("已更新。");
  });

  it("is a part of 「個人設定」 once a statement is published, and follows the new answer", async () => {
    signIn();
    mockApi({ ...baseRoutes(), [`GET ${CONSENT}`]: decided("agreed"), [`PUT ${CONSENT}`]: decided("declined") });
    const user = userEvent.setup();
    renderApp("/settings");
    const section = within(await screen.findByRole("region", { name: "研究資料使用" }));
    await user.click(section.getByRole("button", { name: "撤回同意" }));
    expect(await section.findByRole("button", { name: "改成同意" })).toBeInTheDocument();
  });

  it("is left out of 「個人設定」 while nothing is published", async () => {
    signIn();
    const api = mockApi(baseRoutes());
    renderApp("/settings");
    await waitFor(() => expect(api.callsTo("GET", CONSENT)).toHaveLength(1));
    expect(await screen.findByRole("heading", { name: "個人設定", level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "研究資料使用" })).not.toBeInTheDocument();
  });
});
