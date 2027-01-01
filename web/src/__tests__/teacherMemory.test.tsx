import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { MemorySettings } from "../components/admin/MemorySettings";
import type { PreferenceAnswers, TeacherMemory } from "../api/types";
import { baseRoutes, mockApi, preferences, renderApp, respond, signIn, type MockCall } from "../test/mockApi";

const row: TeacherMemory = {
  id: 1,
  kind: "choice_options",
  value: "3",
  statement: "選擇題使用 3 個選項。",
  valid_at: "2026-11-19T08:00:00Z",
  invalid_at: null,
  superseded_by: null,
  invalidation_reason: null,
  interaction_id: 4,
};

const memories = (items: TeacherMemory[], enabled = true) => ({
  memories: items,
  enabled,
  graph_enabled: false,
  index: null,
});

/** What the preview answers: one sentence per habit in the text. */
const found = (...candidates: object[]) => ({ candidates, note: null as string | null });

describe("confirmed teaching habits", () => {
  it("previews a replacement, queues it on 確認, remembers it only with 儲存我的偏好, and shows the old version", async () => {
    let items = [row];
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": () => memories(items, false),
      "POST /api/me/memories/preview": found({ id: 7, statement: "選擇題使用 4 個選項。", replaces_id: 1 }),
      "POST /api/me/memories": () => {
        items = [
          { ...row, invalid_at: "2026-11-19T09:00:00Z", superseded_by: 2, invalidation_reason: "replaced" },
          { ...row, id: 2, value: "4", statement: "選擇題使用 4 個選項。" },
        ];
        return { id: 2 };
      },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    expect(await screen.findByText(/主持人還沒開啟/)).toBeInTheDocument();
    await user.type(screen.getByLabelText("新增習慣"), "之後選擇題用四個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    expect(await screen.findByText(/會取代原本的：選擇題使用 3 個選項。/)).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "確認" }));
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getByText("選擇題使用 4 個選項。")).toBeInTheDocument();
    expect(screen.getByText("有變更尚未儲存")).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(api.lastBody("POST", "/api/me/memories")).toEqual({ candidate_id: 7, confirmed: true }));
    expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(0);
    expect(await screen.findByText(/記住 1 個新習慣/)).toBeInTheDocument();
    await user.click(screen.getByText(/以前的版本（1 個）/));
    expect(await screen.findByText(/已改成新的習慣/)).toBeInTheDocument();
  });

  it("不要這句 cancels the preview; confirming an already remembered habit says so", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": found({ id: 9, statement: "選擇題使用 3 個選項。", replaces_id: 1 }),
      "POST /api/me/memories": (call: MockCall) =>
        (call.body as { confirmed: boolean }).confirmed ? { id: 1, unchanged: true } : { ok: true, cancelled: true },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "之後選擇題三個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "不要這句" }));
    await waitFor(() => expect(api.lastBody("POST", "/api/me/memories")).toEqual({ candidate_id: 9, confirmed: false }));
    expect(draft).toHaveValue("之後選擇題三個選項");
    await user.click(await screen.findByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(await screen.findByText(/1 個習慣本來就記住了/)).toBeInTheDocument();
  });

  it("saves P1–P5 and the confirmed habit with one click", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "PUT /api/me/preferences": (call: MockCall) =>
        preferences((call.body as { answers: Partial<PreferenceAnswers> }).answers, {
          version_no: 2,
          source: "settings",
        }),
      "POST /api/me/memories/preview": found({ id: 5, statement: "每份學習單最後加一題反思。", replaces_id: null }),
      "POST /api/me/memories": { id: 3 },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.click(await screen.findByRole("radio", { name: "詳細" }));
    await user.type(screen.getByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1));
    expect(api.callsTo("POST", "/api/me/memories")).toHaveLength(1);
    expect(await screen.findByText(/已儲存（偏好存成第 2 版、記住 1 個新習慣）/)).toBeInTheDocument();
  });

  it("saves P1–P5 before the habits, then leaves without asking", async () => {
    const order: string[] = [];
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "PUT /api/me/preferences": (call: MockCall) => {
        order.push("PUT /api/me/preferences");
        return preferences((call.body as { answers: Partial<PreferenceAnswers> }).answers, {
          version_no: 2,
          source: "settings",
        });
      },
      "POST /api/me/memories/preview": found({ id: 5, statement: "每份學習單最後加一題反思。", replaces_id: null }),
      "POST /api/me/memories": () => {
        order.push("POST /api/me/memories");
        return { id: 3 };
      },
    });
    signIn();
    const user = userEvent.setup();
    const { router } = renderApp("/preferences");
    await user.click(await screen.findByRole("radio", { name: "詳細" }));
    await user.type(screen.getByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(order).toEqual(["PUT /api/me/preferences", "POST /api/me/memories"]));
    expect(screen.queryByText("有變更尚未儲存")).not.toBeInTheDocument();
    await act(() => router.navigate("/"));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1);
    expect(api.callsTo("POST", "/api/me/memories")).toHaveLength(1);
  });

  it("儲存後離開 waits for a save that is already running instead of saving again", async () => {
    let resolveSave: ((value: unknown) => void) | undefined;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "PUT /api/me/preferences": () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
      "POST /api/me/memories/preview": found({ id: 5, statement: "每份學習單最後加一題反思。", replaces_id: null }),
      "POST /api/me/memories": { id: 3 },
    });
    signIn();
    const user = userEvent.setup();
    const { router } = renderApp("/preferences");
    await user.click(await screen.findByRole("radio", { name: "詳細" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1));
    await act(() => router.navigate("/"));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "儲存後離開" }));
    await act(async () => {
      resolveSave?.(preferences({}, { version_no: 2, source: "settings" }));
    });
    expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1);
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
  });

  it("a second sentence that replaces the same habit takes the place of the first", async () => {
    let previews = 0;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": () => {
        previews += 1;
        return previews === 1
          ? found({ id: 21, statement: "選擇題使用 4 個選項。", replaces_id: 1 })
          : found({ id: 22, statement: "選擇題使用 5 個選項。", replaces_id: 1 });
      },
      "POST /api/me/memories": (call: MockCall) =>
        (call.body as { confirmed: boolean }).confirmed ? { id: 22 } : { ok: true, cancelled: true },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "之後選擇題用四個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.type(draft, "之後選擇題改用五個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    expect(
      await screen.findByText("已改用這一句，取代先前確認的「選擇題使用 4 個選項。」。"),
    ).toBeInTheDocument();
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getAllByRole("listitem")).toHaveLength(1);
    expect(within(queued).getByText("選擇題使用 5 個選項。")).toBeInTheDocument();
    expect(within(queued).queryByText("選擇題使用 4 個選項。")).not.toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories").map((c) => c.body)).toContainEqual({
      candidate_id: 21,
      confirmed: false,
    });
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() =>
      expect(
        api
          .callsTo("POST", "/api/me/memories")
          .filter((c) => (c.body as { confirmed: boolean }).confirmed)
          .map((c) => (c.body as { candidate_id: number }).candidate_id),
      ).toEqual([22]),
    );
  });

  it("a habit that is not remembered stays listed, is not sent again, and 重新整理 puts it back", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": found({ id: 6, statement: "每份學習單最後加一題反思。", replaces_id: null }),
      "POST /api/me/memories": respond(409, {
        error: { code: "conflict", message: "預覽已過期或已確認，請重新整理習慣。" },
      }),
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("預覽已過期");
    expect(draft).toHaveValue("");
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getByText(/沒有記住：/)).toBeInTheDocument();
    expect(within(queued).getByText("每份學習單最後加一題反思。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(
      api
        .callsTo("POST", "/api/me/memories")
        .filter((c) => (c.body as { confirmed: boolean }).confirmed),
    ).toHaveLength(1);
    expect(
      await screen.findByText("沒有記住的習慣要先按「重新整理」放回「新增習慣」，確認後才能儲存。"),
    ).toBeInTheDocument();
    await user.click(within(queued).getByRole("button", { name: /^重新整理/ }));
    expect(draft).toHaveValue("每份學習單最後加一題反思。");
    expect(screen.queryByRole("region", { name: "確認好、等你儲存的習慣" })).not.toBeInTheDocument();
  });

  it("停用 the habit a listed sentence replaces marks that sentence", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": found({ id: 31, statement: "選擇題使用 4 個選項。", replaces_id: 1 }),
      "DELETE /api/me/memories/1": { ok: true },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "之後選擇題用四個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(await screen.findByRole("button", { name: /停用：/ }));
    await user.click(screen.getByRole("button", { name: "確認停用" }));
    expect(
      await screen.findByText(/已停用這個習慣。\s*原本要取代它的句子要重新整理一次。/),
    ).toBeInTheDocument();
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getByText("沒有記住：它要取代的習慣已經停用了")).toBeInTheDocument();
    expect(api.callsTo("DELETE", "/api/me/memories/1")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(
      api
        .callsTo("POST", "/api/me/memories")
        .filter((c) => (c.body as { confirmed: boolean }).confirmed),
    ).toHaveLength(0);
    expect(
      await screen.findByText("沒有記住的習慣要先按「重新整理」放回「新增習慣」，確認後才能儲存。"),
    ).toBeInTheDocument();
  });

  it("儲存 with only typed words warns that they are not saved", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(
      await screen.findByText(
        "「新增習慣」裡的內容還沒確認，所以沒有存：按「整理後讓我確認」，確認後再儲存。",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText("沒有新的變更，不用儲存。")).not.toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories")).toHaveLength(0);
  });

  it("a habit that failed for a server error is sent again at the next save", async () => {
    let confirms = 0;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": found({ id: 41, statement: "每份學習單最後加一題反思。", replaces_id: null }),
      "POST /api/me/memories": (call: MockCall) => {
        if (!(call.body as { confirmed: boolean }).confirmed) return { ok: true, cancelled: true };
        confirms += 1;
        return confirms === 1
          ? respond(500, { error: { code: "internal", message: "伺服器發生錯誤，請稍後再試。" } })
          : { id: 3 };
      },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(
      await screen.findByText(/「每份學習單最後加一題反思。」沒有記住：.*再儲存一次就會再試。/),
    ).toBeInTheDocument();
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getByText("每份學習單最後加一題反思。")).toBeInTheDocument();
    expect(within(queued).queryByText(/沒有記住：/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() =>
      expect(
        api
          .callsTo("POST", "/api/me/memories")
          .filter((c) => (c.body as { confirmed: boolean }).confirmed)
          .map((c) => (c.body as { candidate_id: number }).candidate_id),
      ).toEqual([41, 41]),
    );
    expect(await screen.findByText(/記住 1 個新習慣/)).toBeInTheDocument();
  });

  it("a habit that failed for a lost connection is sent again at the next save", async () => {
    let confirms = 0;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": found({ id: 42, statement: "每份學習單最後加一題反思。", replaces_id: null }),
      "POST /api/me/memories": (call: MockCall) => {
        if (!(call.body as { confirmed: boolean }).confirmed) return { ok: true, cancelled: true };
        confirms += 1;
        if (confirms === 1) throw new TypeError("Failed to fetch");
        return { id: 3 };
      },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(
      await screen.findByText(/「每份學習單最後加一題反思。」沒有記住：.*再儲存一次就會再試。/),
    ).toBeInTheDocument();
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getByText("每份學習單最後加一題反思。")).toBeInTheDocument();
    expect(within(queued).queryByText(/沒有記住：/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() =>
      expect(
        api
          .callsTo("POST", "/api/me/memories")
          .filter((c) => (c.body as { confirmed: boolean }).confirmed)
          .map((c) => (c.body as { candidate_id: number }).candidate_id),
      ).toEqual([42, 42]),
    );
    expect(await screen.findByText(/記住 1 個新習慣/)).toBeInTheDocument();
  });

  it("a new sentence replaces a failed habit for the same slot", async () => {
    let previews = 0;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "POST /api/me/memories/preview": () => {
        previews += 1;
        return previews === 1
          ? found({ id: 71, statement: "選擇題使用 4 個選項。", replaces_id: 1 })
          : found({ id: 72, statement: "選擇題使用 5 個選項。", replaces_id: 1 });
      },
      "POST /api/me/memories": (call: MockCall) => {
        const body = call.body as { candidate_id: number; confirmed: boolean };
        if (!body.confirmed) return { ok: true, cancelled: true };
        return body.candidate_id === 71
          ? respond(409, { error: { code: "conflict", message: "習慣已變更，請重新整理並確認取代的項目。" } })
          : { id: 2 };
      },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "之後選擇題用四個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    const failed = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(failed).getByText(/沒有記住：/)).toBeInTheDocument();
    await user.type(draft, "之後選擇題改用五個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getAllByRole("listitem")).toHaveLength(1);
    expect(within(queued).getByText("選擇題使用 5 個選項。")).toBeInTheDocument();
    expect(within(queued).queryByText(/沒有記住：/)).not.toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories").map((c) => c.body)).toContainEqual({
      candidate_id: 71,
      confirmed: false,
    });
  });

  it("a link clicked while the save runs is followed once the save succeeds", async () => {
    let resolveSave: ((value: unknown) => void) | undefined;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "PUT /api/me/preferences": () =>
        new Promise((resolve) => {
          resolveSave = resolve;
        }),
    });
    signIn();
    const user = userEvent.setup();
    const { router } = renderApp("/preferences");
    await user.click(await screen.findByRole("radio", { name: "詳細" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1));
    await act(() => router.navigate("/"));
    await screen.findByRole("alertdialog");
    await act(async () => {
      resolveSave?.(preferences({}, { version_no: 2, source: "settings" }));
    });
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1);
  });

  it("儲存後離開 with typed words leaves once the answers are saved", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "PUT /api/me/preferences": (call: MockCall) =>
        preferences((call.body as { answers: Partial<PreferenceAnswers> }).answers, {
          version_no: 2,
          source: "settings",
        }),
    });
    signIn();
    const user = userEvent.setup();
    const { router } = renderApp("/preferences");
    await user.click(await screen.findByRole("radio", { name: "詳細" }));
    await user.type(await screen.findByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await act(() => router.navigate("/"));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByRole("button", { name: "儲存後離開" })).toBeInTheDocument();
    expect(within(dialog).getByText(/「新增習慣」裡還沒確認的內容不會儲存。/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "儲存後離開" }));
    await waitFor(() => expect(api.callsTo("PUT", "/api/me/preferences")).toHaveLength(1));
    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
  });

  it("two sentences of the same closed kind keep only the later one", async () => {
    let previews = 0;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([]),
      "POST /api/me/memories/preview": () => {
        previews += 1;
        return previews === 1
          ? found({ id: 51, statement: "選擇題使用 4 個選項。", replaces_id: null, kind: "choice_options" })
          : found({ id: 52, statement: "選擇題使用 5 個選項。", replaces_id: null, kind: "choice_options" });
      },
      "POST /api/me/memories": (call: MockCall) =>
        (call.body as { confirmed: boolean }).confirmed ? { id: 52 } : { ok: true, cancelled: true },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "之後選擇題用四個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.type(draft, "之後選擇題改用五個選項");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getAllByRole("listitem")).toHaveLength(1);
    expect(within(queued).getByText("選擇題使用 5 個選項。")).toBeInTheDocument();
    expect(within(queued).queryByText("選擇題使用 4 個選項。")).not.toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories").map((c) => c.body)).toContainEqual({
      candidate_id: 51,
      confirmed: false,
    });
  });

  it("two free-form sentences that replace nothing are both kept", async () => {
    let previews = 0;
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([]),
      "POST /api/me/memories/preview": () => {
        previews += 1;
        return previews === 1
          ? found({ id: 61, statement: "每份學習單最後加一題反思。", replaces_id: null, kind: "custom" })
          : found({ id: 62, statement: "題目都標上段落編號。", replaces_id: null, kind: "custom" });
      },
      "POST /api/me/memories": { id: 62 },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "之後每份學習單最後加一題反思");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    await user.type(draft, "之後題目都標上段落編號");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).getAllByRole("listitem")).toHaveLength(2);
    expect(within(queued).getByText("每份學習單最後加一題反思。")).toBeInTheDocument();
    expect(within(queued).getByText("題目都標上段落編號。")).toBeInTheDocument();
    const bodies = api.callsTo("POST", "/api/me/memories").map((c) => c.body);
    expect(bodies.filter((body) => (body as { confirmed: boolean }).confirmed === false)).toHaveLength(0);
  });

  it("one text with three habits gives three sentences, each confirmed or dropped on its own", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([]),
      "POST /api/me/memories/preview": {
        ...found(
          { id: 81, statement: "選擇題使用 3 個選項。", replaces_id: null, kind: "choice_options" },
          { id: 82, statement: "每份學習單最後加一題反思。", replaces_id: null, kind: "custom" },
          { id: 83, statement: "題目都標上段落編號。", replaces_id: null, kind: "custom" },
        ),
        note: "含有學生或個人資訊的部分沒有整理進來，Manna 不會記住。",
      },
      "POST /api/me/memories": (call: MockCall) =>
        (call.body as { confirmed: boolean }).confirmed ? { id: 9 } : { ok: true, cancelled: true },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    const draft = await screen.findByLabelText("新增習慣");
    await user.type(draft, "選擇題三個選項，最後加一題反思，題目標段落編號");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    const preview = await screen.findByRole("region", { name: "確認這個習慣" });
    expect(within(preview).getByText(/整理成 3 個習慣/)).toBeInTheDocument();
    expect(within(preview).getByText(/個人資訊的部分沒有整理進來/)).toBeInTheDocument();
    await user.click(within(preview).getByRole("button", { name: "確認：選擇題使用 3 個選項。" }));
    // The other sentences and the words stay until every one is answered.
    expect(draft).not.toHaveValue("");
    await user.click(within(preview).getByRole("button", { name: "不要這句：每份學習單最後加一題反思。" }));
    await user.click(await screen.findByRole("button", { name: "確認" }));
    expect(draft).toHaveValue("");
    expect(screen.queryByRole("region", { name: "確認這個習慣" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    expect(await screen.findByText(/記住 2 個新習慣/)).toBeInTheDocument();
    expect(api.callsTo("POST", "/api/me/memories").map((c) => c.body)).toEqual([
      { candidate_id: 82, confirmed: false },
      { candidate_id: 81, confirmed: true },
      { candidate_id: 83, confirmed: true },
    ]);
  });

  it("a sentence like an old habit: 兩個都留 remembers it without replacing anything", async () => {
    const old: TeacherMemory = { ...row, kind: "custom", value: "每份學習單最後加一題反思。", statement: "每份學習單最後加一題反思。", scope: "content" };
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([old]),
      "POST /api/me/memories/preview": found({ id: 91, statement: "每份學習單最後寫一個學到的單字。", replaces_id: 1, kind: "custom" }),
      "POST /api/me/memories": { id: 2 },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "最後寫一個學到的單字");
    await user.click(screen.getByRole("button", { name: "整理後讓我確認" }));
    expect(await screen.findByText("和這個習慣很像：每份學習單最後加一題反思。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "取代舊的" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "兩個都留" }));
    const queued = await screen.findByRole("region", { name: "確認好、等你儲存的習慣" });
    expect(within(queued).queryByText(/會取代原本的/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() =>
      expect(api.lastBody("POST", "/api/me/memories")).toEqual({ candidate_id: 91, confirmed: true, keep_both: true }),
    );
  });

  it("asks before leaving with unsaved changes", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
    });
    signIn();
    const user = userEvent.setup();
    const { router } = renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await act(() => router.navigate("/"));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByRole("heading", { name: "還有沒儲存的內容" })).toBeInTheDocument();
  });

  it("only unconfirmed words: the leave dialog offers no save", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
    });
    signIn();
    const user = userEvent.setup();
    const { router } = renderApp("/preferences");
    await user.type(await screen.findByLabelText("新增習慣"), "之後每份學習單最後加一題反思");
    await act(() => router.navigate("/"));
    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByText("「新增習慣」裡的內容還沒確認，離開這頁就不會保留。"),
    ).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "儲存後離開" })).not.toBeInTheDocument();
  });

  it("hides 搜尋習慣 until there are six habits", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
    });
    signIn();
    const one = renderApp("/preferences");
    expect(await screen.findByText(/目前記住 1 個習慣/)).toBeInTheDocument();
    expect(screen.queryByLabelText("搜尋習慣")).not.toBeInTheDocument();
    one.unmount();

    const six = [row, ...[2, 3, 4, 5, 6].map((id) => ({ ...row, id, statement: `第 ${id} 個習慣。` }))];
    mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories(six),
    });
    renderApp("/preferences");
    expect(await screen.findByLabelText("搜尋習慣")).toBeInTheDocument();
  });

  it("停用 needs its own confirmation", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/me/memories": memories([row]),
      "DELETE /api/me/memories/1": { ok: true },
    });
    signIn();
    const user = userEvent.setup();
    renderApp("/preferences");
    await user.click(await screen.findByRole("button", { name: /停用：/ }));
    expect(api.callsTo("DELETE", "/api/me/memories/1")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "確認停用" }));
    await waitFor(() => expect(api.callsTo("DELETE", "/api/me/memories/1")).toHaveLength(1));
    expect(await screen.findByText(/已停用這個習慣/)).toBeInTheDocument();
  });
});

