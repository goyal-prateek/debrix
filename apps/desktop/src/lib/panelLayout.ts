export type PanelLayout = {
  leftWidth: number;
  rightWidth: number;
  leftCollapsed: boolean;
  rightCollapsed: boolean;
  timelineCollapsed: boolean;
};

const KEY = "debrix.panel.layout";

export const DEFAULT_PANEL_LAYOUT: PanelLayout = {
  leftWidth: 260,
  rightWidth: 320,
  leftCollapsed: false,
  rightCollapsed: false,
  timelineCollapsed: false,
};

export const LEFT_MIN = 180;
export const LEFT_MAX = 480;
export const LEFT_RAIL = 40;
export const RIGHT_MIN = 220;
export const RIGHT_MAX = 560;

export function loadPanelLayout(): PanelLayout {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return { ...DEFAULT_PANEL_LAYOUT };
    const parsed = JSON.parse(raw) as Partial<PanelLayout>;
    return {
      leftWidth: clamp(
        Number(parsed.leftWidth) || DEFAULT_PANEL_LAYOUT.leftWidth,
        LEFT_MIN,
        LEFT_MAX,
      ),
      rightWidth: clamp(
        Number(parsed.rightWidth) || DEFAULT_PANEL_LAYOUT.rightWidth,
        RIGHT_MIN,
        RIGHT_MAX,
      ),
      leftCollapsed: Boolean(parsed.leftCollapsed),
      rightCollapsed: Boolean(parsed.rightCollapsed),
      timelineCollapsed: Boolean(parsed.timelineCollapsed),
    };
  } catch {
    return { ...DEFAULT_PANEL_LAYOUT };
  }
}

export function savePanelLayout(layout: PanelLayout): void {
  localStorage.setItem(KEY, JSON.stringify(layout));
}

function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}
