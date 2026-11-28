import { readFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const appRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const distRoot = path.join(appRoot, 'dist')
const siteUrl = 'https://debrix.io'

const pages = [
  {
    route: '/',
    file: 'index.html',
    title: 'Open-Source AI Agent Debugger | Debrix',
    canonical: `${siteUrl}/`,
  },
  {
    route: '/about',
    file: 'about/index.html',
    title: 'About | Debrix',
    canonical: `${siteUrl}/about`,
  },
  {
    route: '/guides',
    file: 'guides/index.html',
    title: 'AI Agent Debugging Guides | Debrix',
    canonical: `${siteUrl}/guides`,
  },
  {
    route: '/guides/debug-ai-agent-tool-calls',
    file: 'guides/debug-ai-agent-tool-calls/index.html',
    title: 'How to Debug AI Agent Tool Calls | Debrix',
    canonical: `${siteUrl}/guides/debug-ai-agent-tool-calls`,
  },
  {
    route: '/guides/ai-agent-replay-and-tracing',
    file: 'guides/ai-agent-replay-and-tracing/index.html',
    title: 'AI Agent Replay and Tracing Guide | Debrix',
    canonical: `${siteUrl}/guides/ai-agent-replay-and-tracing`,
  },
  {
    route: '/get-started',
    file: 'get-started/index.html',
    title: 'Get Started with the Debrix AI Agent Debugger | Debrix',
    canonical: `${siteUrl}/get-started`,
  },
  {
    route: '/privacy',
    file: 'privacy/index.html',
    title: 'Privacy | Debrix',
    canonical: `${siteUrl}/privacy`,
  },
]

function assert(condition, message) {
  if (!condition) throw new Error(message)
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

function tagText(html, tag) {
  const match = html.match(
    new RegExp(`<${tag}\\b[^>]*>([\\s\\S]*?)<\\/${tag}>`, 'i'),
  )
  return match?.[1]?.trim()
}

function metaContent(html, attribute, value) {
  const match = html.match(
    new RegExp(
      `<meta\\b[^>]*\\b${attribute}="${escapeRegExp(value)}"[^>]*\\bcontent="([^"]*)"[^>]*>`,
      'i',
    ),
  )
  return match?.[1]
}

function linkHref(html, rel) {
  const match = html.match(
    new RegExp(
      `<link\\b[^>]*\\brel="${escapeRegExp(rel)}"[^>]*\\bhref="([^"]*)"[^>]*>`,
      'i',
    ),
  )
  return match?.[1]
}

function normalizeRoute(pathname) {
  if (pathname === '/') return '/'
  return pathname.replace(/\/+$/, '')
}

function normalizeUrl(value) {
  const url = new URL(value, siteUrl)
  return `${url.origin}${normalizeRoute(url.pathname)}`
}

function jsonLdNodes(html, route) {
  const scripts = [
    ...html.matchAll(
      /<script\b[^>]*\btype="application\/ld\+json"[^>]*>([\s\S]*?)<\/script>/gi,
    ),
  ]
  assert(scripts.length > 0, `${route}: missing JSON-LD`)

  return scripts.flatMap((match, index) => {
    try {
      const value = JSON.parse(match[1])
      return Array.isArray(value) ? value : [value]
    } catch (error) {
      throw new Error(
        `${route}: JSON-LD script ${index + 1} is invalid: ${error.message}`,
      )
    }
  })
}

const builtPages = new Map()
for (const page of pages) {
  builtPages.set(
    page.route,
    await readFile(path.join(distRoot, page.file), 'utf8'),
  )
}

// Public pages must not retain the removed private-cohort signup flow.
for (const [route, html] of builtPages) {
  if (route !== '/privacy') {
    assert(!/join (?:the )?waitlist|invite-only|three months of pro|private cohort|desktop is gated/i.test(html), `${route}: obsolete private-cohort copy`)
  }
  assert(!/<form\b|data-waitlist/i.test(html), `${route}: obsolete signup form`)
}

const seenTitles = new Map()
const seenDescriptions = new Map()

for (const page of pages) {
  const html = builtPages.get(page.route)
  const title = tagText(html, 'title')
  const description = metaContent(html, 'name', 'description')
  const canonical = linkHref(html, 'canonical')
  const robots = metaContent(html, 'name', 'robots')

  assert(title === page.title, `${page.route}: unexpected title "${title}"`)
  assert(description, `${page.route}: missing meta description`)
  assert(
    canonical === page.canonical,
    `${page.route}: expected canonical ${page.canonical}, received ${canonical}`,
  )
  assert(
    robots === 'index, follow',
    `${page.route}: expected index, follow robots directive`,
  )
  assert(
    metaContent(html, 'property', 'og:title') === title,
    `${page.route}: Open Graph title does not match`,
  )
  assert(
    metaContent(html, 'property', 'og:description') === description,
    `${page.route}: Open Graph description does not match`,
  )
  assert(
    metaContent(html, 'property', 'og:url') === canonical,
    `${page.route}: Open Graph URL does not match`,
  )
  assert(
    metaContent(html, 'name', 'twitter:title') === title,
    `${page.route}: Twitter title does not match`,
  )
  assert(
    metaContent(html, 'name', 'twitter:description') === description,
    `${page.route}: Twitter description does not match`,
  )

  const h1Count = (html.match(/<h1\b/gi) ?? []).length
  assert(h1Count === 1, `${page.route}: expected one h1, found ${h1Count}`)

  assert(
    !seenTitles.has(title),
    `${page.route}: title duplicates ${seenTitles.get(title)}`,
  )
  assert(
    !seenDescriptions.has(description),
    `${page.route}: description duplicates ${seenDescriptions.get(description)}`,
  )
  seenTitles.set(title, page.route)
  seenDescriptions.set(description, page.route)

  const ids = [...html.matchAll(/\sid="([^"]+)"/gi)].map((match) => match[1])
  const duplicateIds = ids.filter((id, index) => ids.indexOf(id) !== index)
  assert(
    duplicateIds.length === 0,
    `${page.route}: duplicate IDs: ${[...new Set(duplicateIds)].join(', ')}`,
  )

  const nodes = jsonLdNodes(html, page.route)
  if (page.route === '/') {
    const website = nodes.find((node) => node['@type'] === 'WebSite')
    assert(website, '/: missing WebSite JSON-LD')
    assert(website.name === 'Debrix', '/: WebSite name must be Debrix')
    assert(
      website.alternateName === 'debrix.io',
      '/: WebSite alternateName must be debrix.io',
    )
  }
  if (page.route.startsWith('/guides/')) {
    assert(
      nodes.some((node) => node['@type'] === 'TechArticle'),
      `${page.route}: missing TechArticle JSON-LD`,
    )
    assert(
      nodes.some((node) => node['@type'] === 'BreadcrumbList'),
      `${page.route}: missing BreadcrumbList JSON-LD`,
    )
  }
  if (page.route === '/get-started') {
    assert(
      nodes.some((node) => node['@type'] === 'WebPage'),
      '/get-started: missing WebPage JSON-LD',
    )
    assert(
      !nodes.some((node) => ['Product', 'Offer'].includes(node['@type'])),
      '/get-started: must not emit Product or Offer JSON-LD',
    )
  }
}

for (const [sourceRoute, html] of builtPages) {
  const hrefs = [
    ...html.matchAll(/<a\b[^>]*\bhref="([^"]+)"[^>]*>/gi),
  ].map((match) => match[1])

  for (const href of hrefs) {
    if (!href.startsWith('/')) continue

    const url = new URL(href, siteUrl)
    const targetRoute = normalizeRoute(url.pathname)
    const targetHtml = builtPages.get(targetRoute)
    assert(
      targetHtml,
      `${sourceRoute}: internal link ${href} has no generated route`,
    )

    if (url.hash) {
      const id = decodeURIComponent(url.hash.slice(1))
      assert(
        targetHtml.includes(`id="${id}"`),
        `${sourceRoute}: internal link ${href} has no matching target ID`,
      )
    }
  }
}

const sitemapIndex = await readFile(
  path.join(distRoot, 'sitemap-index.xml'),
  'utf8',
)
const sitemapFiles = [
  ...sitemapIndex.matchAll(/<loc>[^<]*\/([^/]+\.xml)<\/loc>/g),
].map((match) => match[1])
assert(sitemapFiles.length > 0, 'sitemap-index.xml contains no sitemap files')

const sitemapXml = (
  await Promise.all(
    sitemapFiles.map((file) => readFile(path.join(distRoot, file), 'utf8')),
  )
).join('\n')
const sitemapUrls = new Set(
  [...sitemapXml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) =>
    normalizeUrl(match[1]),
  ),
)

for (const page of pages) {
  assert(
    sitemapUrls.has(normalizeUrl(page.canonical)),
    `sitemap: missing ${page.canonical}`,
  )
}
assert(
  sitemapUrls.size === pages.length,
  `sitemap: expected ${pages.length} URLs, found ${sitemapUrls.size}`,
)

console.log(`SEO checks passed for ${pages.length} generated pages.`)
