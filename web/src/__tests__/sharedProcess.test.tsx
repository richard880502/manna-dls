// 分享教師歷程 (#713): in the share dialog the author ticks which of her records go along with the
// worksheet, and sees what the teacher who adopts it will read; in the copy, 「打開原作者的說明」
// beside an adopted 大題, and the note to the server only once the text is on the page.
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  CommunityMine,
  CommunityShareState,
  ProcessCandidate,
  ProcessItem,
  WorksheetState,
  WsExplanation,
} from "../api/types";
import { communityMine, communityPage } from "../test/fixtures/community";
import { mockWorksheetApi } from "../test/fixtures/prep";
import { editorBlock, editorItem, worksheetContent, worksheetState } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const whole = (text: string) => [{ block_id: null, heading: null, text }];

const candidate = (ref: string, overrides: Partial<ProcessCandidate>): ProcessCandidate => ({
  ref,
  kind: "core",
  group: "單元想法｜課文理解",
  label: "",
  own: true,
  shared: false,
  parts: whole(""),
  ...overrides,
});

const LONG_TEXT = `先讀第一段。${"再把原因和結果分開寫。".repeat(20)}最後兩兩核對。`;

const CANDIDATES: ProcessCandidate[] = [
  candidate("core:12:Q1", { label: "1. 你希望學生學會什麼？", parts: whole("說出雨傘為什麼放在門口。") }),
  candidate("core:12:Q5", { label: "5. 學生可能怎麼想或誤解？", parts: whole("會把結果當成原因。") }),
  candidate("chat:3:ask", {
    kind: "chat", group: "備課對話", label: "第 1 則｜老師的要求", parts: whole("題目改成先找原因。"),
  }),
  candidate("chat:3:reply", {
    kind: "chat", group: "備課對話", label: "第 2 則｜Manna 的回應", own: false,
    parts: [{ block_id: "b2", heading: "B. Reading", text: LONG_TEXT }],
  }),
  candidate("version:1", {
    kind: "version", group: "學習單版本", label: "第 1 版｜Manna 產生", own: false,
    parts: [{ block_id: "b2", heading: "B. Reading", text: "Read the second paragraph." }],
  }),
  candidate("bookmark:8", {
    kind: "bookmark", group: "課堂書籤", label: "有問題｜11 月 3 日", parts: whole("第三題大家卡住。"),
  }),
];

const PROCESS = "/api/worksheets/31/share/process";
const SHARE = "/api/worksheets/31/share";

const shareState = (overrides: Partial<CommunityShareState> = {}): CommunityShareState => ({
  id: 31, post_id: 4, shared: true, shared_at: "2026-12-20T08:00:00Z", name: "anonymous", allow_remix: true,
  hidden: false, note: "", links: [], images: [],
  ...overrides,
});

async function openShare(process: unknown, mine: Partial<CommunityMine> = {}) {
  signIn();
  const api = mockApi({
    ...baseRoutes({ community_enabled: true }),
    "GET /api/community/mine": communityPage([communityMine(mine)]),
    [`GET ${PROCESS}`]: process,
    [`PUT ${SHARE}`]: shareState(),
  });
  const user = userEvent.setup();
  renderApp("/community?tab=mine");
  await user.click(
    await screen.findByRole(mine.shared ? "button" : "switch", { name: mine.shared ? "分享設定" : "分享：我的學習單" }),
  );
  const box = await screen.findByRole("dialog");
  return { api, user, box, dialog: within(box) };
}

type Dialog = Awaited<ReturnType<typeof openShare>>["dialog"];

const toPicker = async (user: UserEvent, dialog: Dialog) =>
  user.click(await dialog.findByRole("button", { name: "選擇要分享的歷程" }));

/** A group of the picker, opened as a click on its summary would. */
function group(dialog: Dialog, name: string) {
  const el = dialog
    .getAllByText((_, node) => node?.tagName === "SUMMARY" && (node.textContent ?? "").startsWith(name))
    .map((s) => s.closest("details") as HTMLDetailsElement)
    .find((d) => d.classList.contains("com-process-group"))!;
  el.open = true;
  return { el, count: () => el.querySelector("summary")?.textContent?.slice(name.length).trim(), ...within(el) };
}

const preview = (dialog: Dialog) => dialog.getByRole("region", { name: "接手教師會看到" });

