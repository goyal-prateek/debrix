import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  CURRENT_ONBOARDING_VERSION,
  DesktopOnboarding,
} from "./DesktopOnboarding";

describe("DesktopOnboarding", () => {
  it("fails closed while versioned local progress is loading", () => {
    const html = renderToStaticMarkup(
      <DesktopOnboarding>
        <div>PRODUCT_WORKSPACE_SENTINEL</div>
      </DesktopOnboarding>,
    );

    expect(CURRENT_ONBOARDING_VERSION).toBe(1);
    expect(html).toContain("Loading onboarding");
    expect(html).toContain("Reading versioned local progress");
    expect(html).not.toContain("PRODUCT_WORKSPACE_SENTINEL");
  });
});
