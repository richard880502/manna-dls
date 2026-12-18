import type { PostLink, PostLinkKind } from "../../api/types";

/** The limits of B3 (docs/COMMUNITY.md): the server checks them again. */
export const MAX_NOTE = 2000;
export const MAX_TITLE = 80;
export const MAX_LINKS = 5;
export const MAX_IMAGES = 4;
export const MAX_LABEL = 80;
export const MAX_URL = 500;
export const MAX_IMAGE_BYTES = 5 * 1024 * 1024;
export const IMAGE_TYPES = ["image/png", "image/jpeg", "image/webp"];

/** Shown in both dialogs: free text is read by every teacher. */
export const PRIVACY_LINE = "說明、連結和圖片所有老師都看得到，請不要放學生的姓名、照片或成績。";

/** Shown next to the links and pictures of both dialogs (A2: a reminder only, nothing is checked). */
export const COPYRIGHT_LINE =
  "著作權提醒：圖片請只放你自己拍的、畫的或做的；別人的影片、文章、圖片或講義請貼連結，不要截圖或上傳。";

/** Said in the resource dialog when it is linked to a lesson: the name is read by every teacher. */
export const LESSON_NAME_LINE = "連到某一課時，其他老師會看到那一課的名稱。";

/**
 * Shown under 「名稱要怎麼顯示？」 in both dialogs: 匿名 hides the research id from the other
 * teachers, not from the PI, whose post list names the owner so that a post can be taken down.
 */
export const PI_SEES_LINE = "不論選哪一種，主持人（研究團隊）管理社群時都看得到是誰分享的。";

export const LINK_KIND_LABEL: Record<PostLinkKind, string> = { video: "影片", article: "文章", other: "其他" };
export const LINK_KINDS: ReadonlyArray<PostLinkKind> = ["video", "article", "other"];

/** An http(s) URL with a host and no user-info; anything else is never turned into a link. */
export function safeHttpUrl(raw: string): URL | null {
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return null;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  if (url.hostname === "" || url.username !== "" || url.password !== "") return null;
  return url;
}

/** The site's name for a link without a label (no 「www.」). */
export const hostOf = (raw: string): string => safeHttpUrl(raw)?.hostname.replace(/^www\./, "") ?? raw;

const VIDEO_HOSTS = ["youtube.com", "youtu.be", "vimeo.com"];

/** A first guess of the type from the host; the teacher can change it. */
export function guessLinkKind(raw: string): PostLinkKind {
  const host = hostOf(raw);
  return VIDEO_HOSTS.some((h) => host === h || host.endsWith(`.${h}`)) ? "video" : "other";
}

export const linkText = (link: PostLink): string => link.label.trim() || hostOf(link.url);

/** Why a picked file cannot be a picture of a post (null: fine). */
export function imageProblem(file: File): string | null {
  if (!IMAGE_TYPES.includes(file.type)) return "圖片只能是 PNG、JPEG 或 WebP。";
  if (file.size > MAX_IMAGE_BYTES) return "每張圖片不能超過 5 MB。";
  return null;
}

/** Build player URLs from validated IDs only. Never embed the submitted URL. */
export function videoEmbed(raw: string): { src: string; poster?: string } | null {
  const url = safeHttpUrl(raw);
  if (!url) return null;

  const hostname = url.hostname.toLowerCase();

  if (["www.youtube.com", "youtube.com", "m.youtube.com", "youtu.be", "www.youtube-nocookie.com"].includes(hostname)) {
    const videoId = hostname === "youtu.be"
      ? url.pathname.slice(1)
      : url.pathname === "/watch"
        ? url.searchParams.get("v")
        : url.pathname.match(/^\/(?:shorts|live|embed)\/([^/]+)\/?$/)?.[1];
    if (!videoId || !/^[a-zA-Z0-9_-]{11}$/.test(videoId)) return null;
    return {
      src: `https://www.youtube-nocookie.com/embed/${videoId}`,
      poster: `https://i.ytimg.com/vi/${videoId}/hqdefault.jpg`,
    };
  }

  if (hostname === "www.vimeo.com" || hostname === "vimeo.com") {
    const pathParts = url.pathname.split("/").filter(Boolean);
    const videoId = pathParts[pathParts.length - 1];
    if (!videoId || !/^\d+$/.test(videoId)) return null;
    return { src: `https://player.vimeo.com/video/${videoId}?dnt=1` };
  }

  return null;
}
