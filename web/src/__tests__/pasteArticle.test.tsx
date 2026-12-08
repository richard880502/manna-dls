// Covers issue #319: pasting an article into the home box attaches it as the
// material (chip + status line + 放回框裡) instead of typing it into the box,
// plus the lib/create helpers that decide what counts as a pasted article.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { Lesson } from "../api/types";
import { articleTitleFromText, isPastedArticle } from "../lib/create";
import { prepSession } from "../test/fixtures/prep";
import { baseRoutes, mockApi, renderApp, signIn, unit } from "../test/mockApi";

const HOME = "今天想準備什麼？";
const SESSIONS = "/api/prep-sessions";

// Two non-empty lines, so this paste must become an article, not box text.
const ARTICLE = "The Umbrella Stand\n\nMrs. Lin put a stand outside her shop.\n\nEveryone smiled.";
const ARTICLE_TITLE = "The Umbrella Stand";
// One line over 200 characters: still an article, and its title is the first sentence.
const LONG = "Mrs. Lin put a stand outside her shop. Everyone who passed by smiled at it and left an umbrella there.";

beforeEach(() => signIn());

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  [`POST ${SESSIONS}`]: prepSession([]),
  [`GET ${SESSIONS}/7`]: prepSession([]),
  ...extra,
});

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

describe("an article pasted into the home box (#319)", () => {
  it("a pasted article is attached under its first line, and 放回框裡 puts it in the box", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "Manna 幫我設計" }));

    await user.click(box());
    await user.paste(ARTICLE);

    // The paste must not land in the box, otherwise she would send it as a request.
    expect(box()).toHaveValue("");
    expect(screen.getByRole("button", { name: `移除「${ARTICLE_TITLE}」` })).toBeTruthy();
    expect(screen.getByText("已把貼上的文字當成文章附上。")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "放回框裡" }));

    expect(box()).toHaveValue(ARTICLE);
    expect(screen.queryByRole("button", { name: `移除「${ARTICLE_TITLE}」` })).toBeNull();
    expect(screen.queryByText("已把貼上的文字當成文章附上。")).toBeNull();
  });

  it("a short paste stays in the box", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "Manna 幫我設計" }));

    await user.click(box());
    await user.paste("多一點推論題");

    expect(box()).toHaveValue("多一點推論題");
    expect(screen.queryByText("已把貼上的文字當成文章附上。")).toBeNull();
    expect(screen.queryByRole("button", { name: "放回框裡" })).toBeNull();
  });

  it("照我的範本設計 attaches it as the lesson text", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "照我的範本設計" }));

    await user.click(box());
    await user.paste(ARTICLE);

    // Under the template card the article is the 課文, so the wording says so.
    expect(screen.getByRole("button", { name: `移除課文「${ARTICLE_TITLE}」` })).toBeTruthy();
    expect(screen.getByText("已把貼上的文字當成課文附上。")).toBeTruthy();
  });

  it("Manna 幫我設計 sends the pasted article as the material", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "Manna 幫我設計" }));

    await user.click(box());
    await user.paste(ARTICLE);
    await user.type(box(), "多一點推論題");
    await user.click(screen.getByRole("button", { name: "送出" }));

    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    // The box text is the request; the pasted article travels as the material.
    expect(api.lastBody("POST", SESSIONS)).toMatchObject({
      material: { title: ARTICLE_TITLE, text: ARTICLE },
    });
  });

  it("我想逐步設計 puts the pasted article into step 1 under a title she can change", async () => {
    const pasted = `${LONG} ${LONG}`;
    const api = mockApi(routes({
      "GET /api/units": [unit],
      "POST /api/units/1/lessons": lesson({ id: 50, title: "Umbrella" }),
      "PUT /api/lessons/50/sop/material": {},
    }));
    const user = userEvent.setup();
    const { router } = renderApp("/");
    await screen.findByRole("heading", { name: HOME, level: 2 });
    await user.click(tiles().getByRole("radio", { name: "我想逐步設計" }));

    await user.click(box());
    await user.paste(pasted);
    await user.click(screen.getByRole("button", { name: "送出" }));

    await screen.findByRole("option", { name: "倒裝句單元" });
    const d = dialog();
    // She has to know up front that the article lands in step 1.
    expect(d.getByText("附上的文章會放進第一步「閱讀教材」，進去後還可以修改。")).toBeTruthy();
    expect(d.getByRole("textbox", { name: "教材標題" })).toHaveValue("Mrs. Lin put a stand outside her shop.");
    expect(d.getByRole("textbox", { name: "課例名稱" })).toHaveValue("Mrs. Lin put a stand outside her shop.");

    await user.clear(d.getByRole("textbox", { name: "教材標題" }));
    await user.type(d.getByRole("textbox", { name: "教材標題" }), "Umbrella");
    expect(d.getByRole("textbox", { name: "課例名稱" })).toHaveValue("Umbrella");

    await user.click(d.getByRole("button", { name: "開始逐步設計" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/lessons/50"));

    expect(api.lastBody("POST", "/api/units/1/lessons")).toMatchObject({ title: "Umbrella", entry: "home" });
    expect(api.lastBody("PUT", "/api/lessons/50/sop/material")).toMatchObject({
      title: "Umbrella",
      text: pasted.trim(),
    });
  });
});

describe("isPastedArticle and articleTitleFromText", () => {
  it("treats a paste as an article only when it has two or more non-empty lines or is over 200 characters", () => {
    expect(isPastedArticle("多一點推論題")).toBe(false);
    expect(isPastedArticle("The Umbrella Stand\n\nMrs. Lin put a stand outside.")).toBe(true);
    // Blank lines are not content, so they must not turn a one-line paste into an article.
    expect(isPastedArticle("one line\n\n\n")).toBe(false);
    expect(isPastedArticle("x".repeat(201))).toBe(true);
    expect(isPastedArticle("x".repeat(200))).toBe(false);
  });

  it("titles the article from its first line, or from its first sentence when it is long", () => {
    expect(articleTitleFromText("\n\nThe Umbrella Stand\n\nMrs. Lin put a stand outside.")).toBe("The Umbrella Stand");
    // 「Mrs.」 is an abbreviation, not the end of a sentence.
    expect(articleTitleFromText("Mrs. Lin put a stand outside her shop. Everyone who passed by smiled at it and left an umbrella there.")).toBe("Mrs. Lin put a stand outside her shop.");
    expect(articleTitleFromText("林太太在店門口放了一個傘架。每個經過的人都對它微笑，下雨的時候還會把多出來的傘留在那裡給需要的人用，這樣大家都不會淋濕了呢真好。")).toBe("林太太在店門口放了一個傘架。");
    expect(articleTitleFromText("Every morning the old man walked slowly to the corner shop and bought a newspaper and a small bottle of milk for his cat")).toBe("Every morning the old man walked slowly to the corner shop…");
    expect(articleTitleFromText("每天早上那位老先生都會慢慢走到街角的商店買一份報紙和一小瓶牛奶給他的貓喝然後坐在門口的長椅上看著來來往往的人直到中午才回家吃飯")).toBe("每天早上那位老先生都會慢慢走到街角的商店買一份報紙和一小瓶牛奶給他的貓喝然後坐在門口的長椅上看著來來往往的人直到中午才回…");
  });
});
