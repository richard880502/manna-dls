import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { AboutMe } from "../components/shell/AboutMe";
import { mockApi, respond, type MockCall } from "../test/mockApi";

function tagsApi(initial: string[]) {
  let tags = initial.map((label, i) => ({ id: i + 1, label }));
  let next = initial.length + 1;
  return mockApi({
    "GET /api/me/tags": () => ({ tags }),
    "PUT /api/me/tags": (call: MockCall) => {
      const labels = (call.body as { tags: string[] }).tags;
      tags = labels.map((label) => tags.find((t) => t.label === label) ?? { id: next++, label });
      return { tags };
    },
  });
}

describe("AboutMe", () => {
  it("shows the tags as chips and adds one with Enter", async () => {
    const user = userEvent.setup();
    const api = tagsApi(["高二英文"]);
    render(
      <MemoryRouter>
        <AboutMe />
      </MemoryRouter>,
    );
    expect(await screen.findByText("# 高二英文")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "新增標籤" }));
    await user.type(screen.getByRole("textbox", { name: "新標籤" }), "  學測作文 {Enter}");
    expect(await screen.findByText("# 學測作文")).toBeInTheDocument();
    expect(api.lastBody("PUT", "/api/me/tags")).toEqual({ tags: ["高二英文", "學測作文"] });
    expect(screen.queryByRole("textbox", { name: "新標籤" })).not.toBeInTheDocument();
  });

  it("disables ＋ with a hint at four tags and re-enables it after a removal", async () => {
    const user = userEvent.setup();
    const api = tagsApi(["甲", "乙", "丙", "丁"]);
    render(
      <MemoryRouter>
        <AboutMe />
      </MemoryRouter>,
    );
    await screen.findByText("# 丁");
    const add = screen.getByRole("button", { name: "新增標籤" });
    expect(add).toBeDisabled();
    expect(screen.getByText(/最多 4 個/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "移除標籤「乙」" }));
    await waitFor(() => expect(screen.queryByText("# 乙")).not.toBeInTheDocument());
    expect(api.lastBody("PUT", "/api/me/tags")).toEqual({ tags: ["甲", "丙", "丁"] });
    expect(screen.getByRole("button", { name: "新增標籤" })).toBeEnabled();
  });

  it("removes a chip from the keyboard and cancels adding with Escape", async () => {
    const user = userEvent.setup();
    tagsApi(["甲", "乙"]);
    render(
      <MemoryRouter>
        <AboutMe />
      </MemoryRouter>,
    );
    await screen.findByText("# 甲");
    await user.tab(); // 關於我 toggle
    await user.tab(); // ＋
    await user.tab(); // × of 甲
    expect(screen.getByRole("button", { name: "移除標籤「甲」" })).toHaveFocus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByText("# 甲")).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "新增標籤" }));
    await user.type(screen.getByRole("textbox", { name: "新標籤" }), "x{Escape}");
    expect(screen.queryByRole("textbox", { name: "新標籤" })).not.toBeInTheDocument();
    expect(screen.queryByText("# x")).not.toBeInTheDocument();
  });

  it("keeps ＋ disabled and offers 重試 when the tags cannot be loaded", async () => {
    const user = userEvent.setup();
    mockApi({
      "GET /api/me/tags": () =>
        respond(500, { error: { code: "internal_error", message: "無法載入標籤。" } }),
    });
    render(
      <MemoryRouter>
        <AboutMe />
      </MemoryRouter>,
    );
    expect(await screen.findByRole("alert")).toHaveTextContent("無法載入標籤。");
    expect(screen.getByRole("button", { name: "新增標籤" })).toBeDisabled();
    const retry = screen.getByRole("button", { name: "重試" });
    expect(retry).toBeInTheDocument();
    await user.click(retry);
    expect(await screen.findByRole("alert")).toHaveTextContent("無法載入標籤。");
  });

  it("shows the server's message when saving fails, and folds", async () => {
    const user = userEvent.setup();
    mockApi({
      "GET /api/me/tags": { tags: [] },
      "PUT /api/me/tags": () => respond(400, { error: { code: "bad_request", message: "標籤最多 12 個字。" } }),
    });
    render(
      <MemoryRouter>
        <AboutMe />
      </MemoryRouter>,
    );
    await screen.findByText(/按 ＋/);
    await user.click(screen.getByRole("button", { name: "新增標籤" }));
    await user.type(screen.getByRole("textbox", { name: "新標籤" }), "好{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("標籤最多 12 個字。");

    const toggle = screen.getByRole("button", { name: "我的關鍵字" });
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
  });
});