describe("分享學習單: 教學設計歷程", () => {
  it("starts a first share with nothing ticked, and sends the ticked records only on 分享", async () => {
    const { api, user, dialog } = await openShare({ items: CANDIDATES });
    expect(await dialog.findByText("目前只分享學習單。")).toBeInTheDocument();
    expect(dialog.getByText(/^你給 Manna 的要求和備課對話、單元想法.*（你勾選分享的除外）$/)).toBeInTheDocument();
    expect(dialog.queryByText(/筆歷程/)).toBeNull();

    await toPicker(user, dialog);
    expect(dialog.getByRole("heading", { name: "選擇要分享的歷程" })).toHaveFocus();
    expect(within(preview(dialog)).getByText("只有學習單。")).toBeInTheDocument();
    const core = group(dialog, "單元想法｜課文理解");
    expect(core.count()).toBe("0 / 2");
    await user.click(core.getByRole("checkbox", { name: "5. 學生可能怎麼想或誤解？" }));
    await user.click(group(dialog, "課堂書籤").getByRole("checkbox", { name: "有問題｜11 月 3 日" }));
    expect(core.count()).toBe("1 / 2");
    expect(dialog.getAllByText("隨這份學習單分享 2 筆紀錄。").length).toBeGreaterThan(0);

    await user.click(dialog.getByRole("button", { name: "完成" }));
    expect(dialog.queryByRole("heading", { name: "選擇要分享的歷程" })).toBeNull();
    expect(dialog.getByRole("button", { name: "選擇要分享的歷程" })).toHaveFocus();
    expect(dialog.getByText("你勾選的 2 筆歷程（只有改編的老師看得到）")).toBeInTheDocument();
    expect(api.callsTo("PUT", SHARE)).toHaveLength(0);

    await user.click(dialog.getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", SHARE)).toEqual({
      shared: true, name: "anonymous", allow_remix: true, process: ["core:12:Q5", "bookmark:8"],
    });
  });

  it("previews exactly the ticked records, in their groups and with the block they belong to", async () => {
    const { user, dialog } = await openShare({ items: CANDIDATES });
    await toPicker(user, dialog);
    const seen = within(preview(dialog));
    await user.click(group(dialog, "單元想法｜課文理解").getByRole("checkbox", { name: "1. 你希望學生學會什麼？" }));
    await user.click(group(dialog, "備課對話").getByRole("checkbox", { name: "第 2 則｜Manna 的回應" }));

    expect(seen.getAllByRole("group").map((g) => g.getAttribute("aria-label"))).toEqual(["單元想法｜課文理解", "備課對話"]);
    const core = within(seen.getByRole("group", { name: "單元想法｜課文理解" }));
    expect(core.getByText("說出雨傘為什麼放在門口。")).toBeInTheDocument();
    expect(core.queryByText("會把結果當成原因。")).toBeNull();
    const chat = within(seen.getByRole("group", { name: "備課對話" }));
    expect(chat.getByText("B. Reading")).toBeInTheDocument();
    expect(chat.getByText(LONG_TEXT)).toBeInTheDocument();
    expect(seen.queryByText("題目改成先找原因。")).toBeNull();

    await user.click(group(dialog, "學習單版本").getByRole("checkbox", { name: "第 1 版｜Manna 產生" }));
    expect(seen.getByText("學習單版本（1 筆）").closest("details")).not.toHaveAttribute("open");
    await user.click(group(dialog, "備課對話").getByRole("checkbox", { name: "第 2 則｜Manna 的回應" }));
    expect(seen.queryByText(LONG_TEXT)).toBeNull();
  });

  it("ticks a whole group, all the design records, or none", async () => {
    const { api, user, dialog } = await openShare({ items: CANDIDATES });
    await toPicker(user, dialog);
    const chat = group(dialog, "備課對話");
    const all = chat.getByRole<HTMLInputElement>("checkbox", { name: "全選這一組：備課對話" });
    await user.click(chat.getByRole("checkbox", { name: "第 1 則｜老師的要求" }));
    expect(all).not.toBeChecked();
    expect(all.indeterminate).toBe(true);
    await user.click(all);
    expect(all).toBeChecked();
    expect(all.indeterminate).toBe(false);
    expect(chat.count()).toBe("2 / 2");
    await user.click(all);
    expect(chat.count()).toBe("0 / 2");

    await user.click(dialog.getByRole("button", { name: "全選教學設計歷程" }));
    expect(chat.count()).toBe("2 / 2");
    expect(group(dialog, "學習單版本").count()).toBe("1 / 1");
    expect(group(dialog, "課堂書籤").count()).toBe("0 / 1");
    await user.click(dialog.getByRole("button", { name: "只分享學習單" }));
    expect(chat.count()).toBe("0 / 2");
    expect(within(preview(dialog)).getByText("只有學習單。")).toBeInTheDocument();
    expect(api.callsTo("PUT", SHARE)).toHaveLength(0);
  });

  it("shows only the kinds of record there are, and reminds her of names only for class records", async () => {
    const { user, dialog } = await openShare({ items: CANDIDATES });
    await toPicker(user, dialog);
    const reminder = "請確認勾選的紀錄裡沒有學生的名字。";
    const classroom = within(dialog.getByRole("group", { name: "課堂與反思紀錄" }));
    expect(classroom.queryByText(/課後補寫|課後反思/)).toBeNull();
    await user.click(dialog.getByRole("button", { name: "全選教學設計歷程" }));
    expect(dialog.queryByText(reminder)).toBeNull();
    await user.click(group(dialog, "課堂書籤").getByRole("checkbox", { name: "有問題｜11 月 3 日" }));
    expect(classroom.getByText(reminder)).toBeInTheDocument();
  });

  it("cuts a long record short in the list, with a way to read all of it", async () => {
    const { user, dialog } = await openShare({ items: CANDIDATES });
    await toPicker(user, dialog);
    const chat = group(dialog, "備課對話");
    expect(chat.queryByText((text) => text.includes("最後兩兩核對。"))).toBeNull();
    await user.click(chat.getByRole("button", { name: "看全文：第 2 則｜Manna 的回應" }));
    expect(chat.getByText((text) => text.includes("最後兩兩核對。"))).toBeInTheDocument();
    expect(chat.queryByRole("button", { name: /全文：第 1 則/ })).toBeNull();
  });

  it("starts from what is shared already; 儲存設定 sends the new choice", async () => {
    const items = CANDIDATES.map((c) => ({ ...c, shared: c.ref !== "bookmark:8" && c.kind !== "version" }));
    const { api, user, dialog } = await openShare({ items }, { shared: true, name: "anonymous" });
    expect(await dialog.findByText("隨這份學習單分享 4 筆紀錄。")).toBeInTheDocument();
    await toPicker(user, dialog);
    await user.click(group(dialog, "單元想法｜課文理解").getByRole("checkbox", { name: "1. 你希望學生學會什麼？" }));
    await user.click(dialog.getByRole("button", { name: "完成" }));
    await user.click(dialog.getByRole("button", { name: "儲存設定" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", SHARE)).toMatchObject({ process: ["core:12:Q5", "chat:3:ask", "chat:3:reply"] });
  });

  it("goes back a step on Escape with the ticks kept, then asks before they are thrown away", async () => {
    const { api, user, dialog } = await openShare({ items: CANDIDATES });
    await toPicker(user, dialog);
    await user.click(dialog.getByRole("button", { name: "全選教學設計歷程" }));
    await user.keyboard("{Escape}");
    expect(dialog.getByText("隨這份學習單分享 5 筆紀錄。")).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "選擇要分享的歷程" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(dialog.getByText("要放棄剛才輸入的內容嗎？")).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "放棄並關閉" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.callsTo("PUT", SHARE)).toHaveLength(0);
  });

  it("is not there without remixing, and says who can still open what was shared before", async () => {
    const items = CANDIDATES.map((c) => ({ ...c, shared: c.kind === "core" }));
    const { api, user, dialog } = await openShare({ items }, { shared: true, name: "anonymous" });
    await dialog.findByRole("button", { name: "選擇要分享的歷程" });
    await user.click(dialog.getByRole("checkbox", { name: "允許其他老師改編" }));
    expect(dialog.queryByRole("heading", { name: "教學設計歷程" })).toBeNull();
    expect(dialog.queryByRole("button", { name: "選擇要分享的歷程" })).toBeNull();
    expect(dialog.getByText("先前分享的 2 筆歷程（只有已經改編的老師看得到）")).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "儲存設定" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", SHARE)).toEqual({ shared: true, name: "anonymous", allow_remix: false });
  });

  it("shares without the records when they could not be read, and can try again", async () => {
    let answers = 0;
    const { api, user, dialog } = await openShare(() =>
      ++answers === 2 ? { items: CANDIDATES } : respond(500, { error: { code: "internal", message: "壞了" } }),
    );
    expect(await dialog.findByText(/現在讀不到可以選的紀錄，這次先只分享學習單。/)).toBeInTheDocument();
    expect(dialog.queryByRole("alert")).toBeNull();
    await user.click(dialog.getByRole("button", { name: "再讀一次" }));
    expect(await dialog.findByRole("button", { name: "選擇要分享的歷程" })).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "取消" }));

    await user.click(screen.getByRole("switch", { name: "分享：我的學習單" }));
    const again = within(await screen.findByRole("dialog"));
    await again.findByText(/現在讀不到可以選的紀錄/);
    await user.click(again.getByRole("button", { name: "分享" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.lastBody("PUT", SHARE)).toEqual({ shared: true, name: "anonymous", allow_remix: true });
  });

  it("says so in one sentence when she has no records", async () => {
    const { dialog } = await openShare({ items: [] });
    expect(await dialog.findByText("目前只分享學習單，還沒有備課或課堂紀錄可以選。")).toBeInTheDocument();
    expect(dialog.queryByRole("button", { name: "選擇要分享的歷程" })).toBeNull();
  });
});

