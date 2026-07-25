import { describe, expect, it } from "vitest";
import {
  APP_VIEW_SHORTCUTS,
  shortcutLabelForView,
  viewForShortcutKey,
} from "./shortcuts";

describe("application view shortcuts", () => {
  it("follows the visible navigation order", () => {
    expect(APP_VIEW_SHORTCUTS).toEqual([
      { key: "1", label: "⌘1", view: "failures" },
      { key: "2", label: "⌘2", view: "observe" },
      { key: "3", label: "⌘3", view: "mocks" },
      { key: "4", label: "⌘4", view: "ide" },
      { key: "5", label: "⌘5", view: "memory" },
    ]);
  });

  it("uses the same mapping for keyboard handling and sidebar labels", () => {
    for (const shortcut of APP_VIEW_SHORTCUTS) {
      expect(viewForShortcutKey(shortcut.key)).toBe(shortcut.view);
      expect(shortcutLabelForView(shortcut.view)).toBe(shortcut.label);
    }

    expect(viewForShortcutKey("6")).toBeNull();
    expect(shortcutLabelForView("appearance")).toBeUndefined();
  });
});
