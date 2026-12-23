import type { CommunityCard, CommunityMine, ResourceMine } from "../../api/types";

/** A shared worksheet as its tile. Each test file gives its own cover. */
export const communityCard = (overrides: Partial<CommunityCard> = {}): CommunityCard => ({
  id: 11,
  title: "雨傘架的故事",
  owner_name: "T-2026-007",
  shared_at: "2026-11-20T08:00:00Z",
  saves: 2,
  remixes: 1,
  is_mine: false,
  saved: false,
  allow_remix: true,
  output: "worksheet",
  levels: ["standard"],
  has_note: false,
  cover: null,
  ...overrides,
});

/** One of the teacher's own worksheets in 我的分享, not shared yet. */
export const communityMine = (overrides: Partial<CommunityMine> = {}): CommunityMine => ({
  id: 31,
  title: "我的學習單",
  updated_at: "2026-11-21T08:00:00Z",
  shared: false,
  shared_at: null,
  name: null,
  allow_remix: true,
  saves: 0,
  remixes: 0,
  output: "worksheet",
  levels: ["standard"],
  cover: null,
  hidden: false,
  note: "",
  links: [],
  images: [],
  ...overrides,
});

/** One of the teacher's own shared resources. */
export const myResource = (overrides: Partial<ResourceMine> = {}): ResourceMine => ({
  id: 61,
  title: "我的小技巧",
  body: "分組討論前先寫便利貼。",
  links: [],
  images: [],
  name: "anonymous",
  shared: true,
  shared_at: "2026-12-02T08:00:00Z",
  hidden: false,
  saves: 1,
  updated_at: "2026-12-02T08:00:00Z",
  ...overrides,
});
