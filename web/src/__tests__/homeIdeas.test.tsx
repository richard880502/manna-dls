// 單元想法 on the home page: the three units worked on last with how far each has got, the way
// straight to their eight questions, and what is said when there are more units or none.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { baseRoutes, mockApi, renderApp, respond, signIn, unitWith } from "../test/mockApi";

beforeEach(() => signIn());

const section = async () => within(await screen.findByRole("region", { name: /單元想法/ }));

const units = [
  unitWith({ id: 1, title: "倒裝句單元", core_filled: 3, last_activity_at: "2026-11-12T08:00:00Z" }),
  unitWith({ id: 2, title: "假設語氣", core_filled: 0, last_activity_at: "2026-11-20T08:00:00Z" }),
  unitWith({ id: 3, title: "很久沒動的單元", core_filled: 1, last_activity_at: "2026-11-01T08:00:00Z" }),
  // A fraction of a second later than 假設語氣: times are compared as times, not as text.
  unitWith({ id: 4, title: "關係子句", core_filled: 8, last_activity_at: "2026-11-20T08:00:00.500Z" }),
];

describe("單元想法 on the home page", () => {
  it("lists the three units worked on last with their progress and the way to write", async () => {
    const api = mockApi({ ...baseRoutes(), "GET /api/units": units });
    renderApp("/");
    const ideas = await section();
    const rows = within(await ideas.findByRole("list", { name: "最近的單元" })).getAllByRole("listitem");
    expect(rows.map((row) => within(row).getByRole("heading", { level: 3 }).textContent)).toEqual([
      "關係子句",
      "假設語氣",
      "倒裝句單元",
    ]);
    expect(rows[0]).toHaveTextContent("寫了 8/8 題");
    expect(rows[1]).toHaveTextContent("還沒寫");
    expect(rows[2]).toHaveTextContent("寫了 3/8 題");
    expect(ideas.getByRole("link", { name: "開始寫「假設語氣」的單元想法" })).toHaveAttribute("href", "/units/2/core");
    expect(ideas.getByRole("link", { name: "繼續寫「倒裝句單元」的單元想法" })).toHaveAttribute("href", "/units/1/core");
    expect(ideas.getByRole("link", { name: "全部單元" })).toHaveAttribute("href", "/units");
    // Reading a unit's CoRe would create its first version: the home page never does.
    expect(api.calls.filter((c) => c.path.endsWith("/core"))).toEqual([]);
  });

  it("sits between the quick box and the recent prep", async () => {
    mockApi({
      ...baseRoutes(),
      "GET /api/prep-sessions": {
        sessions: [{ id: 5, title: "L3 備課", first_request: "", last_kind: null, updated_at: "2026-11-20T08:00:00Z" }],
      },
    });
    renderApp("/");
    // Read aloud as two words.
    const ideas = await screen.findByRole("region", { name: "單元想法 CoRe" });
    const box = screen.getByRole("region", { name: "快速開始" });
    const recent = await screen.findByRole("region", { name: "最近的備課" });
    expect(box.compareDocumentPosition(ideas) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(ideas.compareDocumentPosition(recent) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("offers no 全部單元 when every unit is already listed", async () => {
    mockApi({ ...baseRoutes(), "GET /api/units": units.slice(0, 3) });
    renderApp("/");
    const ideas = await section();
    await ideas.findByRole("list", { name: "最近的單元" });
    expect(ideas.queryByRole("link", { name: "全部單元" })).not.toBeInTheDocument();
  });

  it("without a unit, says so and links to where one is made", async () => {
    mockApi({ ...baseRoutes(), "GET /api/units": [] });
    renderApp("/");
    const ideas = await section();
    expect(await ideas.findByText(/還沒有單元。/)).toBeInTheDocument();
    expect(ideas.getByRole("link", { name: "到備課庫新增單元" })).toHaveAttribute("href", "/units");
    expect(ideas.queryByRole("list")).not.toBeInTheDocument();
  });

  it("can try again when the units do not load", async () => {
    let fail = true;
    mockApi({
      ...baseRoutes(),
      "GET /api/units": () => (fail ? respond(500, { error: { code: "internal", message: "壞了" } }) : units),
    });
    const user = userEvent.setup();
    renderApp("/");
    const ideas = await section();
    expect(await ideas.findByText(/單元沒有讀到。/)).toBeInTheDocument();
    fail = false;
    await user.click(ideas.getByRole("button", { name: "再試一次" }));
    await waitFor(() => expect(ideas.getByRole("list", { name: "最近的單元" })).toBeInTheDocument());
  });
});
