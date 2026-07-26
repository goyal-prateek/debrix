import { describe, expect, it } from "vitest";
import {
  boundaryAction,
  boundaryLiveLabel,
  boundaryMoment,
  boundarySubjectLabel,
  editableMessages,
  executionTimeline,
  messageSummary,
  provenanceBadgeLabel,
} from "./branchBoundaryUi";
import type {
  BranchBoundaryRule,
  FailureEvidenceSpan,
} from "./types";

describe("LLM boundary presentation", () => {
  it("uses provider and assistant-return language", () => {
    expect(boundaryMoment("messages")).toBe("Before provider call");
    expect(boundaryMoment("model_output")).toBe("Before assistant return");
    expect(boundaryAction("messages", "edited")).toBe(
      "Call provider with edited messages",
    );
    expect(boundaryAction("model_output", "recorded")).toBe(
      "Return recorded output",
    );
    expect(boundaryLiveLabel("messages")).toBe("Model output Live");
    expect(boundaryLiveLabel("model_output")).toBe("Downstream Live");
    expect(boundarySubjectLabel("model_output")).toBe("Model output");
    expect(provenanceBadgeLabel("recorded")).toBe("Recorded");
  });

  it("keeps roles outside each editable message body", () => {
    const messages = editableMessages({
      messages: [
        {
          role: "developer",
          content: "Use tools",
          metadata: { priority: 2 },
        },
        {
          role: "provider_custom",
          content: [{ type: "text", text: "Continue" }],
        },
      ],
    });

    expect(messages).toEqual([
      {
        role: "developer",
        fields: { content: "Use tools", metadata: { priority: 2 } },
      },
      {
        role: "provider_custom",
        fields: { content: [{ type: "text", text: "Continue" }] },
      },
    ]);
    expect(messageSummary({ messages: [] })).toBe("0 messages");
    expect(
      messageSummary({
        messages: [
          { role: "developer", content: "a" },
          { role: "developer", content: "b" },
          { role: "assistant", content: "c" },
        ],
      }),
    ).toBe("3 messages · developer, assistant");
  });

  it("includes every captured operation and marks only selected breakpoints", () => {
    const spans = [
      {
        spanId: "agent",
        parentSpanId: null,
        name: "coordinator",
        debrixKind: "agent",
        attributes: [
          { ordinal: 0, key: "debrix.agent.name", value: "coordinator" },
        ],
      },
      {
        spanId: "llm-0",
        parentSpanId: "agent",
        name: "classify",
        debrixKind: "llm",
        attributes: [
          {
            ordinal: 0,
            key: "debrix.replay.sequence_index",
            value: "0",
          },
        ],
      },
      {
        spanId: "tool-1",
        parentSpanId: "agent",
        name: "lookup",
        debrixKind: "tool",
        attributes: [
          {
            ordinal: 0,
            key: "debrix.replay.sequence_index",
            value: "1",
          },
        ],
      },
      {
        spanId: "llm-2",
        parentSpanId: "agent",
        name: "decide",
        debrixKind: "llm",
        attributes: [
          {
            ordinal: 0,
            key: "debrix.replay.sequence_index",
            value: "2",
          },
        ],
      },
    ].map((span, index) => ({
      kind: 0,
      statusCode: 0,
      statusMessage: null,
      startTimeUnixNano: index,
      endTimeUnixNano: index + 1,
      serviceName: null,
      events: [],
      ...span,
    })) as FailureEvidenceSpan[];
    const rules = [
      {
        sequenceIndex: 2,
        operationKind: "llm",
        operationName: "decide",
        agentScope: "coordinator",
        role: "selected",
        boundaryKind: "messages",
      },
    ] as BranchBoundaryRule[];

    expect(executionTimeline(spans, rules)).toEqual([
      expect.objectContaining({
        sequenceIndex: 0,
        operationName: "classify",
        isBreakpoint: false,
      }),
      expect.objectContaining({
        sequenceIndex: 1,
        operationName: "lookup",
        isBreakpoint: false,
      }),
      expect.objectContaining({
        sequenceIndex: 2,
        operationName: "decide",
        isBreakpoint: true,
        boundaryKind: "messages",
      }),
    ]);
  });
});
