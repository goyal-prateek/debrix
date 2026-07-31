import { afterEach, describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { adminApi, ApiError, MAX_ADMIN_RESPONSE_BYTES } from "@/lib/api";

const PayloadSchema = z.object({
  value: z.string(),
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("admin API response boundary", () => {
  it("accepts a bounded response only after runtime validation", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      Response.json({
        value: "accepted",
        additiveField: "ignored",
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    await expect(adminApi("/test", { schema: PayloadSchema })).resolves.toEqual(
      { value: "accepted" },
    );
    expect(fetchMock).toHaveBeenCalledOnce();
  });

  it("fails closed when a success response violates its schema", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(Response.json({ value: 42 })),
    );

    await expect(
      adminApi("/test", { schema: PayloadSchema }),
    ).rejects.toMatchObject({
      code: "ADMIN_RESPONSE_INVALID",
      status: 502,
    });
  });

  it("rejects declared and streamed bodies above the byte limit", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response("{}", {
          headers: {
            "Content-Length": String(MAX_ADMIN_RESPONSE_BYTES + 1),
          },
        }),
      ),
    );
    await expect(
      adminApi("/test", { schema: PayloadSchema }),
    ).rejects.toMatchObject({
      code: "ADMIN_RESPONSE_TOO_LARGE",
    });

    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(
          new Response(`"${"x".repeat(MAX_ADMIN_RESPONSE_BYTES)}"`),
        ),
    );
    await expect(
      adminApi("/test", { schema: z.string() }),
    ).rejects.toMatchObject({
      code: "ADMIN_RESPONSE_TOO_LARGE",
    });
  });

  it("never exposes an invalid upstream error body", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(
          new Response("private upstream detail", { status: 500 }),
        ),
    );

    try {
      await adminApi("/test", { schema: PayloadSchema });
      throw new Error("expected adminApi to reject");
    } catch (error) {
      expect(error).toBeInstanceOf(ApiError);
      expect(error).toMatchObject({
        code: "ADMIN_REQUEST_FAILED",
        message: "The admin request could not be completed.",
      });
      expect(String(error)).not.toContain("private upstream detail");
    }
  });

  it("does not treat public recovery rejection as an expired admin session", async () => {
    const dispatchEvent = vi.fn();
    vi.stubGlobal("window", { dispatchEvent });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        Response.json(
          {
            error: {
              code: "ADMIN_RECOVERY_INVALID_OR_EXPIRED",
              message: "The password recovery session is invalid or expired.",
            },
          },
          { status: 401 },
        ),
      ),
    );

    await expect(
      adminApi("/auth/password-recovery/complete", {
        method: "POST",
        mutation: true,
        schema: PayloadSchema,
        body: { password: "not logged" },
      }),
    ).rejects.toMatchObject({ status: 401 });
    expect(dispatchEvent).not.toHaveBeenCalled();

    await expect(
      adminApi("/protected", { schema: PayloadSchema }),
    ).rejects.toMatchObject({ status: 401 });
    expect(dispatchEvent).toHaveBeenCalledOnce();
  });

  it("distinguishes terminated access, owner changes, and contextual forbidden errors", async () => {
    const dispatchEvent = vi.fn();
    vi.stubGlobal("window", { dispatchEvent });
    const forbidden = (code: string) =>
      Response.json(
        { error: { code, message: "Forbidden." } },
        { status: 403 },
      );
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(forbidden("ADMIN_ACCESS_REQUIRED"))
      .mockResolvedValueOnce(forbidden("ADMIN_OWNER_REQUIRED"))
      .mockResolvedValueOnce(forbidden("ADMIN_ORIGIN_REJECTED"));
    vi.stubGlobal("fetch", fetchMock);

    await expect(
      adminApi("/protected", { schema: PayloadSchema }),
    ).rejects.toBeInstanceOf(ApiError);
    expect(dispatchEvent.mock.calls[0]?.[0]).toMatchObject({
      type: "debrix-admin-session-expired",
    });

    await expect(
      adminApi("/admins", { schema: PayloadSchema }),
    ).rejects.toBeInstanceOf(ApiError);
    expect(dispatchEvent.mock.calls[1]?.[0]).toMatchObject({
      type: "debrix-admin-session-changed",
    });

    await expect(
      adminApi("/protected", { schema: PayloadSchema }),
    ).rejects.toBeInstanceOf(ApiError);
    expect(dispatchEvent).toHaveBeenCalledTimes(2);
  });
});
