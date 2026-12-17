import { describe, expect, it } from "vitest";
import { routeTitle } from "../lib/routeTitle";

describe("routeTitle", () => {
  it("gives each route the generic name its page uses", () => {
    expect(routeTitle("/")).toBe("首頁");
    expect(routeTitle("/prep")).toBe("我的備課");
    expect(routeTitle("/prep/12")).toBe("備課對話");
    expect(routeTitle("/units/3/core")).toBe("單元想法");
    expect(routeTitle("/runs/5/review")).toBe("課後補寫");
    expect(routeTitle("/settings/preferences")).toBe("我的備課偏好");
    expect(routeTitle("/draft-reviews/9")).toBe("我的初稿檢核");
    expect(routeTitle("/create/comprehension")).toBe("閱讀理解題");
  });

  it("tells 課堂紀錄 from 課程反思 by ?show=", () => {
    expect(routeTitle("/record")).toBe("課堂紀錄");
    expect(routeTitle("/record", "?show=reflection")).toBe("課程反思");
  });

  it("ignores a trailing slash, and has nothing for an unknown address", () => {
    expect(routeTitle("/classes/")).toBe("班級");
    expect(routeTitle("/nowhere")).toBeNull();
    expect(routeTitle("/create/nope")).toBeNull();
    expect(routeTitle("/start/comprehension")).toBeNull();
  });
});
