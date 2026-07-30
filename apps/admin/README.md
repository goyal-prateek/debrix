# Debrix Admin

Private cohort-operations portal for invitation links and waitlist management.

## Local development

```bash
cp apps/admin/.env.example apps/admin/.env.local
pnpm install
pnpm dev:admin
```

The API must allow `http://localhost:5174` as an admin origin. Authentication is
server-owned: the browser receives only the `Secure`, `HttpOnly`,
`SameSite=Strict` Debrix session cookie. Supabase authenticates identity only.
Mongo is the sole source for `debrix-admin`, `OWNER | ADMIN`, and lifecycle
state; provider metadata never grants or revokes access.

## Route boundary

`/login`, `/forgot-password`, `/auth/confirm`, and `/reset-password` are the
only public routes. Add every application route under a `_authenticated` route
file. `/administrators` additionally requires an owner session.
`pnpm --filter debrix-admin test` enforces the public boundary.

## Production release

Production deploys use immutable `admin-v*` tags through
`.github/workflows/deploy-admin.yml`. The bucket and CloudFront distribution
are separate from the landing site and are supplied through protected GitHub
environment variables.

Provisioning, the minimum cohort ledger, privacy-safe support, release and
feature rollback, account/device revocation, portal rollback, and recovery
escalation are documented in [OPERATIONS.md](./OPERATIONS.md).
