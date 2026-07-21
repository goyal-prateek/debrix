import { siteConfig } from '@/config/site'
import debrixLogoLight from '@debrix/design-system/assets/debrix-logo-light.svg'

export type JsonLd = Record<string, unknown> | Record<string, unknown>[]

export function organizationJsonLd() {
  return {
    '@context': 'https://schema.org',
    '@type': 'Organization',
    name: siteConfig.name,
    url: siteConfig.siteUrl,
    logo: new URL(debrixLogoLight.src, siteConfig.siteUrl).toString(),
    sameAs: [
      siteConfig.links.githubPlugin,
      siteConfig.links.githubSdk,
      siteConfig.links.twitter,
    ].filter(Boolean),
  }
}

export function websiteJsonLd() {
  return {
    '@context': 'https://schema.org',
    '@type': 'WebSite',
    name: siteConfig.name,
    url: siteConfig.siteUrl,
    description: siteConfig.description,
  }
}

export function faqJsonLd(
  items: readonly { question: string; answer: string }[],
) {
  return {
    '@context': 'https://schema.org',
    '@type': 'FAQPage',
    mainEntity: items.map((item) => ({
      '@type': 'Question',
      name: item.question,
      acceptedAnswer: {
        '@type': 'Answer',
        text: item.answer,
      },
    })),
  }
}

export function serializeJsonLd(data: JsonLd) {
  return JSON.stringify(data).replace(/</g, '\\u003c')
}