// ---------------------------------------------------------------- the adopting teacher

const item = (overrides: Partial<ProcessItem>): ProcessItem => ({
  kind: "core", group: "單元想法｜課文理解", label: "5. 學生可能怎麼想或誤解？", own: true,
  parts: whole("會把結果當成原因。"),
  ...overrides,
});

const EXPLANATION: WsExplanation = {
  own: true,
  items: [
    item({}),
    item({ kind: "chat", group: "備課對話", label: "第 1 則｜老師的要求", parts: whole("題目改成先找原因。") }),
    item({ kind: "chat", group: "備課對話", label: "第 2 則｜Manna 的回應", own: false, parts: whole("改好了。") }),
    item({
      kind: "version", group: "學習單版本", label: "第 1 版｜Manna 產生", own: false,
      parts: [{ block_id: "b2", heading: "B. Reading", text: "Read the second paragraph." }],
    }),
  ],
};

const READ = "/api/worksheets/90/blocks/b2/explanation";
const OPENED = `${READ}/opened`;

async function openCopy(explanation: unknown, opened: unknown = { first_opened_at: "2026-12-28T08:00:00Z" }, own = true) {
  signIn();
  const state: WorksheetState = worksheetState({
    id: 90,
    title: "改過的學習單",
    generated: true,
    levels: ["standard"],
    content: worksheetContent([
      editorBlock("b1", "One", [editorItem("i1", "Who put the stand outside?")]),
      editorBlock("b2", "Two", [editorItem("i2", "Why did she put it there?")]),
    ], {
      show_objectives: false,
      levels: ["standard"],
    }),
    remixed_from: { id: 11, title: "雨傘架的故事", owner_name: "一位老師", version_no: 3 },
    explanations: [{ block_id: "b2", own }],
  });
  const api = mockWorksheetApi({
    ...baseRoutes({ community_enabled: true }),
    "GET /api/worksheets/90": state,
    [`GET ${READ}`]: explanation,
    [`POST ${OPENED}`]: opened,
  });
  renderApp("/worksheets/90");
  const block = within(await screen.findByRole("region", { name: "區塊 B" }));
  return { api, block };
}

