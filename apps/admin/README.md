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
`SameSite=Strict` Debrix session cookie. A Supabase user can sign in only when
`app_metadata.role` is exactly `debrix-admin`.

## Route boundary

`/login` is the sole public route. Add every application route under a
`_authenticated` route file. `pnpm --filter debrix-admin test` enforces this
contract.

## Production release

Production deploys use immutable `admin-v*` tags through
`.github/workflows/deploy-admin.yml`. The bucket and CloudFront distribution
are separate from the landing site and are supplied through protected GitHub
environment variables.

Provisioning, the minimum cohort ledger, privacy-safe support, release and
feature rollback, account/device revocation, portal rollback, and recovery
escalation are documented in [OPERATIONS.md](./OPERATIONS.md).
