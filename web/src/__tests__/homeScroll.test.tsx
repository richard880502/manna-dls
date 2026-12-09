// Covers issue #335: with the chat window at the bottom of the home page, it scrolls its current
// question into view after the shell's window.scrollTo({ top: 0 }) — focused when she asked for it
// (＋新增備課, 回上一步), not when she comes back to it (Back) — and a plain visit stays at the top.
// The bug only shows when she comes from another page: the shell's effect then runs in the same
// commit as the chat window's, after it. So each test arrives from 我的備課偏好.

import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { emptyHomeDraft, saveHomeDraft } from "../lib/longMaterial";
import { baseRoutes, mockApi, renderApp, signIn } from "../test/mockApi";

const calls: string[] = [];

/** A page other than the home page, fully drawn, to arrive from. */
const OTHER = "/preferences";

/** 學生什麼時候做？ answered on pasted text: the window opens on its last card, 可以開始了. */
const draft = {
  ...emptyHomeDraft(),
  clicked: { tool: "worksheet" as const },
  choice: { way: "paste" as const, picked: null, title: "Bees", text: "Bees help plants grow." },
  modeDone: true,
};

/** Opens another page first, then goes home the way the app does; the calls before are dropped. */
async function arriveHome(to: Parameters<ReturnType<typeof renderApp>["router"]["navigate"]>[0], state?: unknown) {
  const { router } = renderApp(OTHER);
  await screen.findByRole("heading", { level: 1 });
  calls.length = 0;
  await act(() => router.navigate(to as string, state === undefined ? undefined : { state }));
  return router;
}

beforeEach(() => {
  calls.length = 0;
  signIn();
  window.scrollTo = vi.fn(() => {
    calls.push("top");
  }) as unknown as typeof window.scrollTo;
  Element.prototype.scrollIntoView = vi.fn(function (this: Element) {
    calls.push(`into:${this.textContent ?? ""}`);
  });
});

afterEach(() => {
  // jsdom has no scrollIntoView of its own: take ours away again.
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
});

describe("home: the chat window is brought into view after the shell scrolls to the top (#335)", () => {
  it("＋新增備課 with a tool: the question is focused and scrolled to", async () => {
    mockApi(baseRoutes());
    await arriveHome("/", { startTool: "mimic" });

    const heading = await screen.findByRole("heading", {
      name: "要照哪一份學習單的樣式？",
      level: 2,
    });

    await waitFor(() =>
      expect(calls.at(-1)).toBe("into:要照哪一份學習單的樣式？"),
    );
    expect(calls.indexOf("top")).toBeLessThan(
      calls.lastIndexOf("into:要照哪一份學習單的樣式？"),
    );
    expect(heading).toHaveFocus();
  });

  it("回上一步 with a draft: the last card is focused and scrolled to", async () => {
    mockApi(baseRoutes());
    await arriveHome("/", { restore: draft });

    const heading = await screen.findByRole("heading", {
      name: "可以開始了",
      level: 2,
    });

    await waitFor(() => expect(calls.at(-1)).toBe("into:可以開始了"));
    expect(calls.indexOf("top")).toBeLessThan(
      calls.lastIndexOf("into:可以開始了"),
    );
    expect(heading).toHaveFocus();
  });

  it("Back to an entry left mid-conversation scrolls to it without taking the focus", async () => {
    // The home entry she left with the conversation half answered, then another page, then Back.
    saveHomeDraft("k-kept", draft);
    mockApi(baseRoutes());
    const { router } = renderApp({ pathname: "/", key: "k-kept" });
    await screen.findByRole("heading", { name: "可以開始了", level: 2 });
    await act(() => router.navigate(OTHER));
    await screen.findByRole("heading", { level: 1 });
    calls.length = 0;
    await act(() => router.navigate(-1));

    const heading = await screen.findByRole("heading", {
      name: "可以開始了",
      level: 2,
    });

    await waitFor(() => expect(calls.at(-1)).toBe("into:可以開始了"));
    expect(calls.indexOf("top")).toBeLessThan(
      calls.lastIndexOf("into:可以開始了"),
    );
    expect(heading).not.toHaveFocus();
    expect(document.activeElement).toBe(document.body);
  });

  it("a plain visit stays at the top", async () => {
    mockApi(baseRoutes());
    await arriveHome("/");

    await screen.findByRole("heading", {
      name: "今天想準備什麼？",
      level: 2,
    });

    // Let an animation frame pass to confirm no deferred scrollIntoView fires.
    await new Promise((r) => setTimeout(r, 50));

    expect(calls).toContain("top");
    expect(calls.some((c) => c.startsWith("into:"))).toBe(false);
    expect(document.activeElement).toBe(document.body);
  });
});
