import { describe, expect, it } from "vitest";
import type { Entry, Teacher, Worksheet } from "../research/client";
import {
  DEFAULT_SORT,
  consentText,
  dateTimeOf,
  dayLabel,
  dayOf,
  downloadRefusal,
  duration,
  experienceFull,
  experienceShort,
  kindCounts,
  nextSort,
  placeSearch,
  readPlace,
  teacherMatches,
  timeOf,
  timelineDays,
  timelineSpan,
  worksheetRows,
  type Place,
} from "../research/dashboardModel";

const sheet = (id: number, title: string, created: string, versions = 1, models = 0, estimated = 0): Worksheet => ({
  id,
  title,
  entry: "prep",
  prep_entry: null,
  has_template: false,
  created_at: created,
  deleted_at: null,
  version_count: versions,
  model_count: models,
  estimated_model_count: estimated,
});

const entry = (kind: string, id: number, at: string, label = "x"): Entry => ({
  kind,
  event_id: id,
  created_at: at,
  label,
  estimated: false,
});

const teacher = (extra: Partial<Teacher> = {}): Teacher => ({
  id: 1,
  research_id: "T-2026-001",
  school_track: "general",
  worksheet_count: 0,
  ...extra,
});

describe("readPlace", () => {
  it("defaults to the overview for an empty address", () => {
    expect(readPlace("")).toEqual({ teacher: null, worksheet: null, view: "list", section: "worksheets" });
  });

  it("reads a teacher's worksheet in the graph view", () => {
    expect(readPlace("?teacher=7&worksheet=21&view=graph")).toEqual({
      teacher: 7,
      worksheet: 21,
      view: "graph",
      section: "worksheets",
    });
  });

  it("reads the core section only on a teacher's own page", () => {
    expect(readPlace("?teacher=7&section=core").section).toBe("core");
    expect(readPlace("?teacher=7&worksheet=3&section=core").section).toBe("worksheets");
    expect(readPlace("?section=core").section).toBe("worksheets");
  });

  it.each(["?teacher=abc", "?teacher=0", "?teacher=-3", "?teacher=1.5", "?teacher=99999999999999999999"])(
    "ignores malformed ids in %s", (search) => {
      expect(readPlace(search).teacher).toBeNull();
    },
  );

  it("falls back to the list view for an unknown view", () => {
    expect(readPlace("?view=table").view).toBe("list");
  });
});

describe("placeSearch", () => {
  it("writes nothing for the overview", () => {
    expect(placeSearch({ teacher: null, worksheet: null, view: "list", section: "worksheets" })).toBe("");
  });

  it("writes only what differs from the default", () => {
    expect(placeSearch({ teacher: 7, worksheet: null, view: "list", section: "worksheets" })).toBe("?teacher=7");
    expect(placeSearch({ teacher: 7, worksheet: 21, view: "graph", section: "worksheets" })).toBe(
      "?teacher=7&worksheet=21&view=graph",
    );
    expect(placeSearch({ teacher: 7, worksheet: null, view: "list", section: "core" })).toBe("?teacher=7&section=core");
  });

  it("leaves the section out when a worksheet is named", () => {
    expect(placeSearch({ teacher: 7, worksheet: 21, view: "list", section: "core" })).toBe("?teacher=7&worksheet=21");
  });

  it("round trips the places it writes", () => {
    const places: Place[] = [
      { teacher: 7, worksheet: null, view: "list", section: "worksheets" },
      { teacher: 7, worksheet: 21, view: "graph", section: "worksheets" },
      { teacher: 7, worksheet: null, view: "list", section: "core" },
    ];
    for (const place of places) {
      expect(readPlace(placeSearch(place))).toEqual(place);
    }
    const coreOnWorksheet: Place = { teacher: 7, worksheet: 21, view: "list", section: "core" };
    expect(readPlace(placeSearch(coreOnWorksheet))).toEqual({ ...coreOnWorksheet, section: "worksheets" });
  });
});

it.each([
  [{ experience_years: 11 }, "年資 11 年"],
  [{ experience_years: 0 }, "年資 0 年"],
  [{ experience_legacy: "6-10" }, "年資未補填"],
  [{}, "年資未填"],
] as const)("experienceShort for %j", (extra, expected) => {
  expect(experienceShort(teacher(extra))).toBe(expected);
});

