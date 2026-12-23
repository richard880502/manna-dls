// 「關於蔓娜」 as a pop-up (#631): by itself on a browser's first visit, and again when asked for.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ABOUT_SEEN_KEY } from "../lib/storage";
import { openAccountMenu } from "../test/menus";
import { baseRoutes, config, mockApi, renderApp, respond, signIn } from "../test/mockApi";

const loginRoutes = () => ({
  "GET /api/config": config(),
  "GET /api/auth/config": { google: true, registration_open: true },
});

const GREETING =
  "In Lak'ech Ala K'in! 歡迎你來到蔓娜（Manna）世界。「Manna」 源自聖經，代表無窮資源陪你走一段教學的路；「蔓娜」象徵我們如藤蔓般連結、延伸與共生。";

const POINTS = [
  "在這裡，你可以依據 SIOP 歷程備課，並產生（差異化）學習單。",
  "在這裡，你可以記錄自己的課堂，記下「有好事」或「有問題」的瞬間。",
  "在這裡，你可以反思你的教學，想想自己哪裡很棒、哪裡可以再進步。",
  "在這裡，你可以分享、收藏、交流，見證我們怎麼成為一片星空。",
];

const dialog = () => screen.queryByRole("dialog", { name: "關於蔓娜" });
const findDialog = () => screen.findByRole("dialog", { name: "關於蔓娜" });

const CLOSERS: [string, (user: UserEvent) => Promise<void>][] = [
  ["知道了", (user) => user.click(screen.getByRole("button", { name: "知道了" }))],
  ["關閉", (user) => user.click(screen.getByRole("button", { name: "關閉" }))],
  ["Escape", (user) => user.keyboard("{Escape}")],
];

beforeEach(() => window.localStorage.removeItem(ABOUT_SEEN_KEY));

describe("the first visit", () => {
  it("opens on the login page with the whole introduction, starting at the greeting", async () => {
    mockApi(loginRoutes());
    renderApp("/login");
    const box = within(await findDialog());
    // The window opens by itself, so its focus may move a moment after it is there.
    await waitFor(() => expect(box.getByText(/In Lak'ech Ala K'in!/).closest("p")).toHaveFocus());
    expect(await findDialog()).toHaveAccessibleDescription(GREETING);
    for (const point of POINTS) expect(box.getByText(point)).toBeInTheDocument();
    expect(box.getByText("本平台由國科會研究計畫支持。")).toBeInTheDocument();
    expect(box.getByRole("link", { name: "jochi@gm.ntpu.edu.tw" })).toBeInTheDocument();
  });

  it.each(CLOSERS)("closed by %s, does not come back on the next visit", async (_name, closeIt) => {
    mockApi(loginRoutes());
    const user = userEvent.setup();
    const first = renderApp("/login");
    await findDialog();
    await closeIt(user);
    expect(dialog()).not.toBeInTheDocument();
    expect(window.localStorage.getItem(ABOUT_SEEN_KEY)).toBe("1");

    first.unmount();
    renderApp("/login");
    expect(await screen.findByRole("link", { name: "使用 Google 帳戶繼續" })).toBeInTheDocument();
    expect(dialog()).not.toBeInTheDocument();
  });

  it("does not open when the login page has an error to tell", async () => {
    mockApi(loginRoutes());
    renderApp("/login?error=disabled");
    expect(await screen.findByRole("link", { name: "使用 Google 帳戶繼續" })).toBeInTheDocument();
    expect(dialog()).not.toBeInTheDocument();
  });

  it("does not open when the session has expired", async () => {
    signIn("expired");
    mockApi({
      ...loginRoutes(),
      "GET /api/me": respond(401, { error: { code: "unauthorized", message: "請重新登入" } }),
    });
    renderApp("/");
    expect(await screen.findByText("登入已過期，請重新登入。")).toBeInTheDocument();
    expect(dialog()).not.toBeInTheDocument();
  });

  it("opens on the home page for a signed-in teacher", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/");
    expect(await findDialog()).toBeInTheDocument();
  });

  it("does not open on other pages", async () => {
    signIn();
    mockApi(baseRoutes());
    renderApp("/classes");
    expect(await screen.findByRole("heading", { name: "班級" })).toBeInTheDocument();
    expect(dialog()).not.toBeInTheDocument();
  });
});

describe("opening it again", () => {
  beforeEach(() => window.localStorage.setItem(ABOUT_SEEN_KEY, "1"));

  it("opens from the login page's button and gives focus back", async () => {
    mockApi(loginRoutes());
    const user = userEvent.setup();
    renderApp("/login");
    const button = await screen.findByRole("button", { name: "蔓娜是什麼" });
    expect(dialog()).not.toBeInTheDocument();
    await user.click(button);
    expect(await findDialog()).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "知道了" }));
    expect(dialog()).not.toBeInTheDocument();
    expect(button).toHaveFocus();
  });

  it("opens from the account menu and gives focus back to the avatar", async () => {
    signIn();
    mockApi(baseRoutes());
    const user = userEvent.setup();
    renderApp("/classes");
    const menu = await openAccountMenu(user);
    await user.click(menu.getByRole("button", { name: "關於蔓娜" }));
    expect(await findDialog()).toBeInTheDocument();
    const avatar = screen.getByRole("button", { name: /^帳號選單：/ });
    expect(avatar).toHaveAttribute("aria-expanded", "false");
    await user.keyboard("{Escape}");
    expect(dialog()).not.toBeInTheDocument();
    await waitFor(() => expect(avatar).toHaveFocus());
  });
});

// Last in the file: a mark that could not be written is remembered for as long as the module lives.
describe("with storage blocked", () => {
  it("does not open again within the same visit", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    mockApi(loginRoutes());
    const user = userEvent.setup();
    const first = renderApp("/login");
    await findDialog();
    await user.keyboard("{Escape}");
    first.unmount();
    renderApp("/login");
    expect(await screen.findByRole("link", { name: "使用 Google 帳戶繼續" })).toBeInTheDocument();
    expect(dialog()).not.toBeInTheDocument();
    vi.restoreAllMocks();
  });
});
