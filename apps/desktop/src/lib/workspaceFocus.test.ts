import { describe, expect, it, vi } from "vitest";
import {
  WORKSPACE_HEADING_ID,
  focusWorkspaceHeading,
} from "./workspaceFocus";

describe("workspace skip navigation", () => {
  it("focuses the visible workspace heading", () => {
    const focus = vi.fn();
    const documentLike = {
      getElementById: vi.fn(() => ({ focus })),
    };

    expect(focusWorkspaceHeading(documentLike)).toBe(true);
    expect(documentLike.getElementById).toHaveBeenCalledWith(
      WORKSPACE_HEADING_ID,
    );
    expect(focus).toHaveBeenCalledOnce();
  });

  it("fails safely when the heading is unavailable", () => {
    expect(
      focusWorkspaceHeading({
        getElementById: () => null,
      }),
    ).toBe(false);
  });
});
