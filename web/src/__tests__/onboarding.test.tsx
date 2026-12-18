import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { SavePreferencesRequest } from "../api/types";
import { baseRoutes, mockApi, preferences, renderApp, signIn, type MockCall } from "../test/mockApi";

const PREFS = "/api/me/preferences";

const echoPreferences =
  (extra: Parameters<typeof preferences>[1] = {}) =>
  (call: MockCall) => {
    const body = call.body as SavePreferencesRequest;
    return preferences(body.answers, { skipped: body.skipped, source: body.source, ...extra });
  };

describe("備課偏好 is optional", () => {
  it("a teacher who never answered it goes straight to 首頁; the gear leads to 備課偏好, which no longer asks P1", async () => {
    signIn();
    const api = mockApi({ ...baseRoutes({}, null), [`PUT ${PREFS}`]: echoPreferences() });
    const user = userEvent.setup();
    renderApp("/");
    expect(await screen.findByRole("heading", { name: "今天想準備什麼？", level: 2 })).toBeInTheDocument();
    expect(screen.queryByText(/初次使用設定/)).not.toBeInTheDocument();
    expect(api.callsTo("PUT", PREFS)).toHaveLength(0);

    await user.click(screen.getByRole("link", { name: "我的備課偏好" }));
    expect(await screen.findByText("尚未設定")).toBeInTheDocument();
    // P1 is asked in 個人檔案 now, so the 備課偏好 tab shows no 開始任教學年度 field.
    expect(screen.queryByRole("spinbutton", { name: "開始任教的學年度" })).not.toBeInTheDocument();
    // The tab and the intro's pointer to where P1 went both lead to 個人檔案.
    for (const link of screen.getAllByRole("link", { name: "個人檔案" })) expect(link).toHaveAttribute("href", "/settings");
  });

  it("個人檔案 asks P1 and shows the years of teaching", async () => {
    signIn();
    const api = mockApi({ ...baseRoutes({}, null), [`PUT ${PREFS}`]: echoPreferences() });
    const user = userEvent.setup();
    renderApp("/settings");

    await user.type(await screen.findByRole("spinbutton", { name: "開始任教的學年度" }), "105");
    expect(screen.getByText(/目前年資：10 年/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(api.callsTo("PUT", PREFS)).toHaveLength(1));
    expect(api.lastBody("PUT", PREFS)).toMatchObject({
      answers: { experience: null, teaching_start_year: 105, teaching_break_years: 0, class_profile: "" },
      skipped: false,
      source: "settings",
    });
  });
});

describe("我的備課偏好 page", () => {
  it("shows the current version, edits the answers and saves a new version with source settings", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(
        {},
        preferences(
          { experience: "10+", hardest: ["material"], detail: "medium", class_profile: "高二" },
          { version_no: 3, source: "settings" },
        ),
      ),
      [`PUT ${PREFS}`]: echoPreferences({ version_no: 4 }),
    });
    const user = userEvent.setup();
    renderApp("/settings/preferences");

    expect(await screen.findByText(/目前第 3 版/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "我的備課偏好" })).toHaveAttribute("href", "/settings/preferences");
    // The questions load separately from the version shown above.
    expect(await screen.findByRole("checkbox", { name: "尋找合適教材" })).toBeChecked();
    // The old P1 bracket is not a choice here (P1 is in 個人檔案) and is saved again unchanged.
    expect(screen.queryByRole("radio", { name: "10 年以上" })).not.toBeInTheDocument();
    // P1 is asked in 個人檔案, so the 備課偏好 tab shows no 開始任教學年度 field.
    expect(screen.queryByRole("spinbutton", { name: "開始任教的學年度" })).not.toBeInTheDocument();
    // 班級特性 is written on the class page only: P6 is not asked here, and an earlier answer is kept.
    expect(screen.queryByLabelText(/我的班級特性/)).not.toBeInTheDocument();
    expect(screen.queryByText("P6")).not.toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "詳細" }));
    await user.click(screen.getByRole("checkbox", { name: "設計差異化活動" }));
    await user.click(screen.getByRole("radio", { name: "學習目標" }));
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));

    await waitFor(() => expect(api.callsTo("PUT", PREFS)).toHaveLength(1));
    expect(api.lastBody("PUT", PREFS)).toEqual({
      answers: {
        experience: "10+",
        teaching_start_year: null,
        teaching_break_years: 0,
        start_from: "goal",
        hardest: ["material", "differentiation"],
        hardest_other: "",
        ai_experience: null,
        detail: "detailed",
        class_profile: "高二",
      },
      skipped: false,
      source: "settings",
    });
    expect(await screen.findByText(/已儲存.*第 4 版/)).toBeInTheDocument();
    expect(screen.getByText(/目前第 4 版/)).toBeInTheDocument();
  });

  it("P1 in 個人檔案 takes the start year and break years, shows years of teaching and refuses a year out of range", async () => {
    signIn();
    const api = mockApi({ ...baseRoutes({}, preferences()), [`PUT ${PREFS}`]: echoPreferences() });
    const user = userEvent.setup();
    renderApp("/settings");

    const start = await screen.findByRole("spinbutton", { name: "開始任教的學年度" });
    const gap = screen.getByRole("spinbutton", { name: "中間離開教職的年數" });
    expect(gap).toBeDisabled();
    expect(gap).toHaveValue(0);
    await user.type(start, "105");
    expect(gap).toBeEnabled();
    await user.clear(gap);
    await user.type(gap, "2");
    // 115 − 105 − 2: the first year of teaching counts as 0.
    expect(screen.getByText(/目前年資：8 年/)).toBeInTheDocument();

    await user.clear(start);
    await user.type(start, "116");
    await user.tab();
    expect(screen.getByRole("alert")).toHaveTextContent("開始任教的學年度要介於 60 到 115 之間。");
    await user.click(screen.getByRole("button", { name: "儲存" }));
    // 個人檔案's 儲存 keeps the field's reason and sends nothing.
    expect(screen.getByText("開始任教的學年度要介於 60 到 115 之間。")).toBeInTheDocument();
    expect(api.callsTo("PUT", PREFS)).toHaveLength(0);

    await user.clear(start);
    await user.type(start, "110");
    await user.clear(gap);
    await user.type(gap, "6");
    await user.tab();
    expect(screen.getByText("中間離開教職的年數要介於 0 到 5 年之間。")).toBeInTheDocument();

    await user.clear(gap);
    await user.type(gap, "1");
    await user.click(screen.getByRole("button", { name: "儲存" }));
    await waitFor(() => expect(api.callsTo("PUT", PREFS)).toHaveLength(1));
    expect(api.lastBody("PUT", PREFS)).toMatchObject({
      answers: { teaching_start_year: 110, teaching_break_years: 1 },
    });
  });

  it("P3 has nine options; 其它 opens a box whose text is saved only while 其它 is ticked", async () => {
    signIn();
    const api = mockApi({ ...baseRoutes({}, preferences()), [`PUT ${PREFS}`]: echoPreferences() });
    const user = userEvent.setup();
    renderApp("/settings/preferences");

    const p3 = (await screen.findByText("哪些步驟最花時間或最困難？（可複選）")).closest("fieldset")!;
    // P1 is asked in 個人檔案, so the 備課偏好 tab shows no 開始任教學年度 field.
    expect(screen.queryByRole("spinbutton", { name: "開始任教的學年度" })).not.toBeInTheDocument();
    expect(within(p3).getAllByRole("checkbox").map((box) => box.closest("label")!.textContent)).toEqual([
      "設定學習目標",
      "尋找合適教材",
      "設計教學活動",
      "設計差異化活動",
      "安排課堂時間",
      "設計學習單",
      "設計評量方式",
      "跟 AI 溝通",
      "其它",
    ]);
    expect(screen.queryByRole("textbox", { name: /其它/ })).not.toBeInTheDocument();
    await user.click(within(p3).getByRole("checkbox", { name: "安排課堂時間" }));
    await user.click(within(p3).getByRole("checkbox", { name: "其它" }));
    await user.type(screen.getByRole("textbox", { name: /其它/ }), "寫教案");
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(api.callsTo("PUT", PREFS)).toHaveLength(1));
    expect(api.lastBody("PUT", PREFS)).toMatchObject({
      answers: { hardest: ["timing", "other"], hardest_other: "寫教案" },
    });

    await user.click(within(p3).getByRole("checkbox", { name: "其它" }));
    expect(screen.queryByRole("textbox", { name: /其它/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "儲存我的偏好" }));
    await waitFor(() => expect(api.callsTo("PUT", PREFS)).toHaveLength(2));
    expect(api.lastBody("PUT", PREFS)).toMatchObject({ answers: { hardest: ["timing"], hardest_other: "" } });
  });

  it("P1 in 個人檔案 says why its second box waits, and calls it optional only while nothing else is said", async () => {
    signIn();
    mockApi({
      ...baseRoutes({}, preferences({})),
      "GET /api/me/memories": { memories: [], enabled: true, graph_enabled: false, index: null },
    });
    const user = userEvent.setup();
    renderApp("/settings");

    await screen.findByRole("spinbutton", { name: "開始任教的學年度" });

    const secondBox = screen.getByRole("spinbutton", { name: "中間離開教職的年數" });
    expect(secondBox).toBeDisabled();
    expect(secondBox).toHaveAccessibleDescription("先填開始任教的學年度。");
    expect(screen.getByText(/專任與代理都算.*選填。/)).toBeInTheDocument();

    await user.type(screen.getByRole("spinbutton", { name: "開始任教的學年度" }), "105");

    expect(secondBox).toBeEnabled();
    expect(secondBox).not.toHaveAccessibleDescription();
    expect(screen.getByText(/目前年資：/)).toBeInTheDocument();
    expect(screen.queryByText(/選填。/)).not.toBeInTheDocument();
  });

  it("the version line says a skipped setup plainly, and the save bar says it saves the habits too", async () => {
    signIn();
    mockApi({
      ...baseRoutes({}, preferences({}, { version_no: 1, source: "onboarding", skipped: true })),
      "GET /api/me/memories": { memories: [], enabled: true, graph_enabled: false, index: null },
    });
    renderApp("/settings/preferences");

    expect(await screen.findByRole("heading", { level: 2, name: "我的備課偏好" })).toBeInTheDocument();

    expect(await screen.findByText("初次使用設定時略過")).toBeInTheDocument();
    expect(screen.queryByText("當時略過")).not.toBeInTheDocument();
    expect(screen.getByText("偏好和確認好的習慣一起儲存。")).toBeInTheDocument();
  });
});

