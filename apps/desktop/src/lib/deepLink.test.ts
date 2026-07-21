import { describe, expect, it } from "vitest";
import {
  failureDeepLink,
  parseDebrixDeepLink,
  traceDeepLink,
} from "./deepLink";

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

  it("parses failure deep links without exposing a placeholder route", () => {
    expect(parseDebrixDeepLink("debrix://failure/failure_2026-0042")).toEqual({
      kind: "failure",
      failureId: "failure_2026-0042",
    });
    expect(parseDebrixDeepLink("debrix:///failure/failure_2026-0042")).toEqual({
      kind: "failure",
      failureId: "failure_2026-0042",
    });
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
  });

  it("builds the canonical failure URI", () => {
    expect(failureDeepLink("failure_2026-0042")).toBe(
      "debrix://failure/failure_2026-0042",
    );
  });
});
