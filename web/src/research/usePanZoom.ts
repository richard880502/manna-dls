import { useEffect, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent, RefObject } from "react";

interface PanState {
  pointerId: number;
  startX: number;
  startY: number;
  tx: number;
  ty: number;
  moved: boolean;
}

export function usePanZoom(
  svgRef: RefObject<SVGSVGElement | null>,
  dragRef: RefObject<unknown>,
  hasContent: boolean,
) {
  const [transform, setTransform] = useState({ x: 0, y: 0, k: 1 });
  const panRef = useRef<PanState | null>(null);
  const transformRef = useRef(transform);
  useEffect(() => { transformRef.current = transform; }, [transform]);

  useEffect(() => {
    const el = svgRef.current;
    if (!el) return;
    const onWheel = (ev: WheelEvent) => {
      ev.preventDefault();
      const rect = el.getBoundingClientRect();
      const px = ev.clientX - rect.left;
      const py = ev.clientY - rect.top;
      setTransform((t) => {
        const k = Math.max(0.25, Math.min(6, t.k * Math.exp(-ev.deltaY * 0.002)));
        return { k, x: px - (px - t.x) * (k / t.k), y: py - (py - t.y) * (k / t.k) };
      });
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [svgRef, hasContent]);

  const onSvgPointerDown = (ev: ReactPointerEvent<SVGSVGElement>) => {
    if (dragRef.current) return;
    if (ev.pointerType === "mouse" && ev.button !== 0) return;
    const el = svgRef.current;
    if (!el) return;
    panRef.current = {
      pointerId: ev.pointerId,
      startX: ev.clientX,
      startY: ev.clientY,
      tx: transform.x,
      ty: transform.y,
      moved: false,
    };
    el.setPointerCapture(ev.pointerId);
  };

  const onSvgPointerMove = (ev: ReactPointerEvent<SVGSVGElement>) => {
    const pan = panRef.current;
    if (!pan || pan.pointerId !== ev.pointerId) return;
    const dx = ev.clientX - pan.startX;
    const dy = ev.clientY - pan.startY;
    if (Math.abs(dx) > 2 || Math.abs(dy) > 2) pan.moved = true;
    setTransform((t) => ({ ...t, x: pan.tx + dx, y: pan.ty + dy }));
  };

  const onSvgPointerUp = (ev: ReactPointerEvent<SVGSVGElement>): boolean => {
    const pan = panRef.current;
    if (!pan || pan.pointerId !== ev.pointerId) return false;
    panRef.current = null;
    const el = svgRef.current;
    if (el && el.hasPointerCapture(ev.pointerId)) el.releasePointerCapture(ev.pointerId);
    // A click on the background clears the selection in GraphView.
    return !pan.moved;
  };

  return { transform, setTransform, transformRef, onSvgPointerDown, onSvgPointerMove, onSvgPointerUp };
}
