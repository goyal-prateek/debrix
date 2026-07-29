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
pnpm --filter debrix-landing check:seo
```

Or from this directory after a root install:

```bash
pnpm dev
pnpm build
pnpm preview
pnpm lint
pnpm check:seo
```

`check:seo` runs after the static build and verifies the six public routes,
unique metadata, canonicals, index directives, social tags, JSON-LD, sitemap
coverage, internal links, heading count, and duplicate IDs.

## Public routes

- `/` — Interactive AI Agent Debugger
- `/guides` — AI agent debugging guide index
- `/guides/debug-ai-agent-tool-calls`
- `/guides/ai-agent-replay-and-tracing`
- `/early-access` — branded early-access information and inline waitlist
- `/about`

## Waitlist

The browser validates the signup with Zod, then posts directly to:

`{PUBLIC_DEBRIX_API_BASE_URL}waitlist` → default `https://api.debrix.io/www/waitlist`

Optional public build-time base URL override:

```bash
PUBLIC_DEBRIX_API_BASE_URL=https://api.debrix.io/www/
```

See `.env.example`.

## Deployment

Pull requests and pushes to `main` run lint and a production static build, but
they do not deploy. Production deploys only from immutable `landing-v*` tags:

```bash
git tag -a landing-v1.0.0 <commit> -m "Landing v1.0.0"
git push origin landing-v1.0.0
```

The tag workflow builds the tagged commit, uploads it to the private
`debrix-landing` S3 bucket through GitHub OIDC, and invalidates CloudFront.
To redeploy or roll back, manually run the workflow with an existing
`landing-v*` tag.

The canonical site is `https://debrix.io`; `https://www.debrix.io` redirects to
the matching apex path.

## Config

Update `astro.config.mjs` (`site`) and `src/config/site.ts` before production.
Messaging constants live in `src/config/messaging.ts`; guide summaries live in
`src/config/guides.ts`.
