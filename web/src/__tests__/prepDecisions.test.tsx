// 學習單產生之後還等老師的事，在對話裡一張一張問：需要素材的區塊、沒有產生成功的區塊。
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WorksheetState, WsBlock } from "../api/types";
import { sheetBlockNames } from "../components/draftReview/DraftCheckSide";
import { ATTACH_LABEL } from "../components/material/AttachDialog";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import {
  DECISION_AGAIN,
  DECISION_GIVE,
  DECISION_LATER,
  DECISION_NOT_SENT,
  DECISION_Q,
  DECISION_SELF,
  DECISION_STEP,
  DECISION_WHERE_Q,
  SUPPLIED_NOTE,
} from "../lib/prepDecisions";
import {
  VERSIONED_PREP_PROMPT,
  VERSIONED_PREP_WORKSHEET_API as WS,
  versionedPrepRoutes,
} from "../test/fixtures/prep";
import { versionedPrepWorksheet, worksheetContent, worksheetState, wsBlock } from "../test/fixtures/worksheet";
import { baseRoutes, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const SUPPLY = `${WS}/blocks/b1/supplied-material`;
const REGENERATE = `${WS}/blocks/b2/regenerate`;

const MATERIAL_MESSAGE = "這一區需要你提供素材（影片的逐字稿），Manna 不會自己編造。";
const FAILED_MESSAGE = "Manna 沒有寫出這一區：AI 服務沒有回應。";
const NOT_TAKEN = "這份教材已經有老師用過了。";

const needsMaterialBlock = wsBlock("b1", { title: "Paragraph 1", message: MATERIAL_MESSAGE });
const failedBlock = wsBlock("b2", { title: "Paragraph 2", message: FAILED_MESSAGE });

/** The worksheet beside the conversation, holding these blocks. */
const sheet = (blocks: WsBlock[], overrides: Partial<WorksheetState> = {}) =>
  worksheetState({
    ...versionedPrepWorksheet(VERSIONED_PREP_PROMPT),
    content: worksheetContent(blocks, { levels: ["standard"] }),
    ...overrides,
  });

/** How the page names a block: the same words the card asks with. */
const nameOf = (blocks: WsBlock[], blockId: string) =>
  sheetBlockNames(worksheetContent(blocks, { levels: ["standard"] })).get(blockId)?.name ?? "";

/** The prep page with this worksheet beside the conversation. */
const routes = (ws: () => WorksheetState, extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  ...versionedPrepRoutes(),
  [`GET ${WS}`]: ws,
  ...extra,
});

/** The conversation column, once it is on screen: the card is portalled into it. */
const conversation = async () =>
  within(
    await waitFor(() => {
      const found = document.querySelector<HTMLElement>(".prep-split-chat");
      if (!found) throw new Error("the conversation is not on screen yet");
      return found;
    }),
  );

