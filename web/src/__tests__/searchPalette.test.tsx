import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SearchPalette } from "../components/shell/SearchPalette";
import { foldIntoPreps, prepSubtitle, searchConfig, searchSubtitle } from "../lib/globalSearch";
import { mockApi } from "../test/mockApi";

const item = (kind: string, id: number, title: string, extra: object = {}) => ({
  kind,
  id,
  title,
  url: kind === "unit" ? `/units/${id}` : kind === "worksheet" ? `/worksheets/${id}` : "/materials",
  updated_at: "2026-12-01T00:00:00Z",
  ...extra,
});

function Where() {
  return <p data-testid="where">{useLocation().pathname}</p>;
}

function setup() {
  const api = mockApi({
    "GET /api/search": () => ({
      items: [
        item("worksheet", 7, "因果句練習單"),
        item("unit", 3, "因果句寫作單元"),
        item("material", 9, "報紙短文", { snippet: "…談到因果句的用法…" }),
      ],
    }),
  });
  const router = createMemoryRouter(
    [{ path: "*", element: (<><SearchPalette /><Where /><input aria-label="別處的輸入" /></>) }],
    { initialEntries: ["/prep"] },
  );
  render(<RouterProvider router={router} />);
  return api;
}

beforeEach(() => {
  searchConfig.debounceMs = 0;
});

afterEach(() => {
  vi.restoreAllMocks();
});

/** jsdom is not an Apple platform: stub it to test the ⌘K half of the shortcut rule. */
const stubPlatform = (platform: string) =>
  vi.spyOn(navigator, "platform", "get").mockReturnValue(platform);

