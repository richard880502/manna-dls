// 我想逐步設計 with an article pasted straight into the home box (#319): more than one line, or more
// than a 60-character name, goes into step 1 as pasted text under a 教材標題 she can change (the
// first line, or the first sentence); a short line still only names the lesson.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { Lesson } from "../api/types";
import { articleTitleFromText, isTypedArticle } from "../lib/create";
import { baseRoutes, mockApi, renderApp, respond, signIn, unit, unitWith } from "../test/mockApi";

const HOME = "今天想準備什麼？";

beforeEach(() => signIn());

const lesson = (overrides: Partial<Lesson> = {}): Lesson => ({
  id: 31,
  unit_id: 1,
  title: "第 2 課",
  lesson_date: null,
  class_description: "",
  created_at: "2026-11-15T08:00:00Z",
  my_example: "",
  ...overrides,
});

const tiles = () => within(screen.getByRole("radiogroup", { name: "要做什麼" }));
const box = () => screen.getByRole("textbox", { name: "給 Manna 的要求" });
const dialog = () => within(screen.getByRole("dialog", { name: "逐步設計：放進哪個單元？" }));

const ARTICLE_NOTE = "你貼上的文章會放進第一步「閱讀教材」，進去後還可以修改。";
const NO_ARTICLE_NOTE = "進去後，第一步「閱讀教材」可以貼上、從教材庫選或上傳文章。";

describe("an article pasted into the 我想逐步設計 box (#319)", () => {
  it("a pasted article with a heading goes into step 1 under that heading", async () => {
    const text = "The Umbrella Stand\n\nMrs. Lin put a stand outside her shop.\n\nEveryone smiled.";
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units": [unit],
      "POST /api/units": unitWith({ id: 9, title: "The Umbrella Stand" }),
      "POST /api/units/9/lessons": lesson({ id: 40, unit_id: 9, title: "The Umbrella Stand" }),
      "PUT /api/lessons/40/sop/material": {},
    });
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "我想逐步設計" }));
    // Enter in the box sends, so the article has to go in with paste.
    await user.click(box());
    await user.paste(text);
    await user.click(screen.getByRole("button", { name: "送出" }));

    const d = dialog();
    expect(d.getByText(ARTICLE_NOTE)).toBeInTheDocument();
    expect(d.getByRole("textbox", { name: "教材標題" })).toHaveValue("The Umbrella Stand");

    await user.click(await d.findByRole("radio", { name: "建立新單元" }));
    expect(d.getByRole("textbox", { name: "新單元的名稱" })).toHaveValue("The Umbrella Stand");
    expect(d.getByRole("textbox", { name: "課例名稱" })).toHaveValue("The Umbrella Stand");

    await user.click(d.getByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/40"));
    expect(api.lastBody("POST", "/api/units")).toEqual({ title: "The Umbrella Stand" });
    expect(api.lastBody("POST", "/api/units/9/lessons")).toEqual({
      title: "The Umbrella Stand",
      entry: "home",
    });
    expect(api.lastBody("PUT", "/api/lessons/40/sop/material")).toEqual({
      title: "The Umbrella Stand",
      text,
    });
  });

  it("a long one-line article is titled by its first sentence, and an edited title is what is saved", async () => {
    const text =
      "Mrs. Lin put a stand outside her shop. Everyone who passed by smiled at it and left an umbrella there.";
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units": [unit],
      "POST /api/units/1/lessons": lesson({ id: 50, title: "Umbrella" }),
      "PUT /api/lessons/50/sop/material": {},
    });
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "我想逐步設計" }));
    await user.click(box());
    await user.paste(text);
    await user.click(screen.getByRole("button", { name: "送出" }));

    // The unit list arrives after the dialog opens, so wait for the default choice to show.
    await screen.findByRole("option", { name: "倒裝句單元" });
    const d = dialog();
    expect(d.getByRole("textbox", { name: "教材標題" })).toHaveValue(
      "Mrs. Lin put a stand outside her shop.",
    );
    expect(d.getByRole("textbox", { name: "課例名稱" })).toHaveValue(
      "Mrs. Lin put a stand outside her shop.",
    );

    // She has not typed in the names, so both follow the 教材標題 she edits.
    await user.clear(d.getByRole("textbox", { name: "教材標題" }));
    await user.type(d.getByRole("textbox", { name: "教材標題" }), "Umbrella");
    expect(d.getByRole("textbox", { name: "課例名稱" })).toHaveValue("Umbrella");

    await user.click(d.getByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/50"));
    expect(api.lastBody("POST", "/api/units/1/lessons")).toEqual({ title: "Umbrella", entry: "home" });
    expect(api.lastBody("PUT", "/api/lessons/50/sop/material")).toEqual({ title: "Umbrella", text });
    // The existing unit is used as is, so no new unit is made.
    expect(api.callsTo("POST", "/api/units")).toHaveLength(0);
  });

  it("a short name still only names the lesson", async () => {
    const api = mockApi({
      ...baseRoutes(),
      "GET /api/units": [unit],
      "POST /api/units/1/lessons": lesson({ id: 31, title: "第三課 讀報" }),
      "GET /api/lessons/31": respond(404, { error: { code: "not_found", message: "x" } }),
    });
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "我想逐步設計" }));
    await user.type(box(), "第三課 讀報");
    await user.click(screen.getByRole("button", { name: "送出" }));

    await screen.findByRole("option", { name: "倒裝句單元" });
    const d = dialog();
    // A short single line is a name, not an article, so there is nothing to title.
    expect(d.queryByRole("textbox", { name: "教材標題" })).toBeNull();
    expect(d.getByText(NO_ARTICLE_NOTE)).toBeInTheDocument();
    expect(d.getByRole("textbox", { name: "課例名稱" })).toHaveValue("第三課 讀報");

    await user.click(d.getByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/31"));
    expect(api.callsTo("PUT", "/api/lessons/31/sop/material")).toHaveLength(0);
  });

  it("the box holds a whole article only for 我想逐步設計", async () => {
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "我想逐步設計" }));
    expect(box()).toHaveAttribute("maxlength", "50000");
    await user.click(tiles().getByRole("radio", { name: "Manna 幫我設計" }));
    expect(box()).toHaveAttribute("maxlength", "2000");
  });
});