it.each([
  [{ consent: "agreed", consent_version: 2, consent_at: "2026-12-27T16:30:00Z" }, "同意（第 2 版，2026/12/28）"],
  [{ consent: "declined", consent_version: 1, consent_at: "2026-12-01T02:00:00Z" }, "不同意（第 1 版，2026/12/01）"],
  [{ consent: "pending", consent_version: null, consent_at: null }, "還沒回答"],
  [{}, null],
] as const)("consentText for %j", (extra, expected) => {
  expect(consentText(teacher(extra))).toBe(expected);
});

it.each([
  [undefined, undefined, null],
  [true, "pending", null],
  [false, "pending", "這位老師還沒有回答是否同意研究使用，所以不能下載。"],
  [false, "declined", "這位老師沒有同意把資料用於研究，所以不能下載。"],
  [false, undefined, "這位老師沒有同意研究使用，或還沒有回答，所以不能下載。"],
] as const)("downloadRefusal for exportable %s and consent %s", (exportable, consent, expected) => {
  expect(downloadRefusal(exportable, consent)).toBe(expected);
});

describe("experienceFull", () => {
  it("writes the export's years with a break", () => {
    expect(
      experienceFull(
        teacher({
          teaching_start_year: 104,
          teaching_break_years: 1,
          experience_years: 11,
          exp_talis: "6+",
          exp_vitae: "8-15",
          exp_10yr: "10 年以上",
        }),
      ),
    ).toBe("104 學年度起，離開 1 年 · 年資 11 年 · TALIS 6+ · VITAE 8-15 · 10 年以上");
  });

  it("leaves the break out when there was none", () => {
    expect(
      experienceFull(
        teacher({
          teaching_start_year: 104,
          teaching_break_years: 0,
          experience_years: 11,
          exp_talis: "6+",
          exp_vitae: "8-15",
          exp_10yr: "10 年以上",
        }),
      ),
    ).toBe("104 學年度起 · 年資 11 年 · TALIS 6+ · VITAE 8-15 · 10 年以上");
  });

  it("keeps a legacy answer's range", () => {
    expect(experienceFull(teacher({ experience_legacy: "6-10" }))).toBe("年資未補填（舊答案 6-10 年）");
  });

  it("marks a missing answer as not filled", () => {
    expect(experienceFull(teacher())).toBe("年資未填");
  });
});

it.each([
  ["t-2026-001", true],
  ["  001 ", true],
  ["002", false],
  ["", true],
] as const)("teacherMatches for %j", (query, expected) => {
  expect(teacherMatches(teacher(), query)).toBe(expected);
});

it.each([
  [DEFAULT_SORT, "created", false],
  [DEFAULT_SORT, "title", false],
  [DEFAULT_SORT, "versions", true],
  [{ key: "title", descending: false }, "title", true],
] as const)("nextSort from %j to %s", (current, key, descending) => {
  expect(nextSort(current, key)).toEqual({ key, descending });
});

describe("worksheetRows", () => {
  const list = [
    sheet(1, "Water cycle", "2026-10-01T01:00:00Z", 3, 2, 0),
    sheet(2, "apple", "2026-10-03T01:00:00Z", 1, 5, 1),
    sheet(3, "Bananas", "2026-10-02T01:00:00Z", 3, 0, 0),
  ];
  const ids = (rows: Worksheet[]): number[] => rows.map((row) => row.id);

  it.each([
    ["", DEFAULT_SORT, [2, 3, 1]],
    ["", { key: "created", descending: false }, [1, 3, 2]],
    ["", { key: "title", descending: false }, [2, 3, 1]],
    ["", { key: "versions", descending: true }, [3, 1, 2]],
    ["", { key: "models", descending: true }, [2, 1, 3]],
    ["  CYCLE ", DEFAULT_SORT, [1]],
    ["zzz", DEFAULT_SORT, []],
  ] as const)("filters by %j and sorts by %j", (query, sort, expected) => {
    expect(ids(worksheetRows(list, query, sort))).toEqual(expected);
  });

  it("does not change the input array", () => {
    const before = ids(list);
    worksheetRows(list, "  CYCLE ", DEFAULT_SORT);
    worksheetRows(list, "", { key: "models", descending: true });
    expect(ids(list)).toEqual(before);
  });
});

