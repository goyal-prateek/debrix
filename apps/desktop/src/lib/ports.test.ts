import { describe, expect, it } from "vitest";
import {
  hasPortProblem,
  shouldShowPortRetry,
  type PortsStatus,
} from "./ports";

function status(overrides?: Partial<PortsStatus>): PortsStatus {
  return {
    otlp: {
      listening: true,
      port: 17418,
      addr: "127.0.0.1:17418",
      url: "http://127.0.0.1:17418",
      lastError: null,
      busy: false,
    },
    mcp: {
      listening: true,
      port: 17419,
      addr: "127.0.0.1:17419",
      url: "http://127.0.0.1:17419/mcp",
      lastError: null,
      busy: false,
    },
    needsClientUpdate: false,
    ...overrides,
  };
}

describe("port recovery actions", () => {
  it("offers retry when the unchanged current binding is busy", () => {
    const busy = status({
      otlp: {
        ...status().otlp,
        listening: false,
        busy: true,
        lastError: "Port 17418 is already in use",
      },
    });

    expect(hasPortProblem(busy)).toBe(true);
    expect(shouldShowPortRetry(busy, false)).toBe(true);
  });

  it("leaves changed values to Save & rebind instead of retry", () => {
    const busy = status({
      mcp: {
        ...status().mcp,
        listening: false,
        busy: true,
        lastError: "Port 17419 is already in use",
      },
    });

    expect(shouldShowPortRetry(busy, true)).toBe(false);
  });

  it("does not show retry when both listeners are healthy", () => {
    expect(hasPortProblem(status())).toBe(false);
    expect(shouldShowPortRetry(status(), false)).toBe(false);
  });
});
