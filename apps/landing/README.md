# Debrix Landing

Marketing / landing site for Debrix (`apps/landing`).

Based on the [landing-page-template](https://github.com/goyal-prateek/landing-page-template) (Astro + Vue).

## Stack

- Astro 7 + Vue 3 islands + TypeScript
- Tailwind CSS v4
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

Update `astro.config.mjs` (`site`) and `src/config/site.ts` before production.
