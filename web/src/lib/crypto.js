// All vault encryption happens here, in the browser. The server only ever sees ciphertext
// and an auth key derived from (but not revealing) the password.
const subtle = crypto.subtle
const enc = new TextEncoder()
const dec = new TextDecoder()

export const KDF_ITER = 600000

export function b64(buf) {
  const bytes = new Uint8Array(buf)
  let s = ''
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(s)
}
export const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0))
export const randomBytes = (n) => crypto.getRandomValues(new Uint8Array(n))

async function hkdf(baseBits, info, usage) {
  const base = await subtle.importKey('raw', baseBits, 'HKDF', false, ['deriveKey', 'deriveBits'])
  const params = { name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(32), info: enc.encode(info) }
  if (usage === 'bits') return new Uint8Array(await subtle.deriveBits(params, base, 256))
  return subtle.deriveKey(params, base, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
}

async function pbkdf2(password, salt, iter) {
  const base = await subtle.importKey('raw', enc.encode(password.normalize('NFKC')), 'PBKDF2', false, ['deriveBits'])
  return new Uint8Array(await subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: iter }, base, 256))
}

/** Password -> { authKey (sent to server), wrapKey (never leaves the browser) } */
export async function deriveKeys(password, saltB64, iter) {
  const master = await pbkdf2(password, unb64(saltB64), iter)
  const authKey = b64(await hkdf(master, 'larus-vault/auth', 'bits'))
  const wrapKey = await hkdf(master, 'larus-vault/wrap')
  master.fill(0)
  return { authKey, wrapKey }
}

export async function encryptBytes(key, bytes) {
  const iv = randomBytes(12)
  const ct = await subtle.encrypt({ name: 'AES-GCM', iv }, key, bytes)
  return `v1.${b64(iv)}.${b64(ct)}`
}

export async function decryptBytes(key, payload) {
  const [version, iv, ct] = String(payload).split('.')
  if (version !== 'v1') throw new Error('Unsupported ciphertext')
  return new Uint8Array(await subtle.decrypt({ name: 'AES-GCM', iv: unb64(iv) }, key, unb64(ct)))
}

export const encryptText = (key, text) => encryptBytes(key, enc.encode(text))
export const decryptText = async (key, payload) => dec.decode(await decryptBytes(key, payload))
export const encryptJSON = (key, obj) => encryptText(key, JSON.stringify(obj))
export const decryptJSON = async (key, payload) => JSON.parse(await decryptText(key, payload))

export const importUserKey = (raw) => subtle.importKey('raw', raw, 'AES-GCM', false, ['encrypt', 'decrypt'])

// ---- recovery code: 160 random bits, shown once, wraps the same user key as the password ----
const B32 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'

export function newRecoveryCode() {
  const bytes = randomBytes(20)
  let bits = '', out = ''
  for (const b of bytes) bits += b.toString(2).padStart(8, '0')
  for (let i = 0; i < bits.length; i += 5) out += B32[parseInt(bits.slice(i, i + 5), 2)]
  return out.match(/.{4}/g).join('-')
}

const normalizeCode = (code) => code.toUpperCase().replace(/[^A-Z2-7]/g, '')

async function recoveryWrapKey(code) {
  return hkdf(enc.encode(normalizeCode(code)), 'larus-vault/recovery')
}

export async function wrapWithRecovery(code, rawUserKey) {
  return encryptBytes(await recoveryWrapKey(code), rawUserKey)
}

export async function unwrapWithRecovery(code, recoveryKey) {
  return decryptBytes(await recoveryWrapKey(code), recoveryKey)
}

/** Builds everything the server stores for a password. Returns raw user key for callers that need it. */
export async function buildKeyMaterial(password, rawUserKey, recoveryCode) {
  const salt = b64(randomBytes(16))
  const { authKey, wrapKey } = await deriveKeys(password, salt, KDF_ITER)
  const keys = { salt, iter: KDF_ITER, authKey, protectedKey: await encryptBytes(wrapKey, rawUserKey), recoveryKey: '' }
  if (recoveryCode) keys.recoveryKey = await wrapWithRecovery(recoveryCode, rawUserKey)
  return keys
}

export function passwordProblems(pw) {
  const problems = []
  if (pw.length < 12) problems.push('at least 12 characters')
  if (!/[a-z]/.test(pw)) problems.push('a lowercase letter')
  if (!/[A-Z]/.test(pw)) problems.push('an uppercase letter')
  if (!/[0-9]/.test(pw)) problems.push('a digit')
  if (!/[^A-Za-z0-9]/.test(pw)) problems.push('a symbol')
  return problems
}

