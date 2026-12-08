import { useEffect, useState, type ReactElement } from "react";
import { api } from "../../api/client";
import type { Avatar as AvatarData } from "../../api/types";
import { presetById } from "./presets";

export type AvatarSource = { kind: "me" } | { kind: "card"; key: string };

/** A fetched picture, with whose and which version it is, so a change never flashes the old one. */
type LoadedAvatar = { source: string; version: string; url: string };

function firstLetter(name: string): string {
  // Array.from, not name[0]: the first character may lie outside the basic plane.
  const chars = Array.from(name.trim());
  return chars[0] ?? "";
}

/** A round 大頭貼: the preset, the uploaded picture, or the first letter of `name`. */
export function Avatar(props: {
  name: string;
  avatar: AvatarData | null | undefined;
  /** Where an uploaded picture is read from; without it an `image` avatar falls back to the letter. */
  source?: AvatarSource | null;
  size?: "sm" | "md" | "lg" | "xl";
  className?: string;
}): ReactElement {
  const { name, avatar, source = null, size = "md", className } = props;

  const preset = avatar && "preset" in avatar ? presetById(avatar.preset) : null;
  const version = avatar && "image" in avatar ? avatar.image : null;

  // Callers write source={{ kind: "me" }} inline, a new object every render, so the effect
  // depends on the strings taken out of it, never on `source` itself.
  const sourceKind = source?.kind ?? "";
  const cardKey = source?.kind === "card" ? source.key : "";
  const sourceId = sourceKind === "card" ? `card:${cardKey}` : sourceKind;

  const [loaded, setLoaded] = useState<LoadedAvatar | null>(null);
  const url = loaded && loaded.source === sourceId && loaded.version === version ? loaded.url : null;

  useEffect(() => {
    if (!version || !sourceKind) return;
    // Without createObjectURL (tests) the letter stays.
    if (typeof URL === "undefined" || typeof URL.createObjectURL !== "function") return;

    let objectUrl: string | null = null;
    let cancelled = false;

    const request = sourceKind === "me" ? api.myAvatarImage() : api.community.teacherAvatar(cardKey);
    request
      .then((blob) => {
        if (cancelled) return;
        objectUrl = URL.createObjectURL(blob);
        setLoaded({ source: sourceId, version: version as string, url: objectUrl });
      })
      .catch(() => {
        // No picture (gone, hidden, offline): the letter stays, quietly.
      });

    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [version, sourceKind, cardKey, sourceId]);

  const classes = ["avatar", `is-${size}`];
  if (className) classes.push(className);
  const wrapperClass = classes.join(" ");

  if (preset) {
    return (
      <span className={wrapperClass}>
        <svg className="avatar-svg" viewBox="0 0 64 64" role="img" aria-label={`${name}的大頭貼`}>
          <circle cx="32" cy="32" r="32" fill={preset.background} />
          {preset.draw()}
        </svg>
      </span>
    );
  }

  if (version && url) {
    return (
      <span className={wrapperClass}>
        <img alt={`${name}的大頭貼`} src={url} />
      </span>
    );
  }

  return (
    <span className={`${wrapperClass} is-letter`} aria-hidden="true">
      {firstLetter(name)}
    </span>
  );
}