describe("SearchPalette", () => {
  it("opens from the button and from ⌘K on a Mac and Ctrl+K elsewhere, even inside a text field, and Escape closes", async () => {
    const user = userEvent.setup();
    setup();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /搜尋/ }));
    expect(screen.getByRole("dialog", { name: "搜尋" })).toBeInTheDocument();
    expect(screen.getByRole("combobox")).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // On a Mac the shortcut is ⌘K; Ctrl K is left alone there.
    stubPlatform("MacIntel");
    await user.keyboard("{Meta>}k{/Meta}");
    expect(screen.getByRole("dialog", { name: "搜尋" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await user.keyboard("{Control>}k{/Control}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await user.click(screen.getByLabelText("別處的輸入"));
    await user.keyboard("{Meta>}k{/Meta}");
    expect(screen.getByRole("dialog", { name: "搜尋" })).toBeInTheDocument();
    await user.keyboard("{Escape}");

    // Elsewhere it is Ctrl K.
    stubPlatform("Win32");
    await user.keyboard("{Control>}k{/Control}");
    expect(screen.getByRole("dialog", { name: "搜尋" })).toBeInTheDocument();
  });

  it("groups results by kind and opens the highlighted one with the arrow keys and Enter", async () => {
    const user = userEvent.setup();
    const api = setup();
    await user.keyboard("{Control>}k{/Control}");
    expect(screen.getByText(/輸入關鍵字/)).toBeInTheDocument();
    await user.type(screen.getByRole("combobox"), "因果句");

    const groups = await screen.findAllByRole("group");
    expect(groups.map((g) => g.firstElementChild?.textContent)).toEqual(["單元", "學習單", "教材"]);
    expect(api.calls.at(-1)?.url).toContain("q=%E5%9B%A0%E6%9E%9C%E5%8F%A5");

    const options = screen.getAllByRole("option");
    expect(options).toHaveLength(3);
    expect(options[0]).toHaveAttribute("aria-selected", "true");
    await user.keyboard("{ArrowDown}");
    expect(options[1]).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("combobox")).toHaveAttribute("aria-activedescendant", options[1]!.id);
    await user.keyboard("{ArrowUp}{ArrowUp}");
    expect(options[2]).toHaveAttribute("aria-selected", "true");
    await user.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(screen.getByTestId("where")).toHaveTextContent("/units/3"));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("opens a result on click and says when nothing matches", async () => {
    const user = userEvent.setup();
    setup();
    await user.keyboard("{Control>}k{/Control}");
    await user.type(screen.getByRole("combobox"), "x");
    await user.click(await screen.findByRole("option", { name: /因果句練習單/ }));
    await waitFor(() => expect(screen.getByTestId("where")).toHaveTextContent("/worksheets/7"));
  });

  it("shows the empty state", async () => {
    const user = userEvent.setup();
    mockApi({ "GET /api/search": { items: [] } });
    const router = createMemoryRouter([{ path: "*", element: <SearchPalette /> }]);
    render(<RouterProvider router={router} />);
    await user.keyboard("{Control>}k{/Control}");
    await user.type(screen.getByRole("combobox"), "沒有的詞");
    expect(await screen.findByText("找不到符合「沒有的詞」的內容。")).toBeInTheDocument();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("says the kind, the newest version and the conversation under a worksheet, so two of one title differ", async () => {
    const user = userEvent.setup();
    mockApi({
      "GET /api/search": {
        items: [
          item("worksheet", 7, "The Night Market Map: Worksheet", {
            worksheet: {
              output: "worksheet",
              version_no: 2,
              prep: { session_id: 42, title: "The Night Market Map", seq: 1 },
            },
          }),
          item("worksheet", 8, "The Night Market Map: Worksheet", {
            worksheet: {
              output: "tiered",
              version_no: 3,
              prep: { session_id: 42, title: "The Night Market Map", seq: 4 },
            },
          }),
          item("unit", 3, "The Night Market Map"),
        ],
      },
    });
    const router = createMemoryRouter([{ path: "*", element: <SearchPalette /> }]);
    render(<RouterProvider router={router} />);

    await user.keyboard("{Control>}k{/Control}");
    await user.type(screen.getByRole("combobox"), "night");

    // 單元 comes first (SEARCH_GROUPS order), then the two worksheets.
    const [unit, plain, tiered] = await screen.findAllByRole("option");
    expect(plain).toHaveTextContent("學習單・第 2 版・備課「The Night Market Map」第 1 則");
    expect(tiered).toHaveTextContent("差異化學習單・第 3 版・備課「The Night Market Map」第 4 則");
    expect(unit!.querySelector(".search-palette-sub")).toBeNull();
  });

  it("folds a 備課's worksheets into its row and says what was made there", async () => {
    const user = userEvent.setup();
    mockApi({
      "GET /api/search": {
        items: [
          item("prep_session", 42, "The Night Market Map", { url: "/prep/42" }),
          item("worksheet", 7, "The Night Market Map: Worksheet", {
            worksheet: {
              output: "worksheet",
              version_no: 2,
              prep: { session_id: 42, title: "The Night Market Map", seq: 1 },
            },
          }),
          item("worksheet", 8, "The Night Market Map: Reading", {
            worksheet: {
              output: "comprehension",
              version_no: 1,
              prep: { session_id: 42, title: "The Night Market Map", seq: 4 },
            },
          }),
        ],
      },
    });
    const router = createMemoryRouter([{ path: "*", element: <SearchPalette /> }]);
    render(<RouterProvider router={router} />);

    await user.keyboard("{Control>}k{/Control}");
    await user.type(screen.getByRole("combobox"), "night");

    // The 備課 row stays; its worksheets are folded into it, so no 學習單 group is shown.
    const [prep] = await screen.findAllByRole("option");
    expect(prep).toHaveTextContent("做好的：學習單、閱讀理解題");
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(screen.queryByRole("group", { name: "學習單" })).not.toBeInTheDocument();
  });

  it("searchSubtitle builds the subtitle from the worksheet facts", () => {
    const ws = (extra: object) =>
      searchSubtitle(item("worksheet", 7, "The Night Market Map: Worksheet", extra) as Parameters<typeof searchSubtitle>[0]);

    expect(searchSubtitle(item("unit", 3, "The Night Market Map") as Parameters<typeof searchSubtitle>[0])).toBeNull();
    expect(ws({ worksheet: { output: "comprehension", version_no: null } })).toBe("閱讀理解題");
    expect(
      ws({
        worksheet: { output: "worksheet", version_no: 1, prep: { session_id: 42, title: "   ", seq: null } },
      }),
    ).toBe("學習單・第 1 版・備課「未命名的備課」");
  });

  it("folds a worksheet into its 備課 when that conversation is among the results", () => {
    const ws = (id: number, sessionId: number, output: string) =>
      item("worksheet", id, "The Night Market Map: Worksheet", {
        worksheet: { output, version_no: 1, prep: { session_id: sessionId, title: "The Night Market Map", seq: 1 } },
      });
    const folded = foldIntoPreps([
      item("prep_session", 9, "The Night Market Map"),
      ws(1, 9, "comprehension"),
      ws(2, 9, "worksheet"),
      ws(3, 10, "worksheet"),
      item("worksheet", 4, "單字卡"),
    ] as Parameters<typeof foldIntoPreps>[0]);

    expect(folded.items.map((i) => `${i.kind}-${i.id}`)).toEqual([
      "prep_session-9",
      "worksheet-3",
      "worksheet-4",
    ]);
    expect(folded.made.get(9)).toEqual(["閱讀理解題", "學習單"]);
    expect(folded.made.has(10)).toBe(false);
  });

  it("prepSubtitle names the worksheets made in a 備課, and is null when there are none", () => {
    expect(prepSubtitle(["學習單", "閱讀理解題"])).toBe("做好的：學習單、閱讀理解題");
    expect(prepSubtitle(undefined)).toBeNull();
    expect(prepSubtitle([])).toBeNull();
  });
});