describe("isTypedArticle and articleTitleFromText", () => {
  it("treats a multi-line or over-long text as an article and a short line as a name", () => {
    expect(isTypedArticle("第三課 讀報")).toBe(false);
    expect(isTypedArticle("a\nb")).toBe(true);
    expect(isTypedArticle("x".repeat(61))).toBe(true);
    expect(isTypedArticle("x".repeat(60))).toBe(false);
    // Surrounding spaces are not a line break, so the text stays a name.
    expect(isTypedArticle("  第三課  ")).toBe(false);
  });

  it("titles an article by its first line, or its first sentence, or by cutting it short", () => {
    expect(articleTitleFromText("\n\nThe Umbrella Stand\n\nMrs. Lin put a stand outside.")).toBe(
      "The Umbrella Stand",
    );
    // 「Mrs.」 is an abbreviation, not the end of a sentence.
    expect(
      articleTitleFromText(
        "Mrs. Lin put a stand outside her shop. Everyone who passed by smiled at it and left an umbrella there.",
      ),
    ).toBe("Mrs. Lin put a stand outside her shop.");
    expect(
      articleTitleFromText(
        "林太太在店門口放了一個傘架。每個經過的人都對它微笑，下雨的時候還會把多出來的傘留在那裡給需要的人用，這樣大家都不會淋濕了呢真好。",
      ),
    ).toBe("林太太在店門口放了一個傘架。");
    expect(
      articleTitleFromText(
        "Every morning the old man walked slowly to the corner shop and bought a newspaper and a small bottle of milk for his cat",
      ),
    ).toBe("Every morning the old man walked slowly to the corner shop…");
    expect(
      articleTitleFromText(
        "每天早上那位老先生都會慢慢走到街角的商店買一份報紙和一小瓶牛奶給他的貓喝然後坐在門口的長椅上看著來來往往的人直到中午才回家吃飯",
      ),
    ).toBe("每天早上那位老先生都會慢慢走到街角的商店買一份報紙和一小瓶牛奶給他的貓喝然後坐在門口的長椅上看著來來往往的人直到中午才回…");
  });
});
