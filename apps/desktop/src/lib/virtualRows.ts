export type VirtualRowWindow = {
  start: number;
  end: number;
  topSpacer: number;
  bottomSpacer: number;
};

export function virtualRowWindow({
  total,
  scrollTop,
  viewportHeight,
  rowHeight,
  overscan,
}: {
  total: number;
  scrollTop: number;
  viewportHeight: number;
  rowHeight: number;
  overscan: number;
}): VirtualRowWindow {
  if (total <= 0 || rowHeight <= 0) {
    return { start: 0, end: 0, topSpacer: 0, bottomSpacer: 0 };
  }
  const safeScrollTop = Math.max(0, scrollTop);
  const visibleStart = Math.min(
    total - 1,
    Math.floor(safeScrollTop / rowHeight),
  );
  const visibleCount = Math.max(1, Math.ceil(Math.max(0, viewportHeight) / rowHeight));
  const start = Math.max(0, visibleStart - Math.max(0, overscan));
  const end = Math.min(
    total,
    visibleStart + visibleCount + Math.max(0, overscan),
  );
  return {
    start,
    end,
    topSpacer: start * rowHeight,
    bottomSpacer: Math.max(0, (total - end) * rowHeight),
  };
}
