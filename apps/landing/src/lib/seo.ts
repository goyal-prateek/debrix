import { siteConfig } from '@/config/site'
import debrixLogoLight from '@debrix/design-system/assets/debrix-logo-light.svg'

export type JsonLd = Record<string, unknown> | Record<string, unknown>[]

export function organizationJsonLd() {
  return {
    '@context': 'https://schema.org',
    '@type': 'Organization',
    '@id': `${siteConfig.siteUrl}/#organization`,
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
    '@id': `${siteConfig.siteUrl}/#website`,
    name: siteConfig.name,
    alternateName: siteConfig.alternateName,
    url: siteConfig.siteUrl,
    description: siteConfig.description,
    publisher: {
      '@id': `${siteConfig.siteUrl}/#organization`,
    },
  }
}

export function webPageJsonLd({
  name,
  description,
  pathname,
}: {
  name: string
  description: string
  pathname: string
}) {
  const url = new URL(pathname, siteConfig.siteUrl).toString()

  return {
    '@context': 'https://schema.org',
    '@type': 'WebPage',
    '@id': `${url}#webpage`,
    name,
    description,
    url,
    isPartOf: {
      '@id': `${siteConfig.siteUrl}/#website`,
    },
    about: {
      '@id': `${siteConfig.siteUrl}/#organization`,
    },
  }
}

export function techArticleJsonLd({
  headline,
  description,
  pathname,
}: {
  headline: string
  description: string
  pathname: string
}) {
  const url = new URL(pathname, siteConfig.siteUrl).toString()

  return {
    '@context': 'https://schema.org',
    '@type': 'TechArticle',
    '@id': `${url}#article`,
    headline,
    description,
    url,
    mainEntityOfPage: {
      '@id': `${url}#webpage`,
    },
    author: {
      '@id': `${siteConfig.siteUrl}/#organization`,
    },
    publisher: {
      '@id': `${siteConfig.siteUrl}/#organization`,
    },
  }
}

export function breadcrumbJsonLd(
  items: readonly { name: string; pathname: string }[],
) {
  return {
    '@context': 'https://schema.org',
    '@type': 'BreadcrumbList',
    itemListElement: items.map((item, index) => ({
      '@type': 'ListItem',
      position: index + 1,
      name: item.name,
      item: new URL(item.pathname, siteConfig.siteUrl).toString(),
    })),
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
