// 請 Manna 配合新課文調整 (docs/COMMUNITY.md): the banner above the sheet while Manna rewrites the
// blocks of a composed worksheet, the sheet loading again as each block is written, 停止調整,
// and the summary when it ended.
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { ComposeAdaptation, WorksheetState } from "../api/types";
import { adaptConfig } from "../components/worksheet/AdaptBanner";
import { worksheetConfig } from "../components/worksheet/useWorksheet";
import { blockReviseConfig } from "../lib/blockRevise";
import { autosaveConfig } from "../lib/useAutosave";
import {
  umbrellaRevisionProposal as proposal,
  umbrellaRevisionWorksheet as worksheet,
} from "../test/fixtures/worksheet";
import { mockWorksheetApi as mockApi } from "../test/fixtures/prep";
import { baseRoutes, renderApp, signIn } from "../test/mockApi";

const WS = "/api/worksheets/11";

beforeEach(() => {
  signIn();
  window.localStorage.removeItem("manna.adapt.dismissed.11");
  worksheetConfig.pollMs = 20;
  blockReviseConfig.pollMs = 20;
  adaptConfig.pollMs = 20;
  autosaveConfig.delayMs = 20;
});

const adaptation = (overrides: Partial<ComposeAdaptation> = {}): ComposeAdaptation => ({
  status: "running",
  finished: false,
  total: 5,
  pending: 3,
  running_block_id: "b2",
  adjusted: 2,
  failed: 0,
  failed_block_ids: [],
  skipped: 0,
  ...overrides,
});

const routes = (state: WorksheetState, extra: Record<string, unknown> = {}) => ({
  ...baseRoutes(),
  "GET /api/worksheets": [],
  [`GET ${WS}`]: state,
  [`GET ${WS}/comments`]: [],
  [`GET ${WS}/proposals`]: [],
  ...extra,
});

describe("配合新課文調整的橫幅", () => {
  it("shows how far Manna is, loads the worksheet again when a block lands, and can stop it", async () => {
    let step = 0;
    const api = mockApi(
      routes(worksheet(), {
        [`GET ${WS}/compose-adaptation`]: () =>
          step === 0 ? adaptation() : adaptation({ status: "cancelled", adjusted: 3, pending: 0, skipped: 2 }),
        [`POST ${WS}/compose-adaptation/cancel`]: () => {
          step = 1;
          return { cancelled: true };
        },
      }),
    );
    const user = userEvent.setup();
    renderApp("/worksheets/11");
    // The whole editor loads before the banner asks for the first time: allow for a busy machine.
    expect(
      await screen.findByText("Manna 正在配合新課文調整：已完成 2／5 區…", {}, { timeout: 4000 }),
    ).toBeInTheDocument();
    const loads = api.callsTo("GET", WS).length;
    await user.click(screen.getByRole("button", { name: "停止調整" }));
    await waitFor(() => expect(api.callsTo("POST", `${WS}/compose-adaptation/cancel`)).toHaveLength(1));
    // The counts changed: the worksheet and its suggestions were read again.
    await waitFor(() => expect(api.callsTo("GET", WS).length).toBeGreaterThan(loads));
    expect(await screen.findByText("已停止調整，正在等目前這一區完成…")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "停止調整" })).toBeNull();
  });

  it("when it ended says what was adjusted and which block did not succeed, and points to the version history", async () => {
    mockApi(
      routes(worksheet(), {
        [`GET ${WS}/compose-adaptation`]: adaptation({
          status: "done",
          finished: true,
          pending: 0,
          running_block_id: null,
          adjusted: 4,
          failed: 1,
          failed_block_ids: ["b2"],
        }),
        [`GET ${WS}/proposals`]: [
          proposal("failed", { origin: "compose_adapt", error: "Manna 這次沒有改動這一區。" }),
        ],
      }),
    );
    const user = userEvent.setup();
    renderApp("/worksheets/11");
    const note = await screen.findByText(/已調整 4 區/);
    expect(note.textContent).toContain("沒有成功，仍是原本的內容，可以按「改這一區」再試");
    expect(note.textContent).toContain("在版本紀錄找到合成時的版本");
    // The failed block's card says where it came from; the sheet is editable again.
    expect(await screen.findByText("配合新課文調整")).toBeInTheDocument();
    await user.click(within(note.closest("div") as HTMLElement).getByRole("button", { name: "知道了" }));
    expect(screen.queryByText(/已調整 4 區/)).toBeNull();
  });

  it("says nothing for a worksheet that was not composed to be adapted", async () => {
    mockApi(routes(worksheet(), { [`GET ${WS}/compose-adaptation`]: null }));
    renderApp("/worksheets/11");
    await screen.findByRole("region", { name: "區塊 B" });
    expect(screen.queryByText(/配合新課文調整/)).toBeNull();
  });
});
