/** Default public www API base (trailing slash). Override with PUBLIC_DEBRIX_API_BASE_URL. */
export const DEFAULT_DEBRIX_API_BASE_URL = 'https://api.debrix.io/www/'

/** Join base + path without double slashes. */
export function joinDebrixApiUrl(base: string, path: string): string {
  const normalizedBase = base.replace(/\/+$/, '') + '/'
  const normalizedPath = path.replace(/^\/+/, '')
  return `${normalizedBase}${normalizedPath}`
}
