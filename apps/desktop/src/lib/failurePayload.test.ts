import { describe, expect, it } from "vitest";
import type { FailurePayloadChunk } from "./types";
import {
  acceptFailurePayloadChunk,
  beginFailurePayloadRequest,
  initialFailurePayloadState,
  rejectFailurePayloadRequest,
} from "./failurePayload";

function chunk(
  offset: number,
  text: string,
  nextOffset: number,
  totalBytes: number,
): FailurePayloadChunk {
  return {
    offset,
    text,
    nextOffset,
    totalBytes,
    done: nextOffset === totalBytes,
  };
}

describe("recorded Failure payload state", () => {
  it("accumulates ordered chunks and finishes at the reported byte length", () => {
    let state = initialFailurePayloadState("sha256:" + "a".repeat(64));
    state = beginFailurePayloadRequest(state, 1);
    state = acceptFailurePayloadChunk(state, 1, chunk(0, "hello ", 6, 11));
    state = beginFailurePayloadRequest(state, 2);
    state = acceptFailurePayloadChunk(state, 2, chunk(6, "world", 11, 11));
    expect(state).toMatchObject({
      text: "hello world",
      nextOffset: 11,
      totalBytes: 11,
      done: true,
      loading: false,
      error: null,
    });
  });

  it("ignores stale completions and stale failures", () => {
    let state = initialFailurePayloadState("sha256:" + "b".repeat(64));
    state = beginFailurePayloadRequest(state, 4);
    const current = acceptFailurePayloadChunk(
      state,
      3,
      chunk(0, "stale", 5, 5),
    );
    expect(current).toEqual(state);
    expect(rejectFailurePayloadRequest(state, 3, "stale error")).toEqual(
      state,
    );
  });

  it("keeps loaded text available for an inline retry", () => {
    let state = initialFailurePayloadState("sha256:" + "c".repeat(64));
    state = beginFailurePayloadRequest(state, 1);
    state = acceptFailurePayloadChunk(state, 1, chunk(0, "first", 5, 10));
    state = beginFailurePayloadRequest(state, 2);
    state = rejectFailurePayloadRequest(state, 2, "Try again");
    expect(state).toMatchObject({
      text: "first",
      nextOffset: 5,
      loading: false,
      error: "Try again",
    });
  });
});
