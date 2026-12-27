import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { AdminResearchStatements } from "../api/types";
import { date } from "../lib/time";
import { baseRoutes, mockApi, piTeacher, renderApp, respond, signIn } from "../test/mockApi";

const URL = "/api/admin/research-statements";
const AT = "2026-12-20T02:00:00Z";
const FIRST_QUESTION = "發布後，新老師註冊時和現有老師下次打開首頁時，都會被問一次是否同意。要發布嗎？";
const LATER_QUESTION = "發布後，之後回答的老師會看到這一版；已經回答的老師維持原本的決定。要發布嗎？";

const version = (version_no: number, body: string) => ({ version_no, body, published_at: AT, published_by: "T-2026-001" });
const list = (...items: AdminResearchStatements["items"]): AdminResearchStatements => ({
  items,
  counts: { agreed: 3, declined: 2, pending: 5 },
});

async function open(routes: Record<string, unknown>) {
  signIn();
  const api = mockApi({ ...baseRoutes(), "GET /api/me": piTeacher, ...routes });
  renderApp("/admin?tab=settings");
  const view = within(await screen.findByRole("region", { name: "研究說明" }));
  return { api, view, user: userEvent.setup() };
}

describe("後台管理：研究說明", () => {
  it("publishes the first version after the confirm step", async () => {
    let saved = list();
    const { api, view, user } = await open({
      [`GET ${URL}`]: () => saved,
      [`POST ${URL}`]: () => {
        saved = list(version(1, "第一行\n第二行"));
        return respond(201, { version_no: 1, body: "第一行\n第二行", published_at: AT });
      },
    });
    expect(await view.findByText("還沒有發布。發布之前，不會問老師要不要同意，研究匯出也照舊。")).toBeInTheDocument();
    expect(view.getByRole("button", { name: "發布" })).toBeDisabled();
    await user.type(view.getByLabelText("內容"), "第一行{Enter}第二行");
    await user.click(view.getByRole("button", { name: "發布" }));
    expect(view.getByText(FIRST_QUESTION)).toBeInTheDocument();
    expect(api.callsTo("POST", URL)).toHaveLength(0);
    await user.click(view.getByRole("button", { name: "確定發布" }));
    expect(await view.findByRole("status")).toHaveTextContent("已發布第 1 版。");
    expect(api.lastBody("POST", URL)).toEqual({ body: "第一行\n第二行" });
    expect(await view.findByText(/目前是第 1 版/)).toBeInTheDocument();
    expect(view.getByLabelText("內容")).toHaveValue("第一行\n第二行");
    expect(view.getByRole("button", { name: "發布" })).toBeDisabled();
  });

  it("shows the current version and the counts, and publishes only changed text", async () => {
    const { view, user } = await open({ [`GET ${URL}`]: list(version(2, "現在的說明")) });
    expect(
      await view.findByText(`目前是第 2 版，${date(AT)} 發布。同意 3 人、不同意 2 人、還沒回答 5 人。研究匯出只含同意的老師。`),
    ).toBeInTheDocument();
    const box = view.getByLabelText("內容");
    expect(box).toHaveValue("現在的說明");
    expect(view.getByRole("button", { name: "發布" })).toBeDisabled();
    await user.type(box, "  ");
    expect(view.getByRole("button", { name: "發布" })).toBeDisabled();
    await user.type(box, "補充");
    await user.click(view.getByRole("button", { name: "發布" }));
    expect(view.getByText(LATER_QUESTION)).toBeInTheDocument();
  });

  it("keeps the typed text and says why when the server refuses", async () => {
    const message = "剛剛有人發布了新版本，請重新整理。";
    const { api, view, user } = await open({
      [`GET ${URL}`]: list(version(1, "舊的")),
      [`POST ${URL}`]: respond(409, { error: { code: "conflict", message } }),
    });
    await waitFor(() => expect(view.getByLabelText("內容")).toHaveValue("舊的"));
    await user.type(view.getByLabelText("內容"), "和新的");
    await user.click(view.getByRole("button", { name: "發布" }));
    await user.click(view.getByRole("button", { name: "確定發布" }));
    expect(await view.findByRole("alert")).toHaveTextContent(message);
    await waitFor(() => expect(api.callsTo("GET", URL)).toHaveLength(2));
    expect(view.getByLabelText("內容")).toHaveValue("舊的和新的");
    expect(view.queryByRole("status")).not.toBeInTheDocument();
  });

  it("lists the earlier versions", async () => {
    const { view } = await open({ [`GET ${URL}`]: list(version(3, "第三版"), version(2, "第二版"), version(1, "第一版")) });
    expect(await view.findByText("先前的版本（2）")).toBeInTheDocument();
    expect(view.getByText(`第 2 版，${date(AT)} 發布（T-2026-001）`)).toBeInTheDocument();
    expect(view.getByText("第二版")).toBeInTheDocument();
    expect(view.getByText("第一版")).toBeInTheDocument();
  });
});
