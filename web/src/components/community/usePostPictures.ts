import { useCallback, useRef, useState } from "react";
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

/**
 * The pictures of a dialog. With an `uploader` a picture goes to the server at once (progress and
 * errors show on its thumbnail); without one (a resource that does not exist yet) it waits in the
 * list and `flush` sends it when the post has been created. Removing a picture the server has
 * deletes it at once.
 */
export function usePostPictures(initial: PostImage[], uploader: Uploader | null) {
  const next = useRef(initial.length);
  const [pics, setPics] = useState<Pic[]>(() =>
    initial.map((image, key) => ({ key, state: "uploaded" as const, image })),
  );
  const [error, setError] = useState<string | null>(null);
  // The latest list, for callbacks that run after an await.
  const live = useRef(pics);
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
        patch(key, { state: "uploaded", image: await upload(file), file: undefined });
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
    async (pic: Pic) => {
      setError(null);
      if (pic.state === "uploading") return;
      if (pic.state === "uploaded" && pic.image) {
        try {
          await api.community.deletePostImage(pic.image.id);
        } catch (err) {
          setError(errorMessage(err));
          return;
        }
      }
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

  return {
    pics,
    error,
    add,
    remove,
    retry,
    flush,
    uploading: pics.some((p) => p.state === "uploading"),
    full: pics.length >= MAX_IMAGES,
  };
}

export type PostPictures = ReturnType<typeof usePostPictures>;
