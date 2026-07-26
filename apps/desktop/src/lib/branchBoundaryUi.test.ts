import { describe, expect, it } from "vitest";
import {
  boundaryAction,
  boundaryLiveLabel,
  boundaryMoment,
  editableMessages,
  messageSummary,
} from "./branchBoundaryUi";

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
});
