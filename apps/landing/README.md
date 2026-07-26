# Debrix Landing

Marketing / landing site for Debrix (`apps/landing`).

## Stack

- Astro 7 + Vue 3 islands + TypeScript
- Tailwind CSS v4
- Fully static S3 + CloudFront hosting (no Astro server runtime)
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

The browser validates the signup with Zod, then posts directly to:

`{PUBLIC_DEBRIX_API_BASE_URL}waitlist` → default `https://api.debrix.io/www/waitlist`

Optional public build-time base URL override:

```bash
PUBLIC_DEBRIX_API_BASE_URL=https://api.debrix.io/www/
```

See `.env.example`.

## Deployment

Every pull request runs lint and a production static build. A successful push
to `main` uploads that exact build artifact to the private `debrix-landing` S3
bucket through GitHub OIDC, then invalidates CloudFront.

The canonical site is `https://debrix.io`; `https://www.debrix.io` redirects to
the matching apex path.

## Config

Update `astro.config.mjs` (`site`) and `src/config/site.ts` before production.
Messaging constants live in `src/config/messaging.ts`.
