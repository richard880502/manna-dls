import { Fragment, useState, type ReactNode } from "react";
import { api } from "../../api/client";
import type { PostImage, PostLink } from "../../api/types";
import { useBlobUrl } from "../../lib/useBlobUrl";
import { LINK_KIND_LABEL, linkText, safeHttpUrl, videoEmbed } from "./post";

/** An outside link: a new tab, and nothing handed to the other site. Only http(s) ever gets here. */
export function ExternalLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a href={href} target="_blank" rel="noopener noreferrer nofollow">
      {children}
    </a>
  );
}

const URL_IN_TEXT = /https?:\/\/[^\s<>"'`]+/g;
/** Punctuation that ends a sentence, not the address. */
const TRAILING = /[.,;:!?)\]}。，、；：！？）」』]+$/;

/**
 * Text as text: line breaks are kept by CSS (`pre-wrap`), nothing is parsed as HTML or markdown,
 * and only an address that really is http(s) becomes a link.
 */
export function LinkText({ text, className }: { text: string; className?: string }) {
  const parts: ReactNode[] = [];
  let last = 0;
  for (const match of text.matchAll(URL_IN_TEXT)) {
    const start = match.index;
    const raw = match[0].replace(TRAILING, "");
    const url = safeHttpUrl(raw);
    if (!url) continue;
    if (start > last) parts.push(text.slice(last, start));
    parts.push(
      <ExternalLink key={start} href={url.href}>
        {raw}
      </ExternalLink>,
    );
    last = start + raw.length;
  }
  if (last < text.length) parts.push(text.slice(last));
  return (
    <p className={`com-text${className ? ` ${className}` : ""}`}>
      {parts.map((part, i) => (
        <Fragment key={i}>{part}</Fragment>
      ))}
    </p>
  );
}

/** The links of a post, as the owner typed them (label, or the site's name). */
export function PostLinks({ links, players = false }: { links: PostLink[]; players?: boolean }) {
  const shown = links.filter((l) => safeHttpUrl(l.url));
  if (shown.length === 0) return null;
  return (
    <ul className="com-links" aria-label="連結">
      {shown.map((link, i) => {
        const src = players && link.kind === "video" ? videoEmbed(link.url)?.src : null;
        return (
          <li key={`${i}-${link.url}`}>
            {src && (
              <iframe
                className="com-video"
                title={`播放：${linkText(link)}`}
                src={src}
                loading="lazy"
                referrerPolicy="strict-origin-when-cross-origin"
                allow="fullscreen; picture-in-picture; encrypted-media"
                allowFullScreen
              />
            )}
            <span className="soft-tag">{LINK_KIND_LABEL[link.kind]}</span>
            <ExternalLink href={safeHttpUrl(link.url)?.href ?? ""}>{linkText(link)}</ExternalLink>
          </li>
        );
      })}
    </ul>
  );
}

/** One picture of a post, read with the teacher's token (the file is behind sign-in). */
export function PostPicture({
  image,
  alt,
  className,
}: {
  image: PostImage;
  alt: string;
  className?: string;
}) {
  const { url, failed } = useBlobUrl(`post-image-${image.id}`, () => api.community.postImage(image.id));
  if (failed) return <span className={`com-pic-missing ${className ?? ""}`}>圖片讀不到</span>;
  if (!url) return <span className={`com-pic-loading ${className ?? ""}`} aria-hidden="true" />;
  return <img className={className} src={url} alt={alt} width={image.width} height={image.height} />;
}

/** Thumbnails of the pictures; clicking one shows it large above them (click again to close). */
export function PostPictures({ images, label }: { images: PostImage[]; label: string }) {
  const [zoomed, setZoomed] = useState<number | null>(null);
  if (images.length === 0) return null;
  const big = images.find((i) => i.id === zoomed) ?? null;
  return (
    <div className="com-pics" role="group" aria-label={label}>
      {big && (
        <button type="button" className="com-pic-big" aria-label="縮小圖片" onClick={() => setZoomed(null)}>
          <PostPicture image={big} alt={`${label}（放大）`} />
        </button>
      )}
      <ul className="com-pic-row">
        {images.map((image, i) => (
          <li key={image.id}>
            <button
              type="button"
              className="com-pic-btn"
              aria-label={`放大第 ${i + 1} 張圖片`}
              aria-pressed={zoomed === image.id}
              onClick={() => setZoomed(zoomed === image.id ? null : image.id)}
            >
              <PostPicture image={image} alt="" />
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** The owner's own words under the name: the note, the links and the pictures (any may be empty). */
export function PostExtras({
  note,
  links,
  images,
  label,
}: {
  note?: string;
  links?: PostLink[];
  images?: PostImage[];
  label: string;
}) {
  const text = (note ?? "").trim();
  const usableLinks = (links ?? []).filter((l) => safeHttpUrl(l.url));
  if (text === "" && usableLinks.length === 0 && (images ?? []).length === 0) return null;
  return (
    <section className="com-extras" aria-label={label}>
      {text !== "" && <LinkText text={text} />}
      <PostLinks links={usableLinks} players />
      <PostPictures images={images ?? []} label="作者附的圖片" />
    </section>
  );
}
