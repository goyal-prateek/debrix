import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  failureDeepLink,
  parseDebrixDeepLink,
  traceDeepLink,
} from "./deepLink";

describe("private deep-link capability boundary", () => {
  it("does not grant the webview access to raw custom-scheme links", () => {
    const capability = JSON.parse(
      readFileSync(
        new URL(
          "../../src-tauri/capabilities/default.json",
          import.meta.url,
        ),
        "utf8",
      ),
    ) as {
      permissions: Array<
        string | { identifier: string; allow?: Array<{ url?: string }> }
      >;
    };

    expect(capability.permissions).not.toContain("deep-link:default");
    expect(
      capability.permissions
        .filter(
          (
            permission,
          ): permission is {
            identifier: string;
            allow?: Array<{ url?: string }>;
          } => typeof permission !== "string",
        )
        .flatMap((permission) => permission.allow ?? [])
        .some((entry) => entry.url?.startsWith("debrix:")),
    ).toBe(false);
  });
});

describe("parseDebrixDeepLink", () => {
  it("parses debrix://trace/<id>", () => {
    const id = "77a2460fdd6f9c2bd15a61cd0f9be2ad";
    expect(parseDebrixDeepLink(`debrix://trace/${id}`)).toEqual({
      kind: "trace",
      traceId: id,
    });
  });

  it("parses debrix:///trace/<id>", () => {
    const id = "77a2460fdd6f9c2bd15a61cd0f9be2ad";
    expect(parseDebrixDeepLink(`debrix:///trace/${id}`)).toEqual({
      kind: "trace",
      traceId: id,
    });
  });

  it("normalizes trace id to lowercase", () => {
    expect(
      parseDebrixDeepLink("debrix://trace/77A2460FDD6F9C2BD15A61CD0F9BE2AD"),
    ).toEqual({
      kind: "trace",
      traceId: "77a2460fdd6f9c2bd15a61cd0f9be2ad",
    });
  });

  it("parses a trace deep link with a bounded time window", () => {
    const id = "77a2460fdd6f9c2bd15a61cd0f9be2ad";
    expect(
      parseDebrixDeepLink(
        `debrix://trace/${id}?since=2026-07-23T01%3A11%3A31.000Z&until=2026-07-23T02%3A11%3A31.000Z`,
      ),
    ).toEqual({
      kind: "trace",
      traceId: id,
      since: "2026-07-23T01:11:31.000Z",
      until: "2026-07-23T02:11:31.000Z",
    });
  });

  it("parses failure deep links without exposing a placeholder route", () => {
    const id = "failure_01arz3ndektsv4rrffq69g5fav";
    expect(parseDebrixDeepLink(`debrix://failure/${id}`)).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "evidence",
    });
    expect(parseDebrixDeepLink(`debrix:///failure/${id}`)).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "evidence",
    });
    expect(parseDebrixDeepLink(`debrix://failure/${id}?view=notebook`)).toEqual(
      {
        kind: "failure",
        failureId: id,
        failureView: "evidence",
        investigationOpen: true,
      },
    );
    expect(
      parseDebrixDeepLink(`debrix:///failure/${id}?view=notebook`),
    ).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "evidence",
      investigationOpen: true,
    });
    expect(
      parseDebrixDeepLink(`debrix://failure/${id}?view=reproductions`),
    ).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "experiments",
      experimentSection: "baseline",
    });
    expect(parseDebrixDeepLink(`debrix://failure/${id}?view=branches`)).toEqual(
      {
        kind: "failure",
        failureId: id,
        failureView: "experiments",
        experimentSection: "branches",
      },
    );
    expect(
      parseDebrixDeepLink(
        `debrix://failure/${id}?view=branches&branch_id=branch_01arz3ndektsv4rrffq69g5fav&occurrence_id=occurrence_01arz3ndektsv4rrffq69g5fav`,
      ),
    ).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "experiments",
      experimentSection: "branches",
      branchId: "branch_01arz3ndektsv4rrffq69g5fav",
      occurrenceId: "occurrence_01arz3ndektsv4rrffq69g5fav",
    });
    expect(
      parseDebrixDeepLink(`debrix://failure/${id}?view=verification`),
    ).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "verification",
    });
    expect(parseDebrixDeepLink(`debrix://failure/${id}?view=audit`)).toEqual({
      kind: "failure",
      failureId: id,
      failureView: "audit",
    });
  });

  it("rejects malformed or uppercase Failure IDs", () => {
    for (const raw of [
      "debrix://failure/failure_2026-0042",
      "debrix://failure/failure_01ARZ3NDEKTSV4RRFFQ69G5FAV",
      "debrix:///failure/failure_01arz3ndektsv4rrffq69g5fai",
    ]) {
      expect(parseDebrixDeepLink(raw)).toEqual({ kind: "unknown", raw });
    }
  });

  it("rejects malformed controlled-branch context", () => {
    const raw =
      "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav?view=branches&branch_id=bad";
    expect(parseDebrixDeepLink(raw)).toMatchObject({ kind: "unknown" });
  });

  it("rejects non-debrix schemes", () => {
    expect(parseDebrixDeepLink("https://example.com/trace/abc")).toEqual({
      kind: "unknown",
      raw: "https://example.com/trace/abc",
    });
  });

  it("rejects invalid trace ids", () => {
    expect(parseDebrixDeepLink("debrix://trace/not-a-hex-id!")).toEqual({
      kind: "unknown",
      raw: "debrix://trace/not-a-hex-id!",
    });
  });
});

describe("traceDeepLink", () => {
  it("builds the canonical URI", () => {
    expect(traceDeepLink("abc123")).toBe("debrix://trace/abc123");
    expect(
      traceDeepLink("abc123", {
        since: "2026-07-23T01:11:31.000Z",
        until: "2026-07-23T02:11:31.000Z",
      }),
    ).toBe(
      "debrix://trace/abc123?since=2026-07-23T01%3A11%3A31.000Z&until=2026-07-23T02%3A11%3A31.000Z",
    );
  });

  it("builds the canonical failure URI", () => {
    expect(failureDeepLink("failure_01arz3ndektsv4rrffq69g5fav")).toBe(
      "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav",
    );
    expect(
      failureDeepLink("failure_01arz3ndektsv4rrffq69g5fav", "notebook"),
    ).toBe(
      "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav?view=evidence&investigation=open",
    );
    expect(
      failureDeepLink("failure_01arz3ndektsv4rrffq69g5fav", "experiments", {
        experimentSection: "baseline",
      }),
    ).toBe(
      "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav?view=experiments&section=baseline",
    );
    expect(
      failureDeepLink("failure_01arz3ndektsv4rrffq69g5fav", "experiments", {
        experimentSection: "branches",
        branchId: "branch_01arz3ndektsv4rrffq69g5fav",
        occurrenceId: "occurrence_01arz3ndektsv4rrffq69g5fav",
      }),
    ).toBe(
      "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav?view=experiments&section=branches&branch_id=branch_01arz3ndektsv4rrffq69g5fav&occurrence_id=occurrence_01arz3ndektsv4rrffq69g5fav",
    );
    expect(
      failureDeepLink("failure_01arz3ndektsv4rrffq69g5fav", "verification"),
    ).toBe(
      "debrix://failure/failure_01arz3ndektsv4rrffq69g5fav?view=verification",
    );
    expect(
      failureDeepLink("failure_01arz3ndektsv4rrffq69g5fav", "audit"),
    ).toBe("debrix://failure/failure_01arz3ndektsv4rrffq69g5fav?view=audit");
  });
});
