import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import type { DraftDecision, DraftReview } from "../api/draftReviews";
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
          { id: "1-2", rating: "partial", gap: "語言目標", evidence: [{ block: "A", line: 1, page: null, quote }] },
          { id: "4", rating: "not_seen", gap: "與任務搭配的輔助教材", evidence: [] },
          { id: "5", rating: "not_seen", gap: "程度分層", evidence: [] },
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
