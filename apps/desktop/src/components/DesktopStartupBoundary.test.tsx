import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DesktopStartupRecovery } from "./DesktopStartupBoundary";

describe("DesktopStartupRecovery", () => {
  it("blocks normal UI and offers only non-destructive recovery actions", () => {
    const html = renderToStaticMarkup(
      <DesktopStartupRecovery
        initial={{
          status: "RECOVERY_REQUIRED",
          code: "DATABASE_INTEGRITY_FAILED",
          message: "Local evidence could not be verified.",
          backupAvailable: true,
          backupAgeSeconds: 30,
          backupBytes: 4096,
          sourcePreserved: true,
        }}
      />,
    );

    expect(html).toContain("Recovery-only mode");
    expect(html).toContain("DATABASE_INTEGRITY_FAILED");
    expect(html).toContain("Restore verified backup");
    expect(html).toContain("Verify recovery backup");
    expect(html).toContain("Restart and retry source");
    expect(html).not.toContain("Sign out");
    expect(html).toContain("Open local data folder");
    expect(html).toContain("Export recovery report");
    expect(html).toContain("has not opened an empty workspace");
    expect(html).not.toContain("Failure inbox");
    expect(html).not.toContain("Start experiment");
  });
});
