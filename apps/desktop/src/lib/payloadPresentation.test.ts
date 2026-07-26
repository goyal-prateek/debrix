import { describe, expect, it } from "vitest";
import { presentPayload } from "./payloadPresentation";

describe("payload presentation", () => {
  it("decodes fenced JSON model content in beautified details", () => {
    const payload = JSON.stringify({
      content:
        '\n```json\n{"resolution":"manual_review","reason":"too large"}\n```\n',
      model: "provider/model",
    });

    const presented = presentPayload(payload, true);

    expect(presented.beautifiable).toBe(true);
    expect(presented.text).toContain('"resolution": "manual_review"');
    expect(presented.text).not.toContain('\\"resolution\\"');
    expect(presented.text).toContain('"model": "provider/model"');
  });

  it("expands labeled JSON embedded in tool messages", () => {
    const payload = JSON.stringify([
      {
        role: "tool",
        name: "case",
        content:
          'CASE_JSON={"booking_id":"B-1042","category":"duplicate_charge"}',
      },
    ]);

    const presented = presentPayload(payload, true);

    expect(presented.text).toContain('"CASE_JSON": {');
    expect(presented.text).toContain('"booking_id": "B-1042"');
    expect(presented.text).not.toContain('\\"booking_id\\"');
  });

  it("keeps nested JSON decoded when indentation is off", () => {
    const payload = JSON.stringify({
      content: '{"resolution":"manual_review"}',
    });

    const presented = presentPayload(payload, false);

    expect(presented.beautifiable).toBe(true);
    expect(presented.text).toContain('"resolution":"manual_review"');
    expect(presented.text).not.toContain('\\"resolution\\"');
    expect(presented.text).not.toContain("\n");
  });

  it("leaves ordinary text unchanged", () => {
    expect(presentPayload("plain response", true)).toEqual({
      text: "plain response",
      beautifiable: false,
    });
  });
});
