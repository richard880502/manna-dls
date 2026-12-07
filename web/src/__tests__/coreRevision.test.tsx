import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { CoreRevision, RevisionBookmark, RevisionDraftRequest, RevisionVersion } from "../api/types";
import { baseRoutes, coreVersion, focus, mockApi, renderApp, signIn, type MockCall } from "../test/mockApi";

const REVISION = "/api/units/1/core/revision";
const CORE = "/api/units/1/core";

const bookmarks: RevisionBookmark[] = [
  { event_id: 70, run_id: 31, run_date: "2026-11-25T02:00:00Z", lesson_title: "第 1 節", note: "學生分不清 because" },
  { event_id: 71, run_id: 32, run_date: "2026-11-27T02:00:00Z", lesson_title: "第 2 節", note: "例句太難" },
];

function version(extra: Partial<RevisionVersion> = {}): RevisionVersion {
  const base = coreVersion([focus(21, 1, "因果句", { Q1: { answer: "學生分得清原因", status: "filled" } })], {
    id: 600,
    phase: "post",
  });
  return { ...base, headline: "", headline_skipped: null, ...extra };
}

function revision(status: CoreRevision["status"], extra: Partial<CoreRevision> = {}): CoreRevision {
  return {
    status,
    version: status === "none" ? null : version(),
    before: status === "none" ? {} : { "21": { Q1: "學生分得清原因" } },
    bookmarks,
    links: [],
    ...extra,
  };
}

const preDone = coreVersion([focus(11, 1, "因果句")], { completed_at: "2026-11-20T03:00:00Z" });

describe("revision entry on the CoRe page", () => {
  it("offers to start once the pre-teaching version is done, with a hint that never blocks", async () => {
    signIn();
    mockApi({ ...baseRoutes(), [`GET ${CORE}`]: preDone, [`GET ${REVISION}`]: revision("none") });
    renderApp("/units/1/core");
    const link = await screen.findByRole("link", { name: "教完了，修訂單元想法" });
    expect(link).toHaveAttribute("href", "/units/1/core?revise=1");
    expect(screen.getByText(/教完後 3–7 天是修訂的好時機/)).toBeInTheDocument();
  });

  it("continues a revision in progress and is absent while the pre version is not done", async () => {
    signIn();
    mockApi({ ...baseRoutes(), [`GET ${CORE}`]: preDone, [`GET ${REVISION}`]: revision("draft") });
    renderApp("/units/1/core");
    expect(await screen.findByRole("link", { name: "繼續修訂單元想法" })).toBeInTheDocument();
  });

  it("is not shown before the pre version is completed", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      [`GET ${CORE}`]: coreVersion([focus(11, 1, "因果句")]),
      [`GET ${REVISION}`]: revision("none"),
    });
    renderApp("/units/1/core");
    await screen.findByRole("group", { name: /你希望學生學會什麼？/ });
    expect(screen.queryByRole("link", { name: /修訂單元想法/ })).not.toBeInTheDocument();
    expect(api.callsTo("GET", REVISION)).toHaveLength(0);
  });
});

