import type { AppView } from "./router";

export const APP_VIEW_SHORTCUTS = [
  { key: "1", label: "⌘1", view: "failures" },
  { key: "2", label: "⌘2", view: "observe" },
  { key: "3", label: "⌘3", view: "mocks" },
  { key: "4", label: "⌘4", view: "ide" },
  { key: "5", label: "⌘5", view: "memory" },
] as const satisfies ReadonlyArray<{
  key: string;
  label: string;
  view: AppView;
}>;

export function viewForShortcutKey(key: string): AppView | null {
  return APP_VIEW_SHORTCUTS.find((shortcut) => shortcut.key === key)?.view ?? null;
}

export function shortcutLabelForView(view: AppView): string | undefined {
  return APP_VIEW_SHORTCUTS.find((shortcut) => shortcut.view === view)?.label;
}
