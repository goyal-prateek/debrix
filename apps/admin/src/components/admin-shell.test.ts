import { readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

const component = readFileSync(
  join(import.meta.dirname, "admin-sidebar.tsx"),
  "utf8",
);
const css = readFileSync(join(import.meta.dirname, "../index.css"), "utf8");

describe("admin shell interaction contract", () => {
  it("keeps owner navigation conditional and exposes labelled collapsed controls", () => {
    expect(component).toContain('session.accessLevel === "OWNER"');
    expect(component).toContain(
      "aria-label={collapsed ? itemLabel : undefined}",
    );
    expect(component).toContain('"debrix.admin.sidebar.collapsed"');
    expect(component).toContain('aria-label="Collapse sidebar"');
    expect(component).toContain('aria-label="Expand sidebar"');
    expect(component).toContain("onClick={() => onCollapsedChange(false)}");
    expect(component).toContain("compact && !compactExpanded");
    expect(component).not.toContain("PanelLeftOpen");
  });

  it("uses the shared themed logo and stacked admin brand treatment", () => {
    expect(component).toContain("debrix-logo-light.svg");
    expect(component).toContain("debrix-logo-dark.svg");
    expect(component).toContain('className="sidebar-brand-heading"');
    expect(component).toContain('className="sidebar-brand-environment"');
    expect(css).toContain(
      '[data-color-scheme="dark"] .sidebar-brand-logo-dark',
    );
    expect(css).toContain("color: var(--verify);");
  });

  it("uses accessible Radix radio-menu and drawer primitives", () => {
    expect(component).toContain("<DropdownMenu.RadioGroup");
    expect(component).toContain("<DropdownMenu.RadioItem");
    expect(component).toContain("<Dialog.Overlay");
    expect(component).toContain("<Dialog.Content");
    expect(component).toContain("<Dialog.Title");
  });

  it("provides expanded, collapsed, tablet, and mobile layout contracts", () => {
    expect(css).toContain("width: var(--sidebar-width);");
    expect(css).toContain("width: var(--sidebar-width-collapsed);");
    expect(component).toContain(
      "(max-width: 64rem) and (min-width: 48.001rem)",
    );
    expect(css).toContain("@media (max-width: 48rem)");
    expect(css).toContain("min-height: 2.75rem;");
  });
});
