import type { FailurePayloadChunk } from "./types";

export type FailurePayloadState = {
  blobRef: string;
  text: string;
  nextOffset: number;
  totalBytes: number | null;
  done: boolean;
  loading: boolean;
  requestId: number | null;
  error: string | null;
};

export function initialFailurePayloadState(
  blobRef: string,
): FailurePayloadState {
  return {
    blobRef,
    text: "",
    nextOffset: 0,
    totalBytes: null,
    done: false,
    loading: false,
    requestId: null,
    error: null,
  };
}

export function beginFailurePayloadRequest(
  state: FailurePayloadState,
  requestId: number,
): FailurePayloadState {
  if (state.loading) return state;
  return {
    ...state,
    loading: true,
    requestId,
    error: null,
  };
}

export function acceptFailurePayloadChunk(
  state: FailurePayloadState,
  requestId: number,
  chunk: FailurePayloadChunk,
): FailurePayloadState {
  if (state.requestId !== requestId || !state.loading) return state;
  if (
    chunk.offset !== state.nextOffset ||
    chunk.nextOffset < chunk.offset ||
    chunk.totalBytes < chunk.nextOffset
  ) {
    return {
      ...state,
      loading: false,
      requestId: null,
      error: "Recorded payload chunks were returned out of sequence.",
    };
  }
  return {
    ...state,
    text: state.text + chunk.text,
    nextOffset: chunk.nextOffset,
    totalBytes: chunk.totalBytes,
    done: chunk.done,
    loading: false,
    requestId: null,
    error: null,
  };
}

export function rejectFailurePayloadRequest(
  state: FailurePayloadState,
  requestId: number,
  error: string,
): FailurePayloadState {
  if (state.requestId !== requestId || !state.loading) return state;
  return {
    ...state,
    loading: false,
    requestId: null,
    error,
  };
}
