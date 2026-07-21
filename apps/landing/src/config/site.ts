/**
 * Central site metadata — update these values when cloning the template.
 * `site` in astro.config.mjs must match `siteUrl` for sitemap + canonicals.
 */
export const siteConfig = {
  name: 'Debrix',
  shortName: 'Debrix',
  homeTitle: 'Interactive AI Agent Debugger',
  description:
    'Debrix is a local-first AI agent debugger for controlled failure investigation. Freeze evidence, compare branches, and verify the real fix with no overrides.',
  siteUrl: 'https://debrix.dev',
  locale: 'en_US',
  twitterHandle: '@debrixdotio',
  ogImage: '/og.png',
  ogImageAlt: 'Debrix — freeze the run, compare the branch, verify the fix',
  ogImageWidth: 1200,
  ogImageHeight: 630,
  author: 'Debrix',
  links: {
    githubPlugin: 'https://github.com/goyal-prateek/debrix-plugin',
    githubSdk: 'https://github.com/goyal-prateek/debrix-sdk',
    /** Prefer plugin repo as the primary GitHub link in chrome */
    github: 'https://github.com/goyal-prateek/debrix-plugin',
    twitter: 'https://x.com/debrixdotio',
    pypi: 'https://pypi.org/project/debrix/',
  },
} as const

export const navLinks = [
  { label: 'How it works', href: '/#loop' },
  { label: 'For builders', href: '/#builders' },
  { label: 'Early access', href: '/#early-access' },
  { label: 'FAQ', href: '/#faq' },
  { label: 'About', href: '/about' },
] as const
