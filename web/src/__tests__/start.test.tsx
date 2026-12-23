// The home page's chat window (issue #321): one question at a time, the answers kept as rows in
// 「已經決定的」, and the last card 「可以開始了」 that sends the 備課對話.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Sample, SchoolClass } from "../api/types";
import { emptyHomeDraft, saveHomeDraft } from "../lib/longMaterial";
import { HOME_Q, startToolOf } from "../lib/start";
import { beforeEach, describe, expect, it } from "vitest";
import { prepSession } from "../test/fixtures/prep";
import { baseRoutes, materialBrowse, materialCard, mockApi, renderApp, respond, schoolClass, signIn } from "../test/mockApi";

const SESSIONS = "/api/prep-sessions";
const ARTICLE = "這次要用哪一篇文章？";
const MODE = "學生什麼時候做？";
const REQUEST = "還有要交代 Manna 的嗎？（可以不寫）";

type User = ReturnType<typeof userEvent.setup>;

const routes = (extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  // A pasted text is counted, so the row can say how many paragraphs it has.
  "POST /api/materials/split-preview": { paragraph_count: 3 },
  [`POST ${SESSIONS}`]: prepSession([]),
  [`GET ${SESSIONS}/7`]: prepSession([]),
  ...extra,
});

const requestBox = () => screen.getByRole("textbox", { name: REQUEST });

/** One row of 「已經決定的」: the label, the value and its 「改」. */
async function rowOf(label: string): Promise<HTMLElement> {
  const button = await screen.findByRole("button", { name: `改${label}` });
  const row = button.closest("li") ?? button.closest("tr") ?? button.parentElement;
  if (!row) throw new Error(`找不到「${label}」這列`);
  return row as HTMLElement;
}

/** 貼上文字 through the dialog the article card opens. */
async function pasteText(user: User, text: string) {
  const card = await screen.findByRole("region", { name: ARTICLE });
  await user.click(within(card).getByRole("button", { name: "貼上文字" }));
  const dialog = within(await screen.findByRole("dialog"));
  await user.type(dialog.getByRole("textbox", { name: /內容|文字|課文/ }), text);
  await user.click(dialog.getByRole("button", { name: /^(加入|附上|用這段|確定)/ }));
}

/** A text of `count` paragraphs (a blank line between them). */
const paragraphsText = (count: number) =>
  Array.from({ length: count }, (_, i) => `Paragraph ${i + 1}.`).join("\n\n");

/** A library material of `count` paragraphs, as the picker's list, its detail and the editor read it. */
function libraryMaterial(id: number, count: number) {
  return {
    id,
    title: `課文 ${id}`,
    kind: "text",
    origin: "paste",
    paragraph_count: count,
    text: paragraphsText(count),
    paragraphs: Array.from({ length: count }, (_, i) => ({ id: `p${i + 1}`, no: i + 1, text: `Paragraph ${i + 1}.` })),
  };
}

/** The library routes a long material needs: the list, its detail, and making one from pasted text. */
const libraryRoutes = (id: number, material: ReturnType<typeof libraryMaterial>) => ({
  "GET /api/browse/materials": materialBrowse([
    materialCard({ id, title: material.title, paragraph_count: material.paragraph_count }),
  ]),
  [`GET /api/materials/${id}`]: material,
  "POST /api/materials": material,
});

const LONG_PARAGRAPHS = 45;

beforeEach(() => {
  window.localStorage.clear();
  window.sessionStorage.clear();
  signIn();
});

