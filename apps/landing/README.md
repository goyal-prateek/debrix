# Debrix Landing

Marketing / landing site for Debrix (`apps/landing`).

## Stack

- Astro 7 + Vue 3 islands + TypeScript
- Tailwind CSS v4
- `@astrojs/vercel` adapter (static pages + on-demand `/api/waitlist`)
- VeeValidate + Zod for waitlist form validation
- `@astrojs/sitemap` + SEO layout (canonical, OG, Twitter, JSON-LD)

## Commands

From the **repo root** (pnpm workspace):

```bash
pnpm install
pnpm dev:landing
pnpm build:landing
pnpm preview:landing
pnpm lint
```

Or from this directory after a root install:

```bash
pnpm dev
pnpm build
pnpm preview
pnpm lint
```

## Waitlist

`POST /api/waitlist` validates the signup with Zod, then forwards JSON to:

`{DEBRIX_API_BASE_URL}waitlist` → default `https://api.debrix.io/www/waitlist`

Optional base URL override (shared for future www API routes):

```bash
DEBRIX_API_BASE_URL=https://api.debrix.io/www/
```

See `.env.example`.

## Config

Update `astro.config.mjs` (`site`) and `src/config/site.ts` before production.
Messaging constants live in `src/config/messaging.ts`.