describe("MemorySettings", () => {
  it("shows that incompatible services use Postgres without blocking settings", async () => {
    mockApi({
      "GET /api/admin/memory-settings": { enabled: true, graph_enabled: true },
      "GET /api/admin/memory-index": { pending: 1, failed: 0, compatible: false, sidecar: null },
    });
    render(<MemorySettings />);
    expect(await screen.findByText(/目前只使用 Postgres/)).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /讓已確認的學習單設計習慣/ })).toBeChecked();
  });

  it("keeps pending work visible while the current model cannot index", async () => {
    mockApi({
      "GET /api/admin/memory-settings": { enabled: true, graph_enabled: true },
      "GET /api/admin/memory-index": { pending: 2, failed: 0, providers_ready: false, compatible: true },
    });
    render(<MemorySettings />);
    expect(await screen.findByText(/模型設定可用後會自動接續同步/)).toBeInTheDocument();
    expect(screen.getByText(/索引待同步：2/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "從正本重建記憶索引" })).toBeEnabled();
    expect(screen.queryByText(/尚未設定 Graphiti/)).not.toBeInTheDocument();
  });

  it("lets the PI enable memory and request a rebuild", async () => {
    const api = mockApi({
      "GET /api/admin/memory-settings": { enabled: false, graph_enabled: true },
      "GET /api/admin/memory-index": { pending: 2, failed: 0 },
      "PUT /api/admin/memory-settings": { enabled: true, graph_enabled: true },
      "POST /api/admin/memory-index/rebuild": { ok: true },
    });
    const user = userEvent.setup();
    render(<MemorySettings />);
    const toggle = await screen.findByRole("checkbox", { name: /讓已確認的學習單設計習慣/ });
    expect(toggle).not.toBeChecked();
    const wide = screen.getByRole("checkbox", { name: /放寬備課習慣偵測/ });
    expect(wide).toBeDisabled();
    expect(wide).not.toBeChecked();
    await user.click(toggle);
    expect(await screen.findByText("已開放讓學習單設計習慣影響產生結果。")).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/admin/memory-settings")).toEqual({ enabled: true });
    await user.click(wide);
    await screen.findByText("已放寬備課習慣偵測。");
    expect(api.lastBody("PUT", "/api/admin/memory-settings")).toEqual({ enabled: true, wide_detection: true });
    await user.click(screen.getByRole("button", { name: "從正本重建記憶索引" }));
    await waitFor(() => expect(api.callsTo("POST", "/api/admin/memory-index/rebuild")).toHaveLength(1));
  });
});
