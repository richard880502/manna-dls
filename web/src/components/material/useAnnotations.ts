import { useCallback, useEffect, useState } from "react";
import { api } from "../../api/client";
import type { CreateAnnotationRequest, MaterialAnnotation, UpdateAnnotationRequest } from "../../api/types";
import { useAction } from "../../lib/useAction";

export function useAnnotations(materialId: number, revision: number, annotate: boolean, reload: number) {
  const [annotations, setAnnotations] = useState<MaterialAnnotation[] | null>(null);
  const [annotationsError, setAnnotationsError] = useState(false);
  const { busy, error, run } = useAction();

  // Notes are placed against the text as it is now: load them again when it changes.
  useEffect(() => {
    if (!annotate) return;
    let alive = true;
    api
      .listAnnotations(materialId)
      .then((list) => {
        if (!alive) return;
        setAnnotations(list);
        setAnnotationsError(false);
      })
      .catch(() => {
        if (alive) setAnnotationsError(true);
      });
    return () => {
      alive = false;
    };
  }, [materialId, revision, annotate, reload]);

  const update = useCallback((id: number, patch: UpdateAnnotationRequest) =>
    run(async (signal) => {
      const updated = await api.updateAnnotation(id, patch);
      if (!signal.aborted) {
        setAnnotations((prev) => (prev ?? []).map((a) => (a.id === updated.id ? updated : a)));
      }
    }), [run]);

  const remove = useCallback(async (id: number) => {
    await run(async (signal) => {
      await api.deleteAnnotation(id);
      if (!signal.aborted) setAnnotations((prev) => (prev ?? []).filter((a) => a.id !== id));
    });
  }, [run]);

  const create = useCallback((id: number, body: CreateAnnotationRequest, onCreated: () => void) =>
    run(async (signal) => {
      const created = await api.createAnnotation(id, body);
      if (signal.aborted) return;
      setAnnotations((prev) => [...(prev ?? []), created]);
      onCreated();
    }), [run]);

  return { annotations, annotationsError, busy, error, create, update, remove };
}
