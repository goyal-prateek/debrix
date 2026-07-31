import { beforeEach, describe, expect, it, vi } from "vitest";

const { save, writeTextFile } = vi.hoisted(() => ({
  save: vi.fn(),
  writeTextFile: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({ save }));
vi.mock("@tauri-apps/plugin-fs", () => ({ writeTextFile }));

import { saveJsonFile } from "./download";

describe("saveJsonFile", () => {
  const audit = { schema: "debrix.failure-audit.v1" };

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("writes JSON to the path chosen in the native save dialog", async () => {
    save.mockResolvedValue("/tmp/audit.json");

    await expect(saveJsonFile(audit, "audit.json")).resolves.toBe("saved");

    expect(save).toHaveBeenCalledWith({
      defaultPath: "audit.json",
      filters: [{ name: "JSON", extensions: ["json"] }],
      title: "Save JSON export",
    });
    expect(writeTextFile).toHaveBeenCalledWith(
      "/tmp/audit.json",
      `${JSON.stringify(audit, null, 2)}\n`,
    );
  });

  it("does not write a file when the save dialog is cancelled", async () => {
    save.mockResolvedValue(null);

    await expect(saveJsonFile(audit, "audit.json")).resolves.toBe("cancelled");
    expect(writeTextFile).not.toHaveBeenCalled();
  });
});
