import { useCallback, useRef, type PointerEvent } from "react";

type Props = {
  /** Called with the pointer delta in CSS pixels while dragging. */
  onDrag: (deltaX: number) => void;
  onDragEnd?: () => void;
};

/** Thin vertical splitter with a centered two-bar grip (Logfire-style). */
export function PanelResizeHandle({ onDrag, onDragEnd }: Props) {
  const dragging = useRef(false);
  const lastX = useRef(0);

  const onPointerDown = useCallback((e: PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    dragging.current = true;
    lastX.current = e.clientX;
    e.currentTarget.setPointerCapture(e.pointerId);
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
  }, []);

  const onPointerMove = useCallback(
    (e: PointerEvent<HTMLDivElement>) => {
      if (!dragging.current) return;
      const delta = e.clientX - lastX.current;
      lastX.current = e.clientX;
      if (delta !== 0) onDrag(delta);
    },
    [onDrag],
  );

  const endDrag = useCallback(
    (e: PointerEvent<HTMLDivElement>) => {
      if (!dragging.current) return;
      dragging.current = false;
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        /* already released */
      }
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
      onDragEnd?.();
    },
    [onDragEnd],
  );

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      tabIndex={0}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      className="group relative z-10 w-1.5 shrink-0 cursor-col-resize bg-[var(--panel-border)] hover:bg-[var(--accent)]/50 active:bg-[var(--accent)]"
    >
      <div className="pointer-events-none absolute top-1/2 left-1/2 flex -translate-x-1/2 -translate-y-1/2 flex-col gap-0.5 opacity-40 group-hover:opacity-90">
        <span className="block h-3 w-0.5 rounded-full bg-[var(--fg)]" />
        <span className="block h-3 w-0.5 rounded-full bg-[var(--fg)]" />
      </div>
    </div>
  );
}
