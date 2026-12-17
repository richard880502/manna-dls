import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RatingBar } from "../components/prep/RatingBar";
import { mockApi, respond } from "../test/mockApi";
import { prepTurn } from "../test/fixtures/prep";
import type { PrepTurn, PrepTurnRating } from "../api/types";

const SHOWN = "/api/prep-sessions/7/turns/1/rating/shown";
const SAVE = "/api/prep-sessions/7/turns/1/rating";
const SKIP = "/api/prep-sessions/7/turns/1/rating/skip";

const rating = (over: Partial<PrepTurnRating> = {}): PrepTurnRating => ({
  score: null,
  reasons: [],
  comment: null,
  skipped: false,
  worksheet_version_no: 2,
  ...over,
});

const turn = (over: Partial<PrepTurn> = {}): PrepTurn => ({
  ...prepTurn(),
  id: 1,
  kind: "worksheet",
  rateable: true,
  ...over,
});

const LABELS = ["1 分，很不滿意", "2 分，不太滿意", "3 分，普通", "4 分，滿意", "5 分，很滿意"];

afterEach(() => {
  vi.restoreAllMocks();
});

describe("滿意度調查 (#616)", () => {
  it("shows five named radios and saves a click at once", async () => {
    const api = mockApi({
      [`POST ${SHOWN}`]: rating(),
      [`PUT ${SAVE}`]: rating({ score: 4 }),
    });
    const user = userEvent.setup();
    render(<RatingBar sessionId={7} turn={turn()} />);
    for (const label of LABELS) {
      expect(screen.getByRole("radio", { name: label })).toBeInTheDocument();
    }
    await user.click(screen.getByRole("radio", { name: "4 分，滿意" }));
    expect(api.lastBody("PUT", SAVE)).toEqual({ score: 4, reasons: [], comment: null });
    expect(screen.getByRole("status")).toHaveTextContent("已記錄，謝謝！");
  });

  it("toggles a reason after a score is chosen", async () => {
    const api = mockApi({
      [`POST ${SHOWN}`]: rating(),
      [`PUT ${SAVE}`]: rating({ score: 4, reasons: ["format"] }),
    });
    const user = userEvent.setup();
    render(<RatingBar sessionId={7} turn={turn()} />);
    await user.click(screen.getByRole("radio", { name: "4 分，滿意" }));
    await user.click(screen.getByRole("button", { name: "格式不好" }));
    expect(api.lastBody("PUT", SAVE)).toEqual({ score: 4, reasons: ["format"], comment: null });
    expect(screen.getByRole("button", { name: "格式不好" })).toHaveAttribute("aria-pressed", "true");
  });

  it("keeps the score and warns when the save fails", async () => {
    mockApi({
      [`POST ${SHOWN}`]: rating(),
      [`PUT ${SAVE}`]: respond(400, { error: "無法儲存評分。" }),
    });
    const user = userEvent.setup();
    render(<RatingBar sessionId={7} turn={turn()} />);
    await user.click(screen.getByRole("radio", { name: "4 分，滿意" }));
    expect(screen.getByRole("radio", { name: "4 分，滿意" })).toHaveAttribute("aria-checked", "true");
    expect(await screen.findByRole("alert")).toHaveTextContent("沒有存到，請再按一次。");
  });

  it("skips at once and opens the bar again", async () => {
    const api = mockApi({
      [`POST ${SHOWN}`]: rating(),
      [`PUT ${SAVE}`]: rating({ score: 4 }),
      [`POST ${SKIP}`]: rating({ skipped: true }),
    });
    const user = userEvent.setup();
    render(<RatingBar sessionId={7} turn={turn()} />);
    await user.click(screen.getByRole("radio", { name: "4 分，滿意" }));
    await user.click(screen.getByRole("button", { name: "這次不評" }));
    expect(api.callsTo("POST", SKIP)).toHaveLength(1);
    expect(screen.getByText("已略過評分。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "我要評分" }));
    expect(screen.getByRole("radio", { name: "4 分，滿意" })).toBeInTheDocument();
  });

  it("starts from a saved rating and does not ask again", async () => {
    const api = mockApi({ [`PUT ${SAVE}`]: rating({ score: 3 }) });
    render(<RatingBar sessionId={7} turn={turn({ rating: rating({ score: 3 }) })} />);
    expect(screen.getByRole("radio", { name: "3 分，普通" })).toHaveAttribute("aria-checked", "true");
    expect(api.callsTo("POST", SHOWN)).toHaveLength(0);
  });

  it("asks once when the question first appears", async () => {
    const api = mockApi({ [`POST ${SHOWN}`]: rating() });
    render(<RatingBar sessionId={7} turn={turn()} />);
    await waitFor(() => expect(api.callsTo("POST", SHOWN)).toHaveLength(1));
  });

  it("moves between the radios with the arrow keys", async () => {
    mockApi({
      [`POST ${SHOWN}`]: rating(),
      [`PUT ${SAVE}`]: rating({ score: 4 }),
    });
    const user = userEvent.setup();
    render(<RatingBar sessionId={7} turn={turn()} />);
    const four = screen.getByRole("radio", { name: "4 分，滿意" });
    await user.click(four);
    four.focus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("radio", { name: "5 分，很滿意" })).toHaveFocus();
  });
});
