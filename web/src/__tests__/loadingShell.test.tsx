// What a full load shows before the page is there: the tab's name, the same skeleton the pages use,
// and the sidebar counts remembered from the last visit (#597).
import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { NAV_COUNTS_PREFIX, writeJson } from "../lib/storage";
import { baseRoutes, homeData, mockApi, preferences, renderApp, signIn } from "../test/mockApi";

describe("while her preferences load", () => {
  it("names the tab after the page and shows the skeleton, then the page takes over", async () => {
    signIn();
    let release: (value: unknown) => void = () => {};
    mockApi({
      ...baseRoutes(),
      "GET /api/me/preferences": () => new Promise((resolve) => (release = resolve)),
      "GET /api/runs": [],
    });
    renderApp("/record");
    await waitFor(() => expect(document.title).toBe("課堂紀錄｜Manna DLS"));
    expect(screen.queryByText("正在載入你的備課偏好…")).not.toBeInTheDocument();
    expect(within(document.getElementById("main-content") as HTMLElement).getByText("載入中…")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "課堂紀錄", level: 1 })).not.toBeInTheDocument();

    release(preferences());
    await screen.findByRole("heading", { name: "課堂紀錄", level: 1 });
    await waitFor(() => expect(document.title).toBe("課堂紀錄｜Manna DLS"));
  });
});

describe("the sidebar counts", () => {
  const prepLink = () => within(document.getElementById("shell-sidebar") as HTMLElement).getByRole("link", { name: /我的備課/ });

  it("show the counts remembered for this teacher while /api/home is still loading", async () => {
    signIn();
    writeJson(`${NAV_COUNTS_PREFIX}1`, { prep_count: 7, run_count: 2, reflections_pending: 1 }, "session");
    mockApi({ ...baseRoutes(), "GET /api/home": () => new Promise(() => {}) });
    renderApp("/prep");
    await screen.findByRole("heading", { name: "我的備課", level: 1 });
    await waitFor(() => expect(prepLink()).toHaveTextContent("7"));
  });

  it("never show another teacher's remembered counts", async () => {
    signIn();
    writeJson(`${NAV_COUNTS_PREFIX}2`, { prep_count: 7, run_count: 2, reflections_pending: 1 }, "session");
    mockApi({ ...baseRoutes(), "GET /api/home": () => new Promise(() => {}) });
    renderApp("/prep");
    await screen.findByRole("heading", { name: "我的備課", level: 1 });
    expect(prepLink()).not.toHaveTextContent("7");
  });

  it("are remembered once fresh counts arrive", async () => {
    signIn();
    mockApi({ ...baseRoutes(), "GET /api/home": homeData({ nav: { prep_count: 4, run_count: 0, reflections_pending: 0 } }) });
    renderApp("/prep");
    await waitFor(() => expect(prepLink()).toHaveTextContent("4"));
    await waitFor(() => expect(window.sessionStorage.getItem(`${NAV_COUNTS_PREFIX}1`)).toContain('"prep_count":4'));
  });
});