describe("dates in Taipei time", () => {
  it("crosses to the next day at midnight", () => {
    expect(dayOf("2026-09-30T16:30:00Z")).toBe("2026-10-01");
    expect(dayLabel("2026-09-30T16:30:00Z")).toBe("2026-10-01（週四）");
    expect(timeOf("2026-09-30T16:30:00Z")).toBe("00:30:00");
    expect(dateTimeOf("2026-09-30T16:30:00Z")).toBe("2026-10-01 00:30");
  });

  it("stays on the same day before midnight", () => {
    expect(dayOf("2026-10-01T15:59:59Z")).toBe("2026-10-01");
    expect(timeOf("2026-10-01T15:59:59Z")).toBe("23:59:59");
  });
});

describe("duration", () => {
  it("words a length of time", () => {
    expect(duration(0)).toBe("0 秒");
    expect(duration(44_600)).toBe("45 秒");
    expect(duration(59_400)).toBe("59 秒");
    expect(duration(60_000)).toBe("1 分");
    expect(duration(7 * 60_000)).toBe("7 分");
    expect(duration(3_600_000)).toBe("1 小時");
    expect(duration(3_600_000 + 5 * 60_000)).toBe("1 小時 5 分");
    expect(duration(24 * 3_600_000)).toBe("1 天");
    expect(duration(3 * 24 * 3_600_000 + 4 * 3_600_000)).toBe("3 天 4 小時");
  });

  it("clamps a negative length to zero", () => {
    expect(duration(-1000)).toBe("0 秒");
  });
});

describe("timelineDays", () => {
  it("groups nothing", () => {
    expect(timelineDays([])).toEqual([]);
  });

  it("orders the entries and groups them by Taipei day", () => {
    const e0 = entry("operation", 0, "2026-10-01T01:00:00Z");
    const e1 = entry("model", 1, "2026-10-01T01:07:00Z");
    const e2 = entry("version", 2, "2026-10-02T02:00:00Z");
    const days = timelineDays([e1, e0, e2]);
    expect(days).toHaveLength(2);
    expect(days[0]).toEqual({
      day: "2026-10-01",
      label: "2026-10-01（週四）",
      rows: [
        { entry: e0, gap: null },
        { entry: e1, gap: 420_000 },
      ],
    });
    expect(days[1]?.rows.map((row) => row.entry.event_id)).toEqual([2]);
    expect(days[1]?.rows[0]?.gap).toBe(Date.parse(e2.created_at) - Date.parse(e1.created_at));
  });

  it("does not reorder the input array", () => {
    const input = [
      entry("model", 1, "2026-10-01T01:07:00Z"),
      entry("operation", 0, "2026-10-01T01:00:00Z"),
      entry("version", 2, "2026-10-02T02:00:00Z"),
    ];
    timelineDays(input);
    expect(input.map((item) => item.event_id)).toEqual([1, 0, 2]);
  });
});

describe("kindCounts", () => {
  it("counts each kind in the order it first appears", () => {
    expect(
      kindCounts([
        entry("model", 1, "2026-10-01T01:00:00Z"),
        entry("operation", 2, "2026-10-01T02:00:00Z"),
        entry("model", 3, "2026-10-01T03:00:00Z"),
        entry("version", 4, "2026-10-01T04:00:00Z"),
        entry("model", 5, "2026-10-01T05:00:00Z"),
      ]),
    ).toEqual([
      ["model", 3],
      ["operation", 1],
      ["version", 1],
    ]);
  });
});

describe("timelineSpan", () => {
  it("is zero for fewer than two entries", () => {
    expect(timelineSpan([])).toBe(0);
    expect(timelineSpan([entry("model", 1, "2026-10-01T01:00:00Z")])).toBe(0);
  });

  it("measures from the first entry to the last, in any order", () => {
    const early = entry("operation", 0, "2026-10-01T01:00:00Z");
    const late = entry("model", 1, "2026-10-01T03:30:00Z");
    expect(timelineSpan([early, late])).toBe(9_000_000);
    expect(timelineSpan([late, early])).toBe(9_000_000);
  });
});
