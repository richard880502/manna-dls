import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SearchPalette } from "../components/shell/SearchPalette";
import { searchConfig } from "../lib/globalSearch";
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
});
