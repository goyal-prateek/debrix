import { z } from "zod";

const API_ORIGIN =
  import.meta.env.VITE_ADMIN_API_URL ??
  (import.meta.env.DEV ? "http://localhost:8000" : "https://api.debrix.io");
const ADMIN_PREFIX = "/www/admin/v1";
export const MAX_ADMIN_RESPONSE_BYTES = 1024 * 1024;
const PUBLIC_AUTH_PATHS = new Set([
  "/auth/login",
  "/auth/email-sign-in/request",
  "/auth/email-sign-in/verify",
  "/auth/password-recovery/request",
  "/auth/password-recovery/verify",
  "/auth/password-recovery/complete",
  "/auth/email-link/verify",
]);

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly retryable = false,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

const ErrorEnvelopeSchema = z.object({
  error: z.object({
    code: z.string().min(1).max(128),
    message: z.string().min(1).max(512),
    retryable: z.boolean().optional(),
  }),
});

interface RequestOptions<T> extends Omit<RequestInit, "body"> {
  body?: unknown;
  mutation?: boolean;
  idempotencyKey?: string;
  schema?: z.ZodType<T>;
  signal?: AbortSignal;
}

export async function adminApi<T>(
  path: string,
  options: RequestOptions<T> = {},
): Promise<T> {
  const {
    body,
    idempotencyKey,
    mutation = false,
    schema,
    ...requestOptions
  } = options;
  const headers = new Headers(requestOptions.headers);
  if (mutation) {
    headers.set("X-Debrix-Admin", "1");
  }
  if (body !== undefined) {
    headers.set("Content-Type", "application/json");
  }
  if (idempotencyKey) {
    headers.set("Idempotency-Key", idempotencyKey);
  }
  const response = await fetch(`${API_ORIGIN}${ADMIN_PREFIX}${path}`, {
    ...requestOptions,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
    credentials: "include",
    cache: "no-store",
  });
  if (!response.ok) {
    let envelope: z.infer<typeof ErrorEnvelopeSchema> | null = null;
    try {
      const parsed = ErrorEnvelopeSchema.safeParse(
        await readBoundedJson(response),
      );
      envelope = parsed.success ? parsed.data : null;
    } catch {
      // The stable fallback below intentionally ignores untrusted upstream text.
    }
    const error = new ApiError(
      response.status,
      envelope?.error.code ?? "ADMIN_REQUEST_FAILED",
      envelope?.error.message ?? "The admin request could not be completed.",
      envelope?.error.retryable ?? false,
    );
    if (!PUBLIC_AUTH_PATHS.has(path) && typeof window !== "undefined") {
      if (
        response.status === 401 ||
        (response.status === 403 && error.code === "ADMIN_ACCESS_REQUIRED")
      ) {
        window.dispatchEvent(new Event("debrix-admin-session-expired"));
      } else if (
        response.status === 403 &&
        error.code === "ADMIN_OWNER_REQUIRED"
      ) {
        window.dispatchEvent(new Event("debrix-admin-session-changed"));
      }
    }
    throw error;
  }
  if (response.status === 204) {
    return undefined as T;
  }
  const payload = await readBoundedJson(response);
  if (!schema) {
    throw new ApiError(
      502,
      "ADMIN_RESPONSE_SCHEMA_REQUIRED",
      "The admin service returned an unverifiable response.",
    );
  }
  const parsed = schema.safeParse(payload);
  if (!parsed.success) {
    throw new ApiError(
      502,
      "ADMIN_RESPONSE_INVALID",
      "The admin service returned an invalid response.",
    );
  }
  return parsed.data;
}

export function createIdempotencyKey(scope: string): string {
  return `${scope}:${crypto.randomUUID()}`;
}

async function readBoundedJson(response: Response): Promise<unknown> {
  const declaredLength = response.headers.get("content-length");
  if (
    declaredLength &&
    /^\d+$/.test(declaredLength) &&
    Number(declaredLength) > MAX_ADMIN_RESPONSE_BYTES
  ) {
    throw responseTooLarge();
  }
  if (!response.body) {
    throw new ApiError(
      502,
      "ADMIN_RESPONSE_INVALID",
      "The admin service returned an invalid response.",
    );
  }
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.byteLength;
    if (total > MAX_ADMIN_RESPONSE_BYTES) {
      await reader.cancel();
      throw responseTooLarge();
    }
    chunks.push(value);
  }
  const bytes = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  try {
    return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
  } catch {
    throw new ApiError(
      502,
      "ADMIN_RESPONSE_INVALID",
      "The admin service returned an invalid response.",
    );
  }
}

function responseTooLarge(): ApiError {
  return new ApiError(
    502,
    "ADMIN_RESPONSE_TOO_LARGE",
    "The admin service returned an oversized response.",
  );
}
