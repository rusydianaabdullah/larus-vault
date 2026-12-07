import { api, publicApi, refresh, setAuth, clearAuth, setExpiredHandler } from './api.js'
import {
  deriveKeys, decryptBytes, importUserKey, encryptJSON, decryptJSON, encryptText, decryptText,
  rememberUserKey, recallUserKey, forgetUserKey,
} from './crypto.js'

export const app = $state({
  phase: 'loading', // loading | login | unlock | app
  needsSetup: false,
  mail: false,
  user: null,
  protectedKey: '',
  userKey: null,
  folders: [],
  vaults: [],
  toast: null,
  confirm: null,
})

/** Styled confirm popup. Resolves true when the user confirms. */
export function ask({ title, message, confirmLabel, danger = false }) {
  app.confirm?.resolve(false)
  return new Promise((resolve) => {
    app.confirm = { title, message, confirmLabel, danger, resolve: (v) => { app.confirm = null; resolve(v) } }
  })
}

let toastTimer
export function toast(message, kind = 'ok') {
  app.toast = { message, kind }
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => (app.toast = null), 3500)
}

function resetState(phase = 'login') {
  Object.assign(app, { phase, user: null, protectedKey: '', userKey: null, folders: [], vaults: [] })
}

setExpiredHandler(() => {
  if (app.phase === 'app' || app.phase === 'unlock') {
    forgetUserKey()
    resetState()
    toast('Session expired, please sign in again', 'warn')
  }
})

export async function boot() {
  try {
    const status = await publicApi('GET', '/api/auth/status')
    app.needsSetup = status.needsSetup
    app.mail = status.mail
  } catch {
    /* offline: try the session anyway */
  }
  try {
    const data = await refresh()
    app.user = data.user
    app.protectedKey = data.protectedKey
    lastSessionKey = data.sessionKey
    const key = await recallUserKey(data.user.id, data.sessionKey)
    if (key) return enter(key)
    app.phase = 'unlock'
  } catch {
    resetState()
  }
}

async function unwrapUserKey(username, password, protectedKey) {
  const pre = await publicApi('POST', '/api/auth/prelogin', { username })
  const { authKey, wrapKey } = await deriveKeys(password, pre.salt, pre.iter)
  return { authKey, unwrap: () => decryptBytes(wrapKey, protectedKey) }
}

export async function login(username, password, remember) {
  const pre = await publicApi('POST', '/api/auth/prelogin', { username })
  const { authKey, wrapKey } = await deriveKeys(password, pre.salt, pre.iter)
  const data = await publicApi('POST', '/api/auth/login', { username, authKey, remember })
  setAuth(data)
  app.user = data.user
  app.protectedKey = data.protectedKey
  const raw = await decryptBytes(wrapKey, data.protectedKey)
  await rememberUserKey(data.user.id, raw, data.sessionKey)
  const key = await importUserKey(raw)
  raw.fill(0)
  await enter(key)
}

let lastSessionKey = ''

export async function unlock(password) {
  const { unwrap } = await unwrapUserKey(app.user.username, password, app.protectedKey)
  let raw
  try {
    raw = await unwrap()
  } catch {
    throw new Error('Wrong password')
  }
  await rememberUserKey(app.user.id, raw, lastSessionKey)
  const key = await importUserKey(raw)
  raw.fill(0)
  await enter(key)
}

/** Re-derives the raw user key from the current password (needed to re-wrap it). */
export async function rawKeyFromPassword(password) {
  const { authKey, unwrap } = await unwrapUserKey(app.user.username, password, app.protectedKey)
  try {
    return { authKey, raw: await unwrap() }
  } catch {
    throw new Error('Current password is wrong')
  }
}

async function enter(key) {
  app.userKey = key
  await loadData()
  app.phase = 'app'
}

export async function logout() {
  await publicApi('POST', '/api/auth/logout').catch(() => {})
  await forgetUserKey()
  clearAuth()
  resetState()
}

export async function loadData() {
  const [folders, vaults] = await Promise.all([api('GET', '/api/folders'), api('GET', '/api/vaults')])
  const key = app.userKey
  app.folders = await Promise.all(
    folders.map(async (f) => ({ ...f, name: await decryptText(key, f.name).catch(() => '⚠ unreadable') })),
  )
  app.vaults = await Promise.all(
    vaults.map(async (v) => {
      let data
      try {
        data = await decryptJSON(key, v.data)
      } catch {
        data = { name: '⚠ unreadable', username: '', password: '', domain: '', remark: '', items: [] }
      }
      return { ...v, data: undefined, name: data.name || '', username: data.username || '', password: data.password || '', domain: data.domain || '', remark: data.remark || '', items: data.items || [] }
    }),
  )
}

export const vaultPayload = (v) => ({ name: v.name, username: v.username || '', password: v.password || '', domain: v.domain, remark: v.remark, items: v.items })

export async function saveVault(v) {
  const body = { folderId: v.folderId ?? null, data: await encryptJSON(app.userKey, vaultPayload(v)) }
  if (v.id) await api('PUT', `/api/vaults/${v.id}`, body)
  else await api('POST', '/api/vaults', body)
  await loadData()
}

export async function setVaultState(id, state) {
  await api('POST', `/api/vaults/${id}/state`, state)
  await loadData()
}

/** Apply one state change to many vaults, then reload once. */
export async function bulkVaults(ids, state) {
  await Promise.all(ids.map((id) => (state === 'delete' ? api('DELETE', `/api/vaults/${id}`) : api('POST', `/api/vaults/${id}/state`, state))))
  await loadData()
}

export async function deleteVault(id) {
  await api('DELETE', `/api/vaults/${id}`)
  await loadData()
}

export async function emptyTrash() {
  await api('DELETE', '/api/trash')
  await loadData()
}

export async function saveFolder(f) {
  const body = { name: await encryptText(app.userKey, f.name), color: f.color, parentId: f.parentId ?? null }
  if (f.id) await api('PUT', `/api/folders/${f.id}`, body)
  else await api('POST', '/api/folders', body)
  await loadData()
}

export async function deleteFolder(id) {
  await api('DELETE', `/api/folders/${id}`)
  await loadData()
}

export async function copyText(text) {
  await navigator.clipboard.writeText(text)
  toast('Copied. Clipboard clears in 30s')
  setTimeout(async () => {
    try {
      if ((await navigator.clipboard.readText()) === text) await navigator.clipboard.writeText('')
    } catch {
      /* page not focused: cannot read clipboard */
    }
  }, 30000)
}
