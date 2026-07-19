import type { APIRoute } from 'astro'
import {
  DEFAULT_DEBRIX_API_BASE_URL,
  joinDebrixApiUrl,
} from '@/lib/debrix-api'
import { toWaitlistPayload, waitlistSchema } from '@/lib/waitlist-schema'

export const prerender = false

export const POST: APIRoute = async ({ request }) => {
  let body: unknown
  try {
    body = await request.json()
  } catch {
    return json({ ok: false, error: 'Invalid request body.' }, 400)
  }

  const parsed = waitlistSchema.safeParse(body)
  if (!parsed.success) {
    const first = parsed.error.issues[0]
    return json(
      {
        ok: false,
        error: first?.message ?? 'Please check the form and try again.',
        fieldErrors: Object.fromEntries(
          parsed.error.issues.map((issue) => [
            issue.path.join('.') || '_form',
            issue.message,
          ]),
        ),
      },
      400,
    )
  }

  const payload = toWaitlistPayload(parsed.data)
  const base =
    (import.meta.env.DEBRIX_API_BASE_URL as string | undefined)?.trim() ||
    DEFAULT_DEBRIX_API_BASE_URL
  const upstreamUrl = joinDebrixApiUrl(base, 'waitlist')

  try {
    const upstream = await fetch(upstreamUrl, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
      },
      body: JSON.stringify(payload),
    })

    if (!upstream.ok) {
      const upstreamBody = (await upstream.json().catch(() => ({}))) as {
        error?: string
        message?: string
        detail?: string
      }
      const error =
        upstreamBody.error ||
        upstreamBody.message ||
        upstreamBody.detail ||
        'Could not join the waitlist. Please try again shortly.'

      // Pass through client-facing upstream statuses (e.g. 409 already joined);
      // map unexpected upstream failures to 502.
      const status =
        upstream.status >= 400 && upstream.status < 500 ? upstream.status : 502

      return json({ ok: false, error }, status)
    }

    return json({ ok: true }, 200)
  } catch {
    return json(
      {
        ok: false,
        error: 'Could not join the waitlist. Please try again shortly.',
      },
      502,
    )
  }
}

function json(data: Record<string, unknown>, status: number) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}
