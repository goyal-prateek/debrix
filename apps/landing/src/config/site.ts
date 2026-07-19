/**
 * Central site metadata — update these values when cloning the template.
 * `site` in astro.config.mjs must match `siteUrl` for sitemap + canonicals.
 */
export const siteConfig = {
  name: 'Debrix',
  shortName: 'Debrix',
  description:
    'Debrix is the interactive debugger for AI agents.',
  siteUrl: 'https://debrix.dev',
  locale: 'en_US',
  twitterHandle: '@debrix',
  ogImage: '/og.svg',
  author: 'Debrix',
  links: {
    github: 'https://github.com/goyal-prateek/debrix',
    twitter: 'https://twitter.com/debrix',
  },
} as const

export const navLinks = [
  { label: 'Features', href: '/#features' },
  { label: 'FAQ', href: '/#faq' },
  { label: 'About', href: '/about' },
] as const
