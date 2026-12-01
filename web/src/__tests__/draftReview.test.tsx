import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { DraftDecision, DraftReview } from "../api/types";
import { baseRoutes, mockApi, renderApp, signIn, type MockCall } from "../test/mockApi";

const ROOT = "/api/draft-reviews";
const REVIEW = `${ROOT}/7`;
const SAVED_AT = "2026-11-28T08:00:00Z";
const BEFORE = "Students explain why the neighbors helped.";
const AFTER = "Students compare two reasons in pairs.";

it("opens from the home page and reviews the teacher's draft through decisions, editing and recheck", async () => {
  signIn();
  let latest = 1;
  let lastCheck = 0;
  const decisions: DraftDecision[] = [];
  function detail(call: MockCall): DraftReview {
    const url = new URL(call.url, "https://example.test");
    const number = Number(url.searchParams.get("version_no") ?? latest);
    const quote = number === 1 ? BEFORE : AFTER;
    return {
      id: 7, title: "Umbrella worksheet", passage_title: "Umbrella story",
      unit_id: null, source_material_id: null, version_no: number, worksheet_id: null,
      blocks: [{ text: quote, page: null }],
      versions: [2, 1].filter((n) => n <= latest).map((n) => ({ version_no: n, created_at: SAVED_AT })),
      checks: [2, 1].filter((n) => n <= lastCheck).map((n) => ({
        id: 20 + n, version_no: n, status: "done", created_at: SAVED_AT,
      })),
      check: number <= lastCheck ? {
        id: 20 + number, status: "done", core_used: false, error: null,
        items: [
          { id: "1-2", rating: "partial", gap: "語言目標", fix_at: null, evidence: [{ block: "A", line: 1, page: null, quote }] },
          { id: "4", rating: "not_seen", gap: "與任務搭配的輔助教材", fix_at: null, evidence: [] },
          { id: "5", rating: "not_seen", gap: "程度分層", fix_at: null, evidence: [] },
        ],
      } : null,
      decisions: number === 1 ? decisions : [],
      items: [
        { id: "1-2", name: "內容目標與語言目標", question: "是否寫出兩種目標？", scope: "page", note: "" },
        { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
        { id: "5", name: "依程度調整", question: "是否提供不同程度的支持？", scope: "page", note: "" },
        { id: "10", name: "教師語速與用語", question: "", scope: "classroom", note: "需課堂觀察" },
      ],
    };
  }

  const api = mockApi({
    ...baseRoutes(),
    [`GET ${ROOT}`]: [],
    [`POST ${ROOT}`]: { id: 7 },
    [`POST ${REVIEW}/checks`]: () => ({ id: 20 + ++lastCheck }),
    [`GET ${REVIEW}`]: detail,
    ...Object.fromEntries(["1-2", "4", "5"].map((item_id) => [
      `PUT ${REVIEW}/checks/21/decisions/${item_id}`,
      (call: MockCall) => {
        const decision = { item_id, ...call.body as Omit<DraftDecision, "item_id"> };
        decisions.push(decision);
        return decision;
      },
    ])),
    [`POST ${REVIEW}/versions`]: () => ({ version_no: ++latest, created_at: SAVED_AT }),
  });
  renderApp("/");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("link", { name: "我已有初稿，請 Manna 檢核" }));
  await user.click(screen.getByRole("button", { name: "附上課文" }));
  await user.click(screen.getByRole("button", { name: "貼上文字" }));
  const article = within(screen.getByRole("dialog"));
  await user.type(article.getByRole("textbox", { name: "教材標題 可以不填" }), "Umbrella story");
  await user.type(article.getByRole("textbox", { name: "貼上教材文字" }), "Two neighbors left umbrellas.");
  await user.click(article.getByRole("button", { name: "附上" }));
  await user.type(screen.getByRole("textbox", { name: "初稿文字" }), BEFORE);
  await user.click(screen.getByRole("button", { name: "儲存初稿並檢核" }));

  expect(await screen.findByText("AI 不評")).toHaveClass("siop-rating", "is-none");
  expect(screen.getByRole("main")).toHaveClass("is-wide");
  expect(api.lastBody("POST", ROOT)).toEqual({
    unit_id: null, material: { title: "Umbrella story", text: "Two neighbors left umbrellas." },
    draft: { title: "", text: BEFORE },
  });
  const evidence = screen.getByRole("button", { name: "區塊 A · 第 1 行" });
  await user.click(evidence);
  expect(screen.getByRole("heading", { name: "區塊 A" })).toHaveFocus();
  const targets = (name: string) => within(screen.getByRole("group", { name: `處理 ${name}` }));
  const objectives = targets("內容目標與語言目標");
  await user.click(objectives.getByRole("button", { name: "我會修改" }));
  const editor = await screen.findByRole("textbox", { name: "區塊 A" });
  const supplements = targets("補充教材");
  await user.click(supplements.getByRole("button", { name: "保留原設計" }));
  expect(supplements.getByRole("button", { name: "儲存理由" })).toBeDisabled();
  await user.type(supplements.getByRole("textbox", { name: "保留理由（一句話）" }), "課堂另有圖片。");
  await user.click(supplements.getByRole("button", { name: "儲存理由" }));
  await user.click(targets("依程度調整").getByRole("button", { name: "不適用" }));
  expect(await screen.findByText("已記錄：不適用")).toBeInTheDocument();
  expect(decisions.map((it) => it.choice)).toEqual(["revise", "keep", "not_applicable"]);
  expect(decisions[1]?.reason).toBe("課堂另有圖片。");

  await user.clear(editor);
  await user.type(editor, AFTER);
  await user.click(screen.getByRole("button", { name: "儲存新版本" }));
  await screen.findByText("這個版本還沒有檢核結果。");
  expect(api.lastBody("POST", `${REVIEW}/versions`)).toEqual({
    version_no: 1, blocks: [{ text: AFTER, from: 0 }],
  });
  await user.click(screen.getByRole("button", { name: "重新檢核" }));
  expect(await screen.findByText("部分符合")).toHaveClass("siop-rating", "is-partial");
  expect(api.lastBody("POST", `${REVIEW}/checks`)).toEqual({ version_no: 2 });
  await user.selectOptions(screen.getByLabelText("初稿版本"), "1");
  expect(await screen.findByText("已記錄：保留原設計（課堂另有圖片。）")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "初稿內容" })).getByText(BEFORE)).toBeInTheDocument();
});