describe("逐步開始的一頁一題", () => {
  it("starts with the article question only", async () => {
    mockApi(routes());
    renderApp("/start/worksheet");
    expect(await screen.findByRole("region", { name: ARTICLE })).toBeInTheDocument();
    expect(await rowOf("要做什麼")).toHaveTextContent("Manna 幫我設計");
    expect(screen.getByText("第 1 題，共 3 題")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: ARTICLE })).toBeInTheDocument();
    expect(screen.queryByText("學生什麼時候做？")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "開始產生" })).not.toBeInTheDocument();
  });

  it("keeps each answer as a row and ends at 「可以開始了」", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    expect(await rowOf("文章")).toHaveTextContent(/（3 段）/);
    expect(screen.getByRole("button", { name: "改文章" })).toBeInTheDocument();
    expect(screen.getByText("第 2 題，共 3 題")).toBeInTheDocument();

    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(screen.getByRole("button", { name: "讀完再做" }));
    expect(await rowOf("學生什麼時候做")).toHaveTextContent("讀完再做");
    expect(await screen.findByRole("heading", { name: "可以開始了" })).toBeInTheDocument();
    expect(screen.getByText("最後確認")).toBeInTheDocument();
  });

  it("moves the focus to the card that comes next", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: "邊讀邊做" }));
    expect(await screen.findByRole("heading", { name: "可以開始了" })).toHaveFocus();
  });

  it("reopens an answered card with 「改」 and lets it be left as it was", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: "邊讀邊做" }));

    await user.click(await screen.findByRole("button", { name: "改學生什麼時候做" }));
    const card = await screen.findByRole("region", { name: MODE });
    expect(within(card).getByRole("button", { name: "不改了" })).toBeInTheDocument();

    await user.click(within(card).getByRole("button", { name: "不改了" }));
    expect(await screen.findByRole("heading", { name: "可以開始了" })).toBeInTheDocument();
    expect(await rowOf("學生什麼時候做")).toHaveTextContent("邊讀邊做");

    await user.click(await screen.findByRole("button", { name: "改學生什麼時候做" }));
    await user.click(await screen.findByRole("button", { name: "讀完再做" }));
    expect(await rowOf("學生什麼時候做")).toHaveTextContent("讀完再做");
  });

  it("shows what is used now when the article is changed, and keeps the request", async () => {
    let previews = 0;
    mockApi(routes({ "POST /api/materials/split-preview": () => ({ paragraph_count: (previews += 1) * 3 }) }));
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: "邊讀邊做" }));
    await user.type(await requestBox(), "請多著重在字彙。");

    await user.click(await screen.findByRole("button", { name: "改文章" }));
    const card = await screen.findByRole("region", { name: ARTICLE });
    expect(screen.getByText(/現在用的是：/)).toBeInTheDocument();
    expect(within(card).getByRole("button", { name: "上傳檔案" })).toBeInTheDocument();
    expect(within(card).getByRole("button", { name: "從教材挑選" })).toBeInTheDocument();
    expect(within(card).getByRole("button", { name: "貼上文字" })).toBeInTheDocument();

    await pasteText(user, "Ants walk in lines.");
    expect(await rowOf("文章")).toHaveTextContent(/（6 段）/);
    expect(requestBox()).toHaveValue("請多著重在字彙。");
  });

  it("tags the mode used last and remembers the new one", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    window.localStorage.setItem("manna.start.lastMode", "after");
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");

    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    const group = await screen.findByRole("group", { name: MODE });
    const after = within(group).getByRole("button", { name: "讀完再做" });
    const during = within(group).getByRole("button", { name: "邊讀邊做" });
    // The tag sits inside the button it belongs to, and is never read as part of the choice's name.
    expect(after).toHaveAccessibleName("讀完再做");
    expect(within(after).getByText("上次用這個")).toBeInTheDocument();
    expect(within(during).queryByText("上次用這個")).not.toBeInTheDocument();

    await user.click(during);
    expect(window.localStorage.getItem("manna.start.lastMode")).toBe("during");
  });

  it("answers the article card with 「用範例試試」", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await user.click(await screen.findByRole("button", { name: "用範例試試" }));
    expect(await screen.findByRole("button", { name: "改文章" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "閱讀學習單" })).toBeInTheDocument();
  });

  it("takes the draft saved for this history entry", async () => {
    mockApi(routes());
    saveHomeDraft("default", { ...emptyHomeDraft(), clicked: { tool: "mimic" }, text: "別頁的草稿" });
    const other = renderApp("/");
    expect(await rowOf("要做什麼")).toHaveTextContent("照我的範本設計");
    other.unmount();

    saveHomeDraft("default", {
      ...emptyHomeDraft(),
      clicked: { tool: "worksheet" },
      choice: { way: "paste", picked: null, title: "", text: "Bees help plants grow." },
      text: "Bees help plants grow.",
      modeDone: true,
    });
    renderApp("/");
    expect(await screen.findByRole("heading", { name: "可以開始了" })).toBeInTheDocument();
    expect(requestBox()).toHaveValue("Bees help plants grow.");
  });

  it("sends /start/:tool where it belongs", async () => {
    mockApi(routes());
    const home = renderApp("/start/worksheet");
    await waitFor(() => expect(home.router.state.location.pathname).toBe("/"));
    expect(await rowOf("要做什麼")).toHaveTextContent("Manna 幫我設計");
    home.unmount();

    const kit = renderApp("/start/kit");
    await waitFor(() => expect(kit.router.state.location.pathname).toBe("/create/kit"));
    kit.unmount();

    const lost = renderApp("/start/nonsense");
    await waitFor(() => expect(lost.router.state.location.pathname).toBe("/"));
    expect(await screen.findByRole("region", { name: HOME_Q })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "已經決定的" })).not.toBeInTheDocument();
  });

  it("picks the start page from the draft", () => {
    expect(startToolOf({ ...emptyHomeDraft(), clicked: { tool: "mimic" } })).toBe("mimic");
    expect(startToolOf({ ...emptyHomeDraft(), clicked: { tool: "stepwise" } })).toBe("stepwise");
    // A draft holding a sample belongs to 照我的範本設計, unless it is Manna 幫我設計's own.
    const sample: Sample = { kind: "material", material: { id: 3, title: "示範講義" } };
    expect(startToolOf({ ...emptyHomeDraft(), sample })).toBe("mimic");
    expect(startToolOf({ ...emptyHomeDraft(), clicked: { tool: "worksheet" }, sample })).toBe("worksheet");
    expect(startToolOf(null)).toBe("worksheet");
    expect(startToolOf({ ...emptyHomeDraft(), clicked: { tool: "activity" } })).toBe("worksheet");
    expect(startToolOf(emptyHomeDraft())).toBe("worksheet");
  });

  it("does not offer 再試一次 on a card that is not the last one", async () => {
    const material = libraryMaterial(21, LONG_PARAGRAPHS);
    mockApi(
      routes({
        // The session POST is refused for real, so the last card shows the fix buttons.
        [`POST ${SESSIONS}`]: respond(500, { error: { code: "internal", message: "Manna 沒有產生完，請再試一次。" } }),
        ...libraryRoutes(21, material),
      }),
    );
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: "邊讀邊做" }));
    await user.click(await screen.findByRole("button", { name: "開始產生" }));
    expect(await screen.findByRole("button", { name: "再試一次" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "換一份教材" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "換一份教材" }));
    const picker = within(await screen.findByRole("dialog"));
    await user.click(await picker.findByRole("button", { name: /選用「課文 21」/ }));
    expect(
      await screen.findByRole("heading", { name: `這份課文有 ${LONG_PARAGRAPHS} 段，要怎麼用？` }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "再試一次" })).not.toBeInTheDocument();
  });

  it("keeps 全部都用 when the paragraph picker is cancelled", async () => {
    const material = libraryMaterial(21, LONG_PARAGRAPHS);
    mockApi(
      routes({
        "POST /api/materials/split-preview": { paragraph_count: LONG_PARAGRAPHS },
        // Pasted text is stored in the library first; the picker then reads the stored material.
        "POST /api/materials": material,
        [`GET /api/materials/21`]: material,
      }),
    );
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, paragraphsText(LONG_PARAGRAPHS));
    expect(
      await screen.findByRole("heading", { name: `這份課文有 ${LONG_PARAGRAPHS} 段，要怎麼用？` }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "全部都用" }));
    await user.click(await screen.findByRole("button", { name: "改段落" }));
    await user.click(screen.getByRole("button", { name: "只選要用的段落" }));
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: "不改了" }));
    expect(await screen.findByRole("heading", { name: "這次要做哪一種？" })).toBeInTheDocument();
    expect(await rowOf("段落")).toHaveTextContent("全部都用");
  });

  it("gives the focus back to the option that opened a dialog", async () => {
    mockApi(routes({ "GET /api/browse/materials": materialBrowse([]) }));
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    const card = await screen.findByRole("region", { name: ARTICLE });
    const pick = within(card).getByRole("button", { name: "從教材挑選" });
    await user.click(pick);
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    expect(pick).toHaveFocus();
  });
});

