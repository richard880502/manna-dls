import type { CommunityCard, CommunityMine, MyCard, ResourceCard, ResourceMine, WsSheet } from "../../api/types";
import { wsSheet } from "./worksheet";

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

/** Another teacher's shared resource as its tile. */
export const communityResource = (overrides: Partial<ResourceCard> = {}): ResourceCard => ({
  id: 51,
  title: "光合作用影片",
  owner_name: "一位老師",
  shared_at: "2026-12-01T08:00:00Z",
  saves: 4,
  is_mine: false,
  saved: false,
  excerpt: "上課前放三分鐘。",
  links: [],
  images: [],
  ...overrides,
});

/** The first page of a community list that holds all of `items`. */
export const communityPage = <T>(items: T[]) => ({ items, total: items.length, limit: 24, offset: 0 });

/** The student sheet of a shared worksheet: one block with one question. */
export const oneBlockSheet = (title = "The Umbrella Stand"): WsSheet =>
  wsSheet("student", {
    title,
    blocks: [
      {
        id: "b1",
        kind: "activity",
        label: "A",
        title: "Paragraph 1: Find",
        instructions: "Read paragraph 1.",
        steps: [],
        steps_lead: "",
        vocabulary: [],
        supports: [],
        items: [{ id: "i-1", no: 1, answer_format: "簡答題", prompt: "Who put the stand outside?", options: [], lines: 2 }],
      },
    ],
  });

/** 我的名片 with nothing turned on. */
export const myCard = (overrides: Partial<MyCard> = {}): MyCard => ({
  research_id: "T-2026-001",
  public_name: null,
  card_key: "c1",
  avatar: null,
  intro: "",
  show_intro: false,
  stage: "",
  show_stage: false,
  subject: "",
  show_subject: false,
  show_years: false,
  years: null,
  tags: [],
  hidden: false,
  text_shown: true,
  ...overrides,
});