describe("副本: 打開原作者的說明", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("is only beside a block with something to open, and asks for nothing before the click", async () => {
    const { api, block } = await openCopy(EXPLANATION);
    expect(block.getByRole("button", { name: "打開原作者的說明 B" })).toHaveAttribute("aria-expanded", "false");
    expect(within(screen.getByRole("region", { name: "區塊 A" })).queryByRole("button", { name: /原作者/ })).toBeNull();
    expect(api.calls.filter((c) => c.path.includes("explanation"))).toEqual([]);
  });

  it("shows her words, Manna's answers as such and the versions folded, then reports it once", async () => {
    const user = userEvent.setup();
    let onPage: boolean | null = null;
    const { api, block } = await openCopy(EXPLANATION, () => {
      onPage = screen.queryByText("會把結果當成原因。") !== null;
      return { first_opened_at: "2026-12-28T08:00:00Z" };
    });
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    const text = within(await block.findByRole("group", { name: "單元想法｜課文理解" }));
    expect(text.getByText("會把結果當成原因。")).toBeInTheDocument();
    const chat = within(block.getByRole("group", { name: "備課對話" }));
    expect(chat.getByText("第 2 則｜Manna 的回應")).toHaveClass("manna-label");
    expect(chat.getByText("第 1 則｜老師的要求")).not.toHaveClass("manna-label");
    expect(block.getByText("學習單版本（1 筆）").closest("details")).not.toHaveAttribute("open");
    // Beside its own block a part needs no heading.
    expect(block.queryByText("B. Reading")).toBeNull();
    await waitFor(() => expect(api.callsTo("POST", OPENED)).toHaveLength(1));
    expect(onPage).toBe(true);

    const close = block.getByRole("button", { name: "收合原作者的說明 B" });
    expect(close).toHaveAttribute("aria-expanded", "true");
    await user.click(close);
    expect(block.queryByRole("group", { name: "備課對話" })).toBeNull();
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    expect(block.getByRole("group", { name: "備課對話" })).toBeInTheDocument();
    expect(api.callsTo("GET", READ)).toHaveLength(1);
    expect(api.callsTo("POST", OPENED)).toHaveLength(1);
  });

  it("does not count as opened when she folds it before the text arrives", async () => {
    const user = userEvent.setup();
    let answer: (value: WsExplanation) => void = () => undefined;
    const { api, block } = await openCopy(() => new Promise<WsExplanation>((resolve) => (answer = resolve)));
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    await waitFor(() => expect(api.callsTo("GET", READ)).toHaveLength(1));
    await user.click(block.getByRole("button", { name: "收合原作者的說明 B" }));
    await act(async () => answer(EXPLANATION));
    await screen.findByText("會把結果當成原因。");
    expect(api.callsTo("POST", OPENED)).toHaveLength(0);
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    await waitFor(() => expect(api.callsTo("POST", OPENED)).toHaveLength(1));
  });

  it("says the server's sentence when the author withdrew it, and reports nothing", async () => {
    const user = userEvent.setup();
    const gone = "原作者已經不再分享這段說明。";
    const { api, block } = await openCopy(respond(404, { error: { code: "not_found", message: gone } }));
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    expect(await block.findByText(gone)).toBeInTheDocument();
    expect(api.callsTo("POST", OPENED)).toHaveLength(0);
    // Opening it again asks again.
    await user.click(block.getByRole("button", { name: "收合原作者的說明 B" }));
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    await waitFor(() => expect(api.callsTo("GET", READ)).toHaveLength(2));
  });

  it("calls records without her own words 紀錄 and never reports them", async () => {
    const user = userEvent.setup();
    const { api, block } = await openCopy({ own: false, items: EXPLANATION.items.slice(2) }, undefined, false);
    await user.click(block.getByRole("button", { name: "看原作者分享的紀錄 B" }));
    expect(await block.findByText("改好了。")).toBeInTheDocument();
    expect(block.getByRole("button", { name: "收合原作者分享的紀錄 B" })).toBeInTheDocument();
    expect(api.callsTo("POST", OPENED)).toHaveLength(0);
  });

  it("reports again after a few seconds, then at the next opening, without telling her", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    let tries = 0;
    const { api, block } = await openCopy(EXPLANATION, () =>
      ++tries < 3 ? respond(500, { error: { code: "internal", message: "壞了" } }) : { first_opened_at: "2026-12-28T08:00:00Z" },
    );
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    await waitFor(() => expect(api.callsTo("POST", OPENED)).toHaveLength(1));
    await act(() => vi.advanceTimersByTimeAsync(6_000));
    expect(api.callsTo("POST", OPENED)).toHaveLength(2);
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(api.callsTo("POST", OPENED)).toHaveLength(2);
    expect(block.queryByRole("alert")).toBeNull();
    expect(screen.queryByText("壞了")).toBeNull();

    await user.click(block.getByRole("button", { name: "收合原作者的說明 B" }));
    await user.click(block.getByRole("button", { name: "打開原作者的說明 B" }));
    await waitFor(() => expect(api.callsTo("POST", OPENED)).toHaveLength(3));
  });
});