describe("revising", () => {
  function routes(extra: Record<string, unknown> = {}) {
    return {
      ...baseRoutes(),
      [`GET ${REVISION}`]: revision("draft"),
      [`PUT ${REVISION}/draft`]: (call: MockCall) => {
        const body = call.body as RevisionDraftRequest;
        return revision("draft", { links: body.links });
      },
      ...extra,
    };
  }

  it("starts a revision from the intro", async () => {
    signIn();
    const api = mockApi({
      ...baseRoutes(),
      [`GET ${REVISION}`]: revision("none"),
      [`POST ${REVISION}`]: revision("draft"),
    });
    const user = userEvent.setup();
    renderApp("/units/1/core?revise=1");
    await user.click(await screen.findByRole("button", { name: "開始修訂" }));
    expect(api.callsTo("POST", REVISION)).toHaveLength(1);
    expect(await screen.findByRole("heading", { name: "修訂單元想法" })).toBeInTheDocument();
  });

  it("shows the pre answer read-only beside the editable one and saves ticks and unticks", async () => {
    signIn();
    const api = mockApi(routes());
    const user = userEvent.setup();
    renderApp("/units/1/core?revise=1");
    const q1 = within(await screen.findByRole("group", { name: /你希望學生學會什麼？/ }));
    expect(q1.getByText("教之前")).toBeInTheDocument();
    expect(q1.getAllByText("學生分得清原因").length).toBeGreaterThan(0);
    const answer = q1.getByRole("textbox", { name: "下次再教" });
    await user.clear(answer);
    await user.type(answer, "學生分得清原因與結果");
    fireEvent.click(q1.getByText(/上課時的標記/));
    await user.click(q1.getByRole("checkbox", { name: /學生分不清 because/ }));
    await user.click(screen.getByRole("button", { name: "先存起來" }));
    await screen.findByText(/已存起來/);
    const saved = api.lastBody("PUT", `${REVISION}/draft`) as RevisionDraftRequest;
    expect(saved.links).toEqual([{ focus_id: 21, question_id: "Q1", record_event_id: 70 }]);
    expect(saved.focuses[0]?.responses.Q1?.answer).toBe("學生分得清原因與結果");

    await user.click(q1.getByRole("checkbox", { name: /學生分不清 because/ }));
    await user.click(screen.getByRole("button", { name: "先存起來" }));
    await waitFor(() => expect(api.callsTo("PUT", `${REVISION}/draft`)).toHaveLength(2));
    expect((api.lastBody("PUT", `${REVISION}/draft`) as RevisionDraftRequest).links).toEqual([]);
  });

  it("asks what the teacher newly thought of and saves the sentence", async () => {
    signIn();
    const api = mockApi(
      routes({
        [`POST ${REVISION}/complete`]: revision("completed", {
          version: version({ completed_at: "2026-12-02T03:00:00Z", headline: "要先看主詞", headline_skipped: false }),
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core?revise=1");
    await user.click(await screen.findByRole("button", { name: "完成修訂" }));
    const dialog = within(await screen.findByRole("dialog", { name: "這次你多想到了什麼？" }));
    await user.type(dialog.getByRole("textbox"), "要先看主詞");
    await user.click(dialog.getByRole("button", { name: "儲存這一句" }));
    await screen.findByRole("heading", { name: "修訂完成" });
    expect(api.lastBody("POST", `${REVISION}/complete`)).toEqual({ headline: "要先看主詞" });
    expect(screen.getByText("「要先看主詞」")).toBeInTheDocument();
  });

  it("lets the teacher skip the sentence", async () => {
    signIn();
    const api = mockApi(
      routes({
        [`POST ${REVISION}/complete`]: revision("completed", {
          version: version({ completed_at: "2026-12-02T03:00:00Z", headline_skipped: true }),
        }),
      }),
    );
    const user = userEvent.setup();
    renderApp("/units/1/core?revise=1");
    await user.click(await screen.findByRole("button", { name: "完成修訂" }));
    const dialog = within(await screen.findByRole("dialog", { name: "這次你多想到了什麼？" }));
    expect(dialog.getByRole("textbox")).toHaveAttribute("maxlength", "80");
    await user.click(dialog.getByRole("button", { name: "略過" }));
    await screen.findByRole("heading", { name: "修訂完成" });
    expect(api.lastBody("POST", `${REVISION}/complete`)).toEqual({ skipped: true });
  });
});

describe("看其他改動", () => {
  it("lists changed questions with the added text highlighted", async () => {
    signIn();
    mockApi({
      ...baseRoutes(),
      "GET /api/units/1/core/changes": {
        version_id: 600,
        completed_at: "2026-12-02T03:00:00Z",
        headline: "要先看主詞",
        cells: [
          {
            focus_id: 21,
            focus_position: 1,
            big_idea: "因果句",
            question_id: "Q4",
            prompt: "這個重要概念可能哪裡難教？",
            before: "子句很長",
            after: "子句很長，要先找主詞",
            added_chars: 6,
            removed_chars: 0,
            before_segments: [{ text: "子句很長", kind: "same" }],
            after_segments: [
              { text: "子句很長", kind: "same" },
              { text: "，要先找主詞", kind: "added" },
            ],
            link: { run_id: 31, event_id: 70, run_date: "2026-11-25T02:00:00Z" },
          },
        ],
      },
    });
    const { container } = renderApp("/units/1/core?changes=1");
    expect(await screen.findByText("這個重要概念可能哪裡難教？")).toBeInTheDocument();
    expect([...container.querySelectorAll("mark.diff-added")].map((m) => m.textContent)).toEqual(["，要先找主詞"]);
    expect(screen.getByRole("link", { name: "回到當時課堂 →" })).toHaveAttribute("href", "/runs/31/review");
  });
});