it("shows on the draft's blocks where each open item suggests a change, and opens the editor there", async () => {
  signIn();
  // A frame can come before React has swapped the blocks for textareas (it did in CI under load).
  // Run frames at once, so focusing the opened editor cannot lean on one.
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    callback(0);
    return 0;
  });
  const WARM_UP = "Warm-up\nThink of a choice you made.";
  const READING = "Reading\n1. Where is the speaker?";
  const review: DraftReview = {
    id: 7, title: "Road worksheet", passage_title: "The Road", unit_id: null, source_material_id: null,
    version_no: 1, worksheet_id: null,
    blocks: [{ text: WARM_UP, page: null }, { text: READING, page: null }],
    versions: [{ version_no: 1, created_at: SAVED_AT }],
    checks: [{ id: 31, version_no: 1, status: "done", created_at: SAVED_AT }],
    check: {
      id: 31, status: "done", core_used: false, error: null,
      items: [
        // The evidence of 1-2 is a question in B, but the objectives belong before A.
        {
          id: "1-2", rating: "partial", gap: "語言目標", fix_at: { block: "A", place: "before" },
          evidence: [{ block: "B", line: 2, page: null, quote: "1. Where is the speaker?" }],
        },
        {
          id: "3", rating: "met", gap: "", fix_at: null,
          evidence: [{ block: "A", line: 2, page: null, quote: "Think of a choice you made." }],
        },
        { id: "4", rating: "partial", gap: "與任務搭配的輔助教材", fix_at: { block: "B", place: "in" }, evidence: [] },
        { id: "30", rating: "not_seen", gap: "結尾評量", fix_at: { block: "B", place: "after" }, evidence: [] },
      ],
    },
    decisions: [],
    items: [
      { id: "1-2", name: "內容目標與語言目標", question: "是否寫出兩種目標？", scope: "page", note: "" },
      { id: "3", name: "概念符合程度", question: "概念是否適合學生？", scope: "page", note: "" },
      { id: "4", name: "補充教材", question: "是否有輔助教材？", scope: "page", note: "" },
      { id: "30", name: "評量", question: "是否評量目標？", scope: "page", note: "" },
    ],
  };
  mockApi({
    ...baseRoutes(),
    [`GET ${REVIEW}`]: review,
    ...Object.fromEntries(["1-2", "4", "30"].map((item_id) => [
      `PUT ${REVIEW}/checks/31/decisions/${item_id}`,
      (call: MockCall) => ({ item_id, ...call.body as Omit<DraftDecision, "item_id"> }),
    ])),
  });
  renderApp("/draft-reviews/7");
  const user = userEvent.setup();
  const draft = within(await screen.findByRole("region", { name: "初稿內容" }));
  const results = within(screen.getByRole("region", { name: "SIOP 檢核" }));

  // On the blocks: a tag on B, and markers where a new block would go, before A and after B.
  const onB = within(draft.getByRole("list", { name: "建議改在區塊 B 的項目" }));
  expect(onB.getByRole("button", { name: "4 補充教材 · 部分符合" })).toHaveClass("siop-rating", "is-partial");
  expect(draft.queryByRole("list", { name: "建議改在區塊 A 的項目" })).not.toBeInTheDocument();
  const beforeA = draft.getByRole("group", { name: "建議在區塊 A 前新增一塊" });
  const afterB = draft.getByRole("group", { name: "建議在區塊 B 後新增一塊" });
  expect(within(afterB).getByRole("button", { name: "30 評量 · 未見" })).toBeInTheDocument();
  // A met item has no place, and no tag.
  expect(draft.queryByRole("button", { name: /^3 / })).not.toBeInTheDocument();
  expect(results.queryByRole("button", { name: /建議.*區塊 A$/ })).not.toBeInTheDocument();

  // Both ways: a tag brings its item into view, and an item's place brings the block or marker.
  await user.click(within(beforeA).getByRole("button", { name: "1-2 內容目標與語言目標 · 部分符合" }));
  const objectives = results.getByRole("heading", { name: "1-2　內容目標與語言目標" });
  expect(objectives).toHaveFocus();
  expect(objectives.closest("li")).toHaveClass("is-spot");
  await user.click(results.getByRole("button", { name: "建議改在區塊 B" }));
  expect(draft.getByRole("heading", { name: "區塊 B" })).toHaveFocus();
  expect(draft.getByRole("heading", { name: "區塊 B" }).closest("li")).toHaveClass("is-spot");
  await user.click(results.getByRole("button", { name: "建議在區塊 B 後新增一塊" }));
  expect(afterB).toHaveFocus();
  expect(afterB).toHaveClass("is-spot");

  // 我會修改 opens the editor at the place: a new empty block before A, the tags gone meanwhile.
  await user.click(within(screen.getByRole("group", { name: "處理 內容目標與語言目標" }))
    .getByRole("button", { name: "我會修改" }));
  const added = await draft.findByRole("textbox", { name: "區塊 A" });
  expect(added).toHaveValue("");
  await vi.waitFor(() => expect(added).toHaveFocus());
  expect(draft.getByRole("textbox", { name: "區塊 B" })).toHaveValue(WARM_UP);
  expect(draft.queryByRole("group", { name: /新增一塊/ })).not.toBeInTheDocument();
  expect(draft.queryByRole("list", { name: /的項目$/ })).not.toBeInTheDocument();
  expect(results.getByRole("button", { name: "建議改在區塊 B" })).toBeDisabled();
  await user.click(draft.getByRole("button", { name: "取消編輯" }));

  // An item to change in a block opens that block, with nothing added.
  await user.click(within(screen.getByRole("group", { name: "處理 補充教材" }))
    .getByRole("button", { name: "我會修改" }));
  const reading = await draft.findByRole("textbox", { name: "區塊 B" });
  expect(reading).toHaveValue(READING);
  await vi.waitFor(() => expect(reading).toHaveFocus());
  expect(draft.getAllByRole("textbox")).toHaveLength(2);
});

it("tells the teacher that an uploaded draft is cut by task, a table staying whole", async () => {
  signIn();
  mockApi({ ...baseRoutes(), [`GET ${ROOT}`]: [] });
  renderApp("/");
  const user = userEvent.setup();
  await user.click(await screen.findByRole("link", { name: "我已有初稿，請 Manna 檢核" }));
  await user.click(screen.getByRole("radio", { name: "上傳 Word／PDF" }));
  expect(screen.getByLabelText("初稿檔案（.docx 或 .pdf）"))
    .toHaveAccessibleDescription(/依大題.*分成區塊，表格整張算一塊/);
});
