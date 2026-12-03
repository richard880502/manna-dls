import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../api/client";
import type { PostImage } from "../../api/types";
import { MAX_IMAGES, imageProblem } from "./post";

/** A picture of the post being written: on the server, on its way, or waiting for the post to exist. */
export interface Pic {
  key: number;
  state: "uploaded" | "uploading" | "queued" | "failed";
  image?: PostImage;
  file?: File;
  error?: string;
}

export type Uploader = (file: File) => Promise<PostImage>;

/** Throws away an upload nobody will save; a failure only leaves it for the server's own sweep. */
function discard(id: number) {
  api.community.deletePostImage(id).catch(() => undefined);
}

/**
 * The pictures of a dialog. With an `uploader` a picture goes to the server at once (progress and
 * errors show on its thumbnail); without one (a resource that does not exist yet) it waits in the
 * list and `flush` sends it when the post has been created.
 *
 * Nothing here changes what other teachers see (docs/COMMUNITY.md「圖片」): an upload stays
 * unpublished until the dialog's 分享／儲存 sends `ids()`, which publishes those and removes every
 * other picture of the post. So removing a picture that is already on the wall only drops it from
 * the list, and closing the dialog without saving (取消, Esc, leaving the page) discards this
 * dialog's own uploads, so the wall is exactly as it was. Call `saved()` once the save went through.
 */
export function usePostPictures(initial: PostImage[], uploader: Uploader | null) {
  const next = useRef(initial.length);
  const [pics, setPics] = useState<Pic[]>(() =>
    initial.map((image, key) => ({ key, state: "uploaded" as const, image })),
  );
  const [error, setError] = useState<string | null>(null);
  // The latest list, for callbacks that run after an await.
  const live = useRef(pics);
  // What the dialog opened with, to tell whether the pictures changed.
  const [initialIds] = useState(() => initial.map((i) => i.id).join(","));
  // Uploads of this dialog that no save has taken yet, and whether the dialog is gone.
  const unsaved = useRef(new Set<number>());
  const closed = useRef(false);
  useEffect(() => {
    closed.current = false;
    const mine = unsaved.current;
    return () => {
      closed.current = true;
      for (const id of mine) discard(id);
      mine.clear();
    };
  }, []);

  const commit = useCallback((update: (list: Pic[]) => Pic[]) => {
    live.current = update(live.current);
    setPics(live.current);
  }, []);
  const patch = useCallback(
    (key: number, change: Partial<Pic>) => commit((list) => list.map((p) => (p.key === key ? { ...p, ...change } : p))),
    [commit],
  );

  const send = useCallback(
    async (key: number, file: File, upload: Uploader) => {
      patch(key, { state: "uploading", error: undefined });
      try {
        const image = await upload(file);
        // The dialog was closed while this was on its way: nobody will save it.
        if (closed.current) {
          discard(image.id);
          return false;
        }
        unsaved.current.add(image.id);
        patch(key, { state: "uploaded", image, file: undefined });
        return true;
      } catch (err) {
        patch(key, { state: "failed", error: errorMessage(err) });
        return false;
      }
    },
    [patch],
  );

  const add = useCallback(
    (files: File[]) => {
      setError(null);
      let room = MAX_IMAGES - live.current.length;
      for (const file of files) {
        if (room <= 0) {
          setError(`最多可以附 ${MAX_IMAGES} 張圖片。`);
          break;
        }
        const problem = imageProblem(file);
        if (problem) {
          setError(problem);
          continue;
        }
        room -= 1;
        const key = next.current++;
        commit((list) => [...list, { key, state: "queued", file }]);
        if (uploader) void send(key, file, uploader);
      }
    },
    [commit, send, uploader],
  );

  const remove = useCallback(
    (pic: Pic) => {
      setError(null);
      if (pic.state === "uploading") return;
      // One of this dialog's uploads goes now; one already on the wall stays there until the save leaves it out.
      const id = pic.image?.id;
      if (id !== undefined && unsaved.current.delete(id)) discard(id);
      commit((list) => list.filter((p) => p.key !== pic.key));
    },
    [commit],
  );

  /** Sends what is still waiting (or failed) with this uploader; true when nothing is left behind. */
  const flush = useCallback(
    async (upload: Uploader) => {
      let ok = true;
      for (const pic of live.current) {
        if ((pic.state === "queued" || pic.state === "failed") && pic.file) {
          if (!(await send(pic.key, pic.file, upload))) ok = false;
        }
      }
      return ok;
    },
    [send],
  );

  const retry = useCallback(
    (pic: Pic) => {
      if (uploader && pic.file) void send(pic.key, pic.file, uploader);
    },
    [send, uploader],
  );

  /** The pictures to keep, in order: what the save request carries as `images`. */
  const ids = useCallback(() => live.current.flatMap((p) => (p.image ? [p.image.id] : [])), []);

  /** The save went through: every upload of this dialog is the post's now (or was removed by it). */
  const saved = useCallback(() => unsaved.current.clear(), []);

  const current = pics.map((p) => (p.image ? String(p.image.id) : `new-${p.key}`)).join(",");
  return {
    pics,
    error,
    add,
    remove,
    retry,
    flush,
    ids,
    saved,
    /** Pictures were added, removed or reordered since the dialog opened. */
    changed: current !== initialIds,
    uploading: pics.some((p) => p.state === "uploading"),
    full: pics.length >= MAX_IMAGES,
  };
}

export type PostPictures = ReturnType<typeof usePostPictures>;
