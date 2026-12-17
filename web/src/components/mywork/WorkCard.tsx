import { useBlobUrl } from "../../lib/useBlobUrl";
import { useNearScreen } from "../../lib/useNearScreen";
import { useId, useRef, type ReactNode } from "react";
import { Link } from "react-router";
import { api } from "../../api/client";

/** What a card needs to draw itself (the page turns a session or a worksheet into this). */
export interface WorkCardData {
  title: string;
  href: string;
  /** The type tag (「學習單」「課堂活動」…): said above the title, where the eye lands first. */
  tag: string | null;
  /** Not done yet (a 逐步設計 lesson with an empty step, a worksheet not yet made): 「草稿」 beside the tag. */
  draft: boolean;
  /** What tells this work from another with the same title: its material or topic, its class. */
  detail: string;
  /** When it was last worked on. */
  when: string;
  /** The worksheet whose first page is the preview; null: a text preview. */
  worksheet: { id: number; version_no: number } | null;
  /** The text preview: a plan's first lines, a question and its answer, the request. */
  text: string | null;
  /**
   * The text says where the work stands (a 逐步設計 lesson's steps), said nowhere else on the card:
   * it is part of the link's description, not decoration.
   */
  textIsStatus?: boolean;
}

/** 草稿: work not done yet. Not 初稿, which is the draft a teacher brings to 初稿檢核. */
export const DRAFT_TAG = "草稿";

/** 「草稿」 beside a type tag: a dashed edge and the word, no colour of its own. */
export function DraftMark({ id }: { id?: string }) {
  return (
    <span className="mywork-tag is-draft" id={id}>
      {DRAFT_TAG}
    </span>
  );
}

/** A card this far below the screen already asks for its picture. */
const NEAR_SCREEN = "400px";

/** The preview picture's size (docs/API.md): the box shows its top, the box never changes size. */
const THUMB_WIDTH = 480;
const THUMB_HEIGHT = 679;

/**
 * A worksheet's first page as an object URL, asked for once the box comes near the screen (at
 * once where IntersectionObserver is missing) and once per version: a 409 (still being made) or
 * a failure is not retried, the card shows its text instead.
 */
function useThumbnail(worksheet: WorkCardData["worksheet"]) {
  const ref = useRef<HTMLDivElement>(null);
  const id = worksheet?.id ?? null;
  const near = useNearScreen(ref, NEAR_SCREEN, id !== null);
  const key = near && id !== null ? `${id}:${worksheet?.version_no ?? null}` : null;
  const result = useBlobUrl(key, () => api.worksheetThumbnail(id!));
  return { ref, ...result };
}

/**
 * The window onto the work: the top of its first page, or its first lines when there is no
 * page (or the page could not be had). Decoration: the title says what the card is.
 */
function Preview({ data, ids }: { data: WorkCardData; ids: string }) {
  const { ref, url, failed, fail } = useThumbnail(data.worksheet);
  const picture = data.worksheet !== null && !failed;
  let art: ReactNode;
  if (picture && url) {
    art = (
      <img
        src={url}
        alt={`${data.title} 學生版第一頁`}
        width={THUMB_WIDTH}
        height={THUMB_HEIGHT}
        loading="lazy"
        decoding="async"
        onError={fail}
      />
    );
  } else if (picture) {
    art = <span className="work-thumb-wait skeleton-pulse" aria-hidden="true" />;
  } else {
    art = (
      <p className="work-excerpt sheet-excerpt" id={`${ids}-text`} aria-hidden="true">
        {data.text || data.title}
      </p>
    );
  }
  return (
    <div className={`work-thumb${picture ? " is-page" : " is-text"}`} ref={ref}>
      {art}
    </div>
  );
}

/**
 * One piece of work: the whole card is one link to it. The link's name is the title alone (the
 * picture and the text preview are decoration; the type, the detail and the date are its
 * description). Top to bottom: the preview, the type, the title, what tells it from another
 * of the same name, the date. Work not done yet says 「草稿」 beside its type. A button of its own,
 * such as 刪除, goes in `tools`: outside the link, always visible.
 */
export function WorkCard({ data, tools }: { data: WorkCardData; tools?: ReactNode }) {
  const ids = useId();
  return (
    <li className="work-card">
      <Link
        className="work-card-link"
        to={data.href}
        aria-labelledby={`${ids}-title`}
        aria-describedby={[
          data.tag && `${ids}-tag`,
          data.draft && `${ids}-draft`,
          // The status text is aria-hidden as decoration is, but a description may still name it.
          data.textIsStatus && data.text && data.worksheet === null && `${ids}-text`,
          data.detail && `${ids}-detail`,
          `${ids}-when`,
        ]
          .filter(Boolean)
          .join(" ")}
      >
        <Preview data={data} ids={ids} />
        <div className="work-card-body">
          {(data.tag || data.draft) && (
            <span className="work-card-tags">
              {data.tag && (
                <span className="mywork-tag work-thumb-tag" id={`${ids}-tag`}>
                  {data.tag}
                </span>
              )}
              {data.draft && <DraftMark id={`${ids}-draft`} />}
            </span>
          )}
          <h3 className="work-card-title clamp-2" id={`${ids}-title`} title={data.title}>
            {data.title}
          </h3>
          {data.detail && (
            <span className="work-card-detail clamp-2" id={`${ids}-detail`}>
              {data.detail}
            </span>
          )}
          <span className="work-card-when" id={`${ids}-when`}>
            {data.when}
          </span>
        </div>
      </Link>
      {tools && <div className="work-card-tools">{tools}</div>}
    </li>
  );
}

/** What a card looks like while the list is on its way: the same box, so nothing moves when it lands. */
export function WorkCardSkeleton() {
  return (
    <li className="work-card is-skeleton">
      <div className="work-card-link">
        <div className="work-thumb">
          <span className="work-thumb-wait skeleton-pulse" />
        </div>
        <div className="work-card-body">
          {/* Where the type will be, so the title does not move down when the list lands. */}
          <span className="skeleton-line is-short" />
          <span className="skeleton-line is-title" />
          <span className="skeleton-line" />
        </div>
      </div>
    </li>
  );
}
