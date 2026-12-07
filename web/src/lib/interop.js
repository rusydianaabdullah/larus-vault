// Conversions between Larus vaults and other password managers' file formats.
import { folderPath } from './folders.js'

const USER_KEY = /^(user(name)?|login|e-?mail)$/i
const PASS_KEY = /^(pass(word)?|pwd)$/i
const TOTP_KEY = /^(totp|otp|2fa)$/i

/** Username/password: the dedicated fields first, else a matching additional item (older vaults). */
export function basics(v) {
  const extras = [...v.items]
  const take = (field, re) => {
    if (v[field]) return v[field]
    const i = extras.findIndex((it) => re.test(it.key.trim()))
    return i < 0 ? '' : extras.splice(i, 1)[0].value
  }
  const username = take('username', USER_KEY)
  const password = take('password', PASS_KEY)
  const ti = extras.findIndex((it) => TOTP_KEY.test(it.key.trim()))
  const totp = ti < 0 ? '' : extras.splice(ti, 1)[0].value
  return { username, password, totp, extras }
}

export function siteUrl(domain) {
  const d = (domain || '').trim()
  if (!d) return ''
  return /^[a-z][a-z0-9+.-]*:\/\//i.test(d) ? d : `https://${d}`
}

const itemName = (it) => [it.label, it.key].map((s) => s.trim()).filter(Boolean).join(' / ') || 'field'

/** Remark plus additional items as readable lines, for formats that only have a notes field. */
function notesWithExtras(remark, extras) {
  const lines = extras.map((it) => `${itemName(it)}: ${it.value}`)
  return [remark, lines.length ? `— Additional —\n${lines.join('\n')}` : ''].filter(Boolean).join('\n\n')
}

function csv(rows) {
  const cell = (v) => `"${String(v ?? '').replace(/"/g, '""')}"`
  return rows.map((r) => r.map(cell).join(',')).join('\r\n') + '\r\n'
}

export function toAppleCsv(vaults) {
  return csv([
    ['Title', 'URL', 'Username', 'Password', 'Notes', 'OTPAuth'],
    ...vaults.map((v) => {
      const b = basics(v)
      return [v.name, siteUrl(v.domain), b.username, b.password, notesWithExtras(v.remark, b.extras), b.totp.startsWith('otpauth://') ? b.totp : '']
    }),
  ])
}

export function toGoogleCsv(vaults) {
  return csv([
    ['name', 'url', 'username', 'password', 'note'],
    ...vaults.map((v) => {
      const b = basics(v)
      const extras = b.totp ? [...b.extras, { label: '', key: 'totp', value: b.totp }] : b.extras
      return [v.name, siteUrl(v.domain), b.username, b.password, notesWithExtras(v.remark, extras)]
    }),
  ])
}

/** Bitwarden unencrypted export structure (encrypt it with encryptBitwarden). */
export function toBitwarden(vaults, folders) {
  const used = new Set(vaults.map((v) => v.folderId).filter(Boolean))
  const bwFolders = folders.filter((f) => used.has(f.id)).map((f) => ({ id: crypto.randomUUID(), larusId: f.id, name: folderPath(folders, f.id).replace(/ \/ /g, '/') }))
  const idOf = new Map(bwFolders.map((f) => [f.larusId, f.id]))
  return {
    encrypted: false,
    folders: bwFolders.map(({ id, name }) => ({ id, name })),
    items: vaults.map((v) => {
      const b = basics(v)
      const url = siteUrl(v.domain)
      return {
        id: crypto.randomUUID(),
        organizationId: null,
        folderId: idOf.get(v.folderId) || null,
        type: 1,
        reprompt: 0,
        name: v.name,
        notes: v.remark || null,
        favorite: false,
        // Additional items become hidden custom fields (type 1), so they stay secret in Bitwarden too.
        fields: b.extras.map((it) => ({ name: itemName(it), value: it.value, type: 1, linkedId: null })),
        login: { uris: url ? [{ match: null, uri: url }] : [], username: b.username || null, password: b.password || null, totp: b.totp || null },
        collectionIds: null,
      }
    }),
  }
}

function host(uri) {
  try {
    return new URL(uri.includes('://') ? uri : `https://${uri}`).hostname
  } catch {
    return ''
  }
}

const palette = ['#0284c7', '#16a34a', '#d97706', '#dc2626', '#7c3aed', '#db2777', '#0d9488', '#64748b']

/** Bitwarden export -> Larus { folders, vaults } (nested "A/B" folder names become a tree). */
export function fromBitwarden(data) {
  const folders = []
  const byPath = new Map()
  const ensure = (path) => {
    if (byPath.has(path)) return byPath.get(path)
    const cut = path.lastIndexOf('/')
    const parentRef = cut > 0 ? ensure(path.slice(0, cut)) : ''
    const ref = `path:${path}`
    folders.push({ ref, parentRef, name: path.slice(cut + 1), color: palette[folders.length % palette.length] })
    byPath.set(path, ref)
    return ref
  }
  const refOf = new Map((data.folders || []).map((f) => [f.id, ensure(f.name.replace(/^\/+|\/+$/g, '') || 'Folder')]))
  const vaults = (data.items || []).map((it) => {
    const items = []
    const add = (label, key, value) => value !== null && value !== undefined && value !== '' && items.push({ label, key, value: String(value) })
    const uris = it.login?.uris || []
    if (it.login) {
      add('login', 'totp', it.login.totp)
      uris.slice(1).forEach((u, i) => add('login', `uri${i + 2}`, u.uri))
    }
    if (it.card) for (const [k, v] of Object.entries(it.card)) add('card', k, v)
    if (it.identity) for (const [k, v] of Object.entries(it.identity)) add('identity', k, v)
    for (const f of it.fields || []) {
      const [label, key] = f.name?.includes(' / ') ? f.name.split(' / ', 2) : ['field', f.name || 'field']
      add(label, key, f.value)
    }
    const first = uris[0]?.uri || ''
    return {
      folderRef: refOf.get(it.folderId) || '',
      archived: false,
      name: it.name || 'Untitled',
      username: it.login?.username || '',
      password: it.login?.password || '',
      domain: first.startsWith('http') ? host(first) : first,
      remark: it.notes || '',
      items,
    }
  })
  return { folders, vaults }
}