// ---- password generator (rejection sampling, no modulo bias) ----
export function generatePassword({ length = 20, upper = true, lower = true, digits = true, symbols = true, avoidAmbiguous = false }) {
  let sets = [
    upper && 'ABCDEFGHIJKLMNOPQRSTUVWXYZ',
    lower && 'abcdefghijklmnopqrstuvwxyz',
    digits && '0123456789',
    symbols && '!@#$%^&*()-_=+[]{};:,.?/~',
  ].filter(Boolean)
  if (avoidAmbiguous) sets = sets.map((s) => s.replace(/[O0Il1|`'"]/g, ''))
  if (!sets.length) return ''
  const randomIndex = (n) => {
    const limit = 256 - (256 % n)
    for (;;) {
      const [b] = randomBytes(1)
      if (b < limit) return b % n
    }
  }
  const all = sets.join('')
  const chars = sets.map((s) => s[randomIndex(s.length)])
  while (chars.length < length) chars.push(all[randomIndex(all.length)])
  for (let i = chars.length - 1; i > 0; i--) {
    const j = randomIndex(i + 1)
    ;[chars[i], chars[j]] = [chars[j], chars[i]]
  }
  return chars.slice(0, length).join('')
}

// ---- password-protected export files ----
export async function encryptExport(password, payload) {
  const salt = randomBytes(16)
  const key = await hkdf(await pbkdf2(password, salt, KDF_ITER), 'larus-vault/export')
  return {
    format: 'larus-vault-export',
    version: 1,
    kdf: { name: 'PBKDF2-SHA256', iterations: KDF_ITER, salt: b64(salt) },
    data: await encryptJSON(key, payload),
  }
}

export async function decryptExport(password, file) {
  const key = await hkdf(await pbkdf2(password, unb64(file.kdf.salt), file.kdf.iterations), 'larus-vault/export')
  return decryptJSON(key, file.data)
}

// ---- Bitwarden password-protected export (PBKDF2 only): AES-256-CBC + HMAC-SHA256 ----
async function hmac(keyBytes, data) {
  const key = await subtle.importKey('raw', keyBytes, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
  return new Uint8Array(await subtle.sign('HMAC', key, data))
}

async function hkdfExpand(prk, info) {
  return hmac(prk, new Uint8Array([...enc.encode(info), 1]))
}

async function bitwardenKeys(password, salt, iterations) {
  const master = await pbkdf2(password, enc.encode(salt), iterations)
  return { encKey: await hkdfExpand(master, 'enc'), macKey: await hkdfExpand(master, 'mac') }
}

async function encString({ encKey, macKey }, text) {
  const iv = randomBytes(16)
  const key = await subtle.importKey('raw', encKey, 'AES-CBC', false, ['encrypt'])
  const ct = new Uint8Array(await subtle.encrypt({ name: 'AES-CBC', iv }, key, enc.encode(text)))
  const mac = await hmac(macKey, new Uint8Array([...iv, ...ct]))
  return `2.${b64(iv)}|${b64(ct)}|${b64(mac)}`
}

/** Bitwarden "password-protected" JSON export (PBKDF2): importable by Bitwarden and Vaultwarden. */
export async function encryptBitwarden(password, data) {
  const salt = b64(randomBytes(16))
  const keys = await bitwardenKeys(password, salt, KDF_ITER)
  return {
    encrypted: true,
    passwordProtected: true,
    salt,
    kdfType: 0,
    kdfIterations: KDF_ITER,
    kdfMemory: null,
    kdfParallelism: null,
    encKeyValidation_DO_NOT_EDIT: await encString(keys, crypto.randomUUID()),
    data: await encString(keys, JSON.stringify(data)),
  }
}

export async function decryptBitwarden(password, file) {
  if (file.kdfType !== 0) throw new Error('Only PBKDF2 Bitwarden exports are supported. Re-export with PBKDF2, or export unencrypted JSON.')
  const { encKey, macKey } = await bitwardenKeys(password, file.salt, file.kdfIterations)
  const decryptEncString = async (s) => {
    const [type, rest] = s.split('.')
    if (type !== '2') throw new Error('Unsupported Bitwarden cipher type')
    const [iv, ct, mac] = rest.split('|').map(unb64)
    const expected = await hmac(macKey, new Uint8Array([...iv, ...ct]))
    if (b64(expected) !== b64(mac)) throw new Error('Wrong password')
    const key = await subtle.importKey('raw', encKey, 'AES-CBC', false, ['decrypt'])
    return dec.decode(await subtle.decrypt({ name: 'AES-CBC', iv }, key, ct))
  }
  await decryptEncString(file.encKeyValidation_DO_NOT_EDIT)
  return JSON.parse(await decryptEncString(file.data))
}

// ---- "remember me": keep the user key on this device, wrapped by a non-extractable key in IndexedDB ----
function idb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('larus-vault', 1)
    req.onupgradeneeded = () => req.result.createObjectStore('kv')
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

async function idbOp(mode, fn) {
  const db = await idb()
  return new Promise((resolve, reject) => {
    const tx = db.transaction('kv', mode)
    const req = fn(tx.objectStore('kv'))
    tx.oncomplete = () => resolve(req?.result)
    tx.onerror = () => reject(tx.error)
  })
}

// Two layers: the device key is non-extractable (raw bytes never leave this browser) and the
// session key is held by the server, released only with a valid refresh cookie. A copy of
// IndexedDB alone is useless, and the stored key dies with the session.
const sessionCryptoKey = (b64key) => importUserKey(unb64(b64key))

export async function rememberUserKey(userId, rawUserKey, sessionKey) {
  if (!sessionKey) return forgetUserKey()
  const deviceKey = await subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
  const inner = await encryptBytes(await sessionCryptoKey(sessionKey), rawUserKey)
  const wrapped = await encryptBytes(deviceKey, enc.encode(inner))
  await idbOp('readwrite', (s) => s.put({ userId, deviceKey, wrapped }, 'device'))
}

export async function recallUserKey(userId, sessionKey) {
  try {
    const rec = await idbOp('readonly', (s) => s.get('device'))
    if (!rec || rec.userId !== userId || !sessionKey) return null
    const inner = dec.decode(await decryptBytes(rec.deviceKey, rec.wrapped))
    const raw = await decryptBytes(await sessionCryptoKey(sessionKey), inner)
    const key = await importUserKey(raw)
    raw.fill(0)
    return key
  } catch {
    return null
  }
}

export async function forgetUserKey() {
  try {
    await idbOp('readwrite', (s) => s.delete('device'))
  } catch {
    /* nothing stored */
  }
}
