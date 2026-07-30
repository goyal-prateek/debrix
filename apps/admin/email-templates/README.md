# Debrix transactional email templates

The production templates are provider-managed and versioned by Supabase and
Resend. This file records the reviewed contract that must stay aligned with
those provider versions.

| Provider template | Subject | Required proof/action |
| --- | --- | --- |
| Supabase **Magic link or OTP** | `Your Debrix sign-in code` | `{{ .Token }}` plus the Debrix `SIGN_IN` token-hash link |
| Supabase **Reset password** | `Reset your Debrix Admin password` | `{{ .Token }}` plus the Debrix `PASSWORD_RECOVERY` token-hash link |
| Supabase **Invite user** | `You’re invited to Debrix Admin` | `{{ .Token }}` plus the Debrix `ADMIN_INVITE` token-hash link |
| Resend alias `waitlist-confirmation` | `You're on the Debrix early-access list` | Link to `https://debrix.io` |

All four templates use table-based layout, inline styles, system fonts, and
the immutable public brand asset:

`https://admin.debrix.io/assets/email/debrix-icon-v1.png`

The object lives in the private, versioned admin S3 bucket and is served only
through the existing CloudFront OAC distribution. Before publishing a template,
verify that URL returns `200`, `Content-Type: image/png`, and
`Cache-Control: public,max-age=31536000,immutable`.

Never overwrite a published brand-asset version. Add `v2`, update this contract,
verify the provider draft, send a test delivery, and then publish. Keep OTPs,
token hashes, confirmation URLs, and test-recipient addresses out of
screenshots, commits, issues, Notion, and chat.
