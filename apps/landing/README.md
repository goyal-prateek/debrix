# Debrix Landing

Marketing / landing site for Debrix (`apps/landing`).

## Stack

- Astro 7 + Vue 3 islands + TypeScript
- Tailwind CSS v4
- Fully static S3 + CloudFront hosting (no Astro server runtime)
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

`check:seo` runs after the static build and verifies the seven public routes,
unique metadata, canonicals, index directives, social tags, JSON-LD, sitemap
coverage, internal links, heading count, and duplicate IDs.

## Public routes

- `/` — Interactive AI Agent Debugger
- `/guides` — AI agent debugging guide index
- `/guides/debug-ai-agent-tool-calls`
- `/guides/ai-agent-replay-and-tracing`
- `/get-started` — desktop, Python SDK, and IDE setup
- `/privacy` — local evidence and optional telemetry
- `/early-access` — static redirect to `/get-started`
- `/about`

## Open-source messaging

The hero, header, footer, and page CTAs link to `/get-started`. Source and setup
links are configured in `src/config/site.ts`. There are no signup forms or
hosted API calls. No environment variables are required.

These changes are prepared locally for an open-source release. Do not deploy
or change repository visibility until the maintainer requests it. The source
links will only be accessible to authorized collaborators while the repo is private.

## Deployment

Pull requests and pushes to `main` run lint and a production static build, but
they do not deploy. Production deploys only from immutable `landing-v*` tags:

```bash
git tag -a landing-v1.0.0 <commit> -m "Landing v1.0.0"
git push origin landing-v1.0.0
```

The tag workflow builds the tagged commit, uploads it to the private
`debrix-landing` S3 bucket using the configured AWS credentials, and invalidates CloudFront.
To redeploy or roll back, manually run the workflow with an existing
`landing-v*` tag.

The canonical site is `https://debrix.io`; `https://www.debrix.io` redirects to
the matching apex path.

## Config

Update `astro.config.mjs` (`site`) and `src/config/site.ts` before production.
Messaging constants live in `src/config/messaging.ts`; guide summaries live in
`src/config/guides.ts`.
