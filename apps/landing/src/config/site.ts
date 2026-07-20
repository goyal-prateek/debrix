/**
 * Central site metadata — update these values when cloning the template.
 * `site` in astro.config.mjs must match `siteUrl` for sitemap + canonicals.
 */
export const siteConfig = {
  name: 'Debrix',
  shortName: 'Debrix',
  description:
    'Debrix is the interactive debugger for AI agents. Inspect runs, mock tools, replay history, and fix failures with your IDE.',
  siteUrl: 'https://debrix.dev',
  locale: 'en_US',
  twitterHandle: '@debrixdotio',
  ogImage: '/og.svg',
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
  { label: 'Early access', href: '/#early-access' },
  { label: 'FAQ', href: '/#faq' },
  { label: 'About', href: '/about' },
] as const