beforeEach(() => {
  signIn();
  sessionStorage.clear();
  worksheetConfig.pollMs = 20;
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("the decision card of the 備課對話", () => {
  it("asks in the conversation about a block that needs her material and hands over what she pastes", async () => {
    let supplied = false;
    const api = mockApi(
      routes(() => (supplied ? sheet([needsMaterialBlock], { running: true }) : sheet([needsMaterialBlock])), {
        [`POST ${SUPPLY}`]: () => {
          supplied = true;
          return sheet([needsMaterialBlock], { running: true });
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    const chat = await conversation();

    const question = DECISION_Q.material(nameOf([needsMaterialBlock], "b1"));
    await chat.findByText(question);
    expect(chat.getByText(MATERIAL_MESSAGE)).toBeInTheDocument();

    await user.click(chat.getByText(DECISION_GIVE));
    expect(await chat.findByText(DECISION_WHERE_Q)).toBeInTheDocument();

    await user.click(chat.getByText(ATTACH_LABEL.paste));
    const dialog = within(await screen.findByRole("dialog", { name: ATTACH_LABEL.paste }));
    await user.type(dialog.getByRole("textbox", { name: /教材標題/ }), "影片逐字稿");
    await user.type(dialog.getByRole("textbox", { name: "貼上教材文字" }), "Mrs. Lin opened the stand.");
    await user.click(dialog.getByRole("button", { name: "附上" }));

    await waitFor(() => expect(api.callsTo("POST", SUPPLY)).toHaveLength(1));
    expect(api.lastBody("POST", SUPPLY)).toEqual({
      material: { title: "影片逐字稿", text: "Mrs. Lin opened the stand." },
    });
    await waitFor(() => expect(chat.queryByText(question)).not.toBeInTheDocument());
  });

  it("says why the material was not taken and keeps the question", async () => {
    mockApi(
      routes(() => sheet([needsMaterialBlock]), {
        [`POST ${SUPPLY}`]: () => respond(409, { error: { code: "conflict", message: NOT_TAKEN } }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    const chat = await conversation();

    await chat.findByText(DECISION_Q.material(nameOf([needsMaterialBlock], "b1")));
    await user.click(chat.getByText(DECISION_GIVE));
    await user.click(chat.getByText(ATTACH_LABEL.paste));
    const dialog = within(await screen.findByRole("dialog", { name: ATTACH_LABEL.paste }));
    await user.type(dialog.getByRole("textbox", { name: "貼上教材文字" }), "Mrs. Lin opened the stand.");
    await user.click(dialog.getByRole("button", { name: "附上" }));

    expect(await chat.findByRole("alert")).toHaveTextContent(DECISION_NOT_SENT(NOT_TAKEN));
    expect(chat.getByText(DECISION_WHERE_Q)).toBeInTheDocument();
  });

  it.each([
    [DECISION_SELF, "sheet-block-b1"],
    [DECISION_LATER, DECISION_Q.failed(nameOf([needsMaterialBlock, failedBlock], "b2"))],
  ])("%s puts the question away and asks about the next block, and the focus goes to %s", async (option, focus) => {
    mockApi(routes(() => sheet([needsMaterialBlock, failedBlock])));
    const user = userEvent.setup();
    const page = renderApp("/prep/7");
    const chat = await conversation();

    const first = DECISION_Q.material(nameOf([needsMaterialBlock, failedBlock], "b1"));
    await chat.findByText(first);
    await user.click(chat.getByText(option));

    const next = DECISION_Q.failed(nameOf([needsMaterialBlock, failedBlock], "b2"));
    expect(await chat.findByText(next)).toBeInTheDocument();
    expect(chat.getByText(DECISION_STEP(1))).toBeInTheDocument();
    expect(chat.queryByText(/還有/)).not.toBeInTheDocument();

    // 「我自己寫」 lands on the block on the worksheet (the editor focuses it); 「先不處理」 on the next card.
    const landed = focus.startsWith("sheet-block-") ? document.getElementById(focus) : chat.getByText(next);
    await waitFor(() => expect(landed).toHaveFocus());

    // The answer is kept for this worksheet: the page does not ask about the first block again.
    page.unmount();
    renderApp("/prep/7");
    const second = await conversation();
    await second.findByText(next);
    expect(second.queryByText(first)).not.toBeInTheDocument();
  });

  it("regenerates a block that failed from its card", async () => {
    let refused = true;
    const api = mockApi(
      routes(() => sheet([failedBlock]), {
        [`POST ${REGENERATE}`]: () => {
          if (refused) {
            refused = false;
            return respond(409, { error: { code: "conflict", message: NOT_TAKEN } });
          }
          return sheet([failedBlock], { running: true });
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/prep/7");
    const chat = await conversation();

    await chat.findByText(DECISION_Q.failed(nameOf([failedBlock], "b2")));
    await user.click(chat.getByText(DECISION_AGAIN));
    expect(await chat.findByRole("alert")).toHaveTextContent(NOT_TAKEN);
    await user.click(chat.getByText(DECISION_AGAIN));
    await waitFor(() => expect(api.callsTo("POST", REGENERATE)).toHaveLength(2));
  });

  it("says on the worksheet which material a block was written from", async () => {
    const suppliedBlock = wsBlock("b1", {
      title: "Paragraph 1",
      supplied_material: { material_id: 3, title: "Video transcript" },
    });
    // A block that failed still carries its message: the note and the message would contradict.
    const failedWithMaterial = wsBlock("b2", {
      title: "Paragraph 2",
      message: FAILED_MESSAGE,
      supplied_material: { material_id: 4, title: "Handout" },
    });
    mockApi(routes(() => sheet([suppliedBlock, failedWithMaterial])));
    renderApp("/prep/7");
    await conversation();

    expect(await screen.findByText(SUPPLIED_NOTE("Video transcript"))).toBeInTheDocument();
    expect(screen.queryByText(SUPPLIED_NOTE("Handout"))).not.toBeInTheDocument();
    // The block that says nothing is not asked about.
    expect(screen.queryByText(DECISION_Q.material(nameOf([suppliedBlock], "b1")))).not.toBeInTheDocument();
  });
});
