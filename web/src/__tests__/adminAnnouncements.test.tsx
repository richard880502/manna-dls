import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { AdminAnnouncement } from "../api/types";
import { baseRoutes, mockApi, piTeacher, renderApp, respond, signIn } from "../test/mockApi";

const LIST = "/api/admin/announcements";

const item = (over: Partial<AdminAnnouncement> = {}): AdminAnnouncement => ({
  id: 7,
  title: "學習單可以混合了",
  body: "第一行\n第二行",
  popup: true,
  status: "published",
  created_at: "2026-12-20T02:00:00Z",
  updated_at: "2026-12-20T02:00:00Z",
  published_at: "2026-12-20T02:00:00Z",
  recipients: 30,
  seen: 12,
  ...over,
});

function open(items: AdminAnnouncement[], extra: Record<string, unknown> = {}) {
  signIn();
  const api = mockApi({ ...baseRoutes(), "GET /api/me": piTeacher, [`GET ${LIST}`]: { items }, ...extra });
  renderApp("/admin?tab=announcements");
  return { api, user: userEvent.setup() };
}

async function form() {
  return within(await screen.findByRole("region", { name: /寫公告|修改公告/ }));
}

async function write(user: ReturnType<typeof userEvent.setup>) {
  const view = await form();
  await user.type(view.getByLabelText("標題"), "新功能");
  await user.type(view.getByLabelText("內容"), "第一行{Enter}第二行");
  return view;
}

describe("後台管理：公告", () => {
  it("publishes only after the confirm step", async () => {
    const { api, user } = open([], { [`POST ${LIST}`]: respond(201, item()) });
    expect(await screen.findByText("還沒有公告。")).toBeInTheDocument();
    const view = await write(user);
    await user.click(view.getByRole("radio", { name: /^只放鈴鐺/ }));
    await user.click(view.getByRole("button", { name: "發布" }));
    expect(view.getByText("發布後，所有老師都會收到。要發布嗎？")).toBeInTheDocument();
    expect(api.callsTo("POST", LIST)).toHaveLength(0);
    await user.click(view.getByRole("button", { name: "確定發布" }));
    await waitFor(() => expect(view.getByLabelText("標題")).toHaveValue(""));
    expect(api.lastBody("POST", LIST)).toEqual({ title: "新功能", body: "第一行\n第二行", popup: false, publish: true });
  });

  it("saves a draft, as a window by default", async () => {
    const { api, user } = open([], { [`POST ${LIST}`]: respond(201, item({ status: "draft" })) });
    const view = await write(user);
    await user.click(view.getByRole("button", { name: "存成草稿" }));
    await waitFor(() => expect(view.getByLabelText("內容")).toHaveValue(""));
    expect(api.lastBody("POST", LIST)).toEqual({ title: "新功能", body: "第一行\n第二行", popup: true, publish: false });
  });

  it("keeps the words and says why when the server refuses", async () => {
    const { user } = open([], {
      [`POST ${LIST}`]: respond(400, { error: { code: "bad_request", message: "標題最多 60 個字。" } }),
    });
    const view = await write(user);
    await user.click(view.getByRole("button", { name: "存成草稿" }));
    expect(await view.findByRole("alert")).toHaveTextContent("標題最多 60 個字。");
    expect(view.getByLabelText("標題")).toHaveValue("新功能");
    expect(view.getByLabelText("內容")).toHaveValue("第一行\n第二行");
  });

  it("lists who has seen it and withdraws after asking", async () => {
    const { api, user } = open([item()], {
      [`POST ${LIST}/7/withdraw`]: item({ status: "withdrawn" }),
    });
    expect(await screen.findByText(/看過 12／30 位/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "收回「學習單可以混合了」" }));
    expect(screen.getByText("收回後，老師就看不到這則公告了。要收回嗎？")).toBeInTheDocument();
    expect(api.callsTo("POST", `${LIST}/7/withdraw`)).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "確定收回" }));
    await waitFor(() => expect(api.callsTo("POST", `${LIST}/7/withdraw`)).toHaveLength(1));
    await waitFor(() => expect(api.callsTo("GET", LIST)).toHaveLength(2));
  });

  it("only saves when editing a published one", async () => {
    const { api, user } = open([item()], { [`PATCH ${LIST}/7`]: item() });
    await user.click(await screen.findByRole("button", { name: "修改「學習單可以混合了」" }));
    const view = await form();
    expect(view.getByText("已經看過的老師不會再收到通知。")).toBeInTheDocument();
    expect(view.queryByRole("button", { name: "發布" })).not.toBeInTheDocument();
    expect(view.queryByRole("button", { name: "存成草稿" })).not.toBeInTheDocument();
    await user.type(view.getByLabelText("標題"), "！");
    await user.click(view.getByRole("button", { name: "儲存修改" }));
    await waitFor(() => expect(view.getByLabelText("標題")).toHaveValue(""));
    expect(api.lastBody("PATCH", `${LIST}/7`)).toEqual({ title: "學習單可以混合了！", body: "第一行\n第二行", popup: true });
  });

  it("publishes an edited draft with its new words", async () => {
    const { api, user } = open([item({ status: "draft", published_at: null })], {
      [`PATCH ${LIST}/7`]: item(),
      [`POST ${LIST}/7/publish`]: item(),
    });
    await user.click(await screen.findByRole("button", { name: "修改「學習單可以混合了」" }));
    const view = await form();
    await user.type(view.getByLabelText("標題"), "！");
    await user.click(view.getByRole("button", { name: "發布" }));
    await user.click(view.getByRole("button", { name: "確定發布" }));
    await waitFor(() => expect(api.callsTo("POST", `${LIST}/7/publish`)).toHaveLength(1));
    expect(api.lastBody("PATCH", `${LIST}/7`)).toMatchObject({ title: "學習單可以混合了！" });
    const changes = api.calls.filter((call) => call.method !== "GET").map((call) => call.method);
    expect(changes).toEqual(["PATCH", "POST"]);
  });
});
