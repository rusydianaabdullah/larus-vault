// Theme: 'system' | 'light' | 'dark'. Stored per device; applied before the app mounts (no flash).
const media = matchMedia('(prefers-color-scheme: dark)')

export const getTheme = () => localStorage.getItem('lv-theme') || 'system'

export function applyTheme(theme = getTheme()) {
  localStorage.setItem('lv-theme', theme)
  const dark = theme === 'dark' || (theme === 'system' && media.matches)
  document.documentElement.dataset.theme = dark ? 'dark' : 'light'
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', dark ? '#0b1220' : '#f1f5f9')
}

// Font size: per device, in px of the base size.
export const FONT_MIN = 11, FONT_MAX = 22
export const getFontSize = () => Number(localStorage.getItem('lv-font-size')) || 14
export function applyFontSize(px = getFontSize()) {
  px = Math.min(FONT_MAX, Math.max(FONT_MIN, px))
  localStorage.setItem('lv-font-size', String(px))
  document.documentElement.style.setProperty('--fs', `${px}px`)
  return px
}

media.addEventListener('change', () => getTheme() === 'system' && applyTheme('system'))

/** Safe link for a stored domain: only http(s), never javascript: or data: URLs. */
export function domainUrl(domain) {
  const d = (domain || '').trim()
  if (!d) return null
  try {
    const url = new URL(/^[a-z][a-z0-9+.-]*:/i.test(d) ? d : `https://${d}`)
    return url.protocol === 'https:' || url.protocol === 'http:' ? url.href : null
  } catch {
    return null
  }
}