describe("沒選班級的提醒（#635）", () => {
  const REMINDER = "你寫過班級特性，但這次沒有選班級，Manna 不會用到。";

  async function toConfirm(classes: SchoolClass[]) {
    mockApi(routes({ "GET /api/classes": classes }));
    const user = userEvent.setup();
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: "讀完再做" }));
    await rowOf("班級");
    return user;
  }

  it("says the profile is not used, and 選班級 opens the class card until one is chosen", async () => {
    const user = await toConfirm([schoolClass()]);
    expect(screen.getByText(REMINDER)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "選班級" }));
    await user.click(await screen.findByRole("button", { name: /^高一 3 班/ }));
    expect(await rowOf("班級")).toHaveTextContent("高一 3 班");
    expect(screen.queryByText(REMINDER)).not.toBeInTheDocument();
  });

  it("says nothing when no class has a profile", async () => {
    await toConfirm([schoolClass({ class_profile: "  " })]);
    expect(screen.queryByText(REMINDER)).not.toBeInTheDocument();
  });
});

describe("需要配圖（#655）", () => {
  const QUESTION = "哪裡需要配圖？（可以複選）";

  /** The last card, reached with a pasted text and 學生什麼時候做 answered. */
  async function atConfirm(user: User, mode: "邊讀邊做" | "讀完再做" = "邊讀邊做") {
    renderApp("/start/worksheet");
    await pasteText(user, "Bees help plants grow.");
    await user.click(await screen.findByRole("button", { name: "閱讀學習單" }));
    await user.click(await screen.findByRole("button", { name: mode }));
    await screen.findByRole("heading", { name: "可以開始了" });
  }
  async function openPictures(user: User) {
    await user.click(await screen.findByRole("button", { name: "改需要配圖" }));
    return within(await screen.findByRole("region", { name: QUESTION }));
  }
  const done = (card: ReturnType<typeof within>, user: User) => user.click(card.getByRole("button", { name: "好了" }));
  async function sent(user: User, api: ReturnType<typeof mockApi>) {
    await user.click(screen.getByRole("button", { name: "開始產生" }));
    await waitFor(() => expect(api.callsTo("POST", SESSIONS)).toHaveLength(1));
    return (api.lastBody("POST", SESSIONS) as { options?: { pictures?: unknown } }).options?.pictures;
  }

  it("says 「Manna 決定」 and sends nothing by default", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    await atConfirm(user);
    expect(await rowOf("需要配圖")).toHaveTextContent("Manna 決定");
    expect(await sent(user, api)).toBeUndefined();
  });

  it("sends what was ticked, with the words trimmed", async () => {
    const api = mockApi(routes());
    const user = userEvent.setup();
    await atConfirm(user);
    const card = await openPictures(user);
    await user.click(card.getByRole("checkbox", { name: "Exit ticket" }));
    await user.click(card.getByRole("checkbox", { name: "暖身活動" }));
    const words = card.getByRole("textbox", { name: "暖身活動要畫什麼（可以不寫）" });
    expect(words).toHaveAttribute("maxLength", "120");
    await user.type(words, "回收餐盤 ");
    // Unticked and ticked again: the words are still there.
    await user.click(card.getByRole("checkbox", { name: "暖身活動" }));
    await user.click(card.getByRole("checkbox", { name: "暖身活動" }));
    expect(card.getByRole("textbox", { name: "暖身活動要畫什麼（可以不寫）" })).toHaveValue("回收餐盤 ");
    await done(card, user);
    expect(await rowOf("需要配圖")).toHaveTextContent("暖身活動、Exit ticket");
    expect(await sent(user, api)).toEqual([
      { place: "warmup", what: "回收餐盤" },
      { place: "exit_ticket", what: "" },
    ]);
  });

  it("is left as it was by 不改了, and cleared by 「Manna 決定」", async () => {
    mockApi(routes());
    const user = userEvent.setup();
    await atConfirm(user);
    let card = await openPictures(user);
    await user.click(card.getByRole("checkbox", { name: "閱讀任務" }));
    await user.click(card.getByRole("button", { name: "不改了" }));
    expect(await rowOf("需要配圖")).toHaveTextContent("Manna 決定");

    card = await openPictures(user);
    await user.click(card.getByRole("checkbox", { name: "閱讀任務" }));
    await done(card, user);
    expect(await rowOf("需要配圖")).toHaveTextContent("閱讀任務");
    card = await openPictures(user);
    expect(card.getByRole("checkbox", { name: "閱讀任務" })).toBeChecked();
    await user.click(card.getByRole("button", { name: "Manna 決定" }));
    expect(await rowOf("需要配圖")).toHaveTextContent("Manna 決定");
  });

  it("offers only 題目 for 讀完再做, and does not send the other places", async () => {
    saveHomeDraft("default", {
      ...emptyHomeDraft(),
      clicked: { tool: "worksheet" },
      choice: { way: "paste", picked: null, title: "", text: "Bees help plants grow." },
      mode: "after",
      modeDone: true,
      pictures: [{ place: "warmup", what: "bees" }],
    });
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/");
    expect(await rowOf("需要配圖")).toHaveTextContent("Manna 決定");
    const card = await openPictures(user);
    expect(card.getAllByRole("checkbox")).toHaveLength(1);
    expect(card.getByRole("checkbox", { name: "題目" })).not.toBeChecked();
    await user.click(card.getByRole("button", { name: "不改了" }));
    expect(await sent(user, api)).toBeUndefined();
  });

  it("is kept in the draft, and a malformed one reads as none", async () => {
    const stored = {
      ...emptyHomeDraft(),
      clicked: { tool: "worksheet" as const },
      choice: { way: "paste" as const, picked: null, title: "", text: "Bees help plants grow." },
      modeDone: true,
    };
    mockApi(routes());
    saveHomeDraft("default", { ...stored, pictures: "warmup" as never });
    const first = renderApp("/");
    expect(await rowOf("需要配圖")).toHaveTextContent("Manna 決定");
    first.unmount();

    saveHomeDraft("default", { ...stored, pictures: [{ place: "tasks", what: "" }] });
    renderApp("/");
    expect(await rowOf("需要配圖")).toHaveTextContent("閱讀任務");
  });
});
