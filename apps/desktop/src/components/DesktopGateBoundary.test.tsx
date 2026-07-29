import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DesktopLogin, type DesktopAuthSnapshot } from "./DesktopGateBoundary";

const signedOut: DesktopAuthSnapshot = {
  status: "SIGNED_OUT",
  installationId: "00000000-0000-4000-8000-000000000001",
};

describe("DesktopLogin", () => {
  it("renders a keyboard-accessible invite-only email form", () => {
    const html = renderToStaticMarkup(
      <DesktopLogin onAuthenticated={() => undefined} snapshot={signedOut} />,
    );

    expect(html).toContain('for="desktop-auth-email"');
    expect(html).toContain('id="desktop-auth-email"');
    expect(html).toContain('type="email"');
    expect(html).toContain('autoComplete="email"');
    expect(html).toContain("Private Gate cohort");
    expect(html).not.toContain("00000000-0000-4000-8000-000000000001");
  });

  it("announces sanitized recovery errors without rendering identity data", () => {
    const html = renderToStaticMarkup(
      <DesktopLogin
        onAuthenticated={() => undefined}
        snapshot={{
          status: "DEGRADED",
          lastError: {
            code: "DESKTOP_AUTH_UNAVAILABLE",
            message: "Sign-in is temporarily unavailable.",
            requestId: "00000000-0000-4000-8000-000000000002",
            retryable: true,
          },
        }}
      />,
    );

    expect(html).toContain('role="alert"');
    expect(html).toContain("Sign-in is temporarily unavailable.");
    expect(html).toContain("Request 00000000-0000-4000-8000-000000000002");
    expect(html).not.toContain("@");
  });
});
