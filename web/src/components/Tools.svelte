<script>
  import { app, loadData, toast, vaultPayload, ask } from '../lib/store.svelte.js'
  import { toAppleCsv, toGoogleCsv, toBitwarden, fromBitwarden } from '../lib/interop.js'
  import { api } from '../lib/api.js'
  import { encryptExport, decryptExport, encryptBitwarden, decryptBitwarden, encryptJSON, encryptText, passwordProblems } from '../lib/crypto.js'

  let exportPw = $state('')
  let exportPw2 = $state('')
  let includeArchived = $state(true)
  let format = $state('larus')
  const formats = {
    larus: { label: 'Larus Vault (encrypted)', encrypted: true, note: 'Full backup: folders, colors, archive state and every field. Restore it here.' },
    bitwarden: { label: 'Bitwarden / Vaultwarden (encrypted JSON)', encrypted: true, note: 'Bitwarden: Tools › Import data › "Bitwarden (json)", then enter this file password. Additional items become hidden custom fields.' },
    apple: { label: 'Apple Passwords (CSV)', encrypted: false, note: 'Passwords app (macOS) › File › Import Passwords. Additional items go into Notes. Entries without a domain may be skipped by Apple.' },
    google: { label: 'Google Password Manager (CSV)', encrypted: false, note: 'passwords.google.com › Settings › Import passwords. Additional items go into the note. Entries without a domain may be skipped by Google.' },
  }
  const fmt = $derived(formats[format])
  let file = $state(null)
  let importPw = $state('')
  let busy = $state(false)
  let error = $state('')

  function download(text, type, name) {
    const a = Object.assign(document.createElement('a'), { href: URL.createObjectURL(new Blob([text], { type })), download: name })
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  }

  async function doExport() {
    error = ''
    if (fmt.encrypted) {
      const problems = passwordProblems(exportPw)
      if (problems.length) return (error = `File password needs ${problems.join(', ')}.`)
      if (exportPw !== exportPw2) return (error = 'File passwords do not match.')
    } else {
      const ok = await ask({
        title: 'Export unencrypted file?',
        message: `${fmt.label} files are plain text: anyone who opens the file can read every password.\n\nImport it right away, then delete the file and empty your Downloads/Trash.`,
        confirmLabel: 'Export plain CSV',
        danger: true,
      })
      if (!ok) return
    }
    busy = true
    try {
      const vaults = app.vaults.filter((v) => !v.deletedAt && (includeArchived || !v.archived))
      const date = new Date().toISOString().slice(0, 10)
      if (format === 'larus') {
        const payload = {
          folders: app.folders.map((f) => ({ ref: String(f.id), name: f.name, color: f.color, parentRef: f.parentId ? String(f.parentId) : '' })),
          vaults: vaults.map((v) => ({ folderRef: v.folderId ? String(v.folderId) : '', archived: !!v.archived, ...vaultPayload(v) })),
        }
        download(JSON.stringify(await encryptExport(exportPw, payload)), 'application/json', `larus-vault-${date}.json`)
      } else if (format === 'bitwarden') {
        download(JSON.stringify(await encryptBitwarden(exportPw, toBitwarden(vaults, app.folders)), null, 2), 'application/json', `bitwarden-export-${date}.json`)
      } else if (format === 'apple') {
        download(toAppleCsv(vaults), 'text/csv', `apple-passwords-${date}.csv`)
      } else {
        download(toGoogleCsv(vaults), 'text/csv', `google-passwords-${date}.csv`)
      }
      await api('POST', '/api/audit/export')
      exportPw = exportPw2 = ''
      toast(`Exported ${vaults.length} vaults`)
    } catch (e) {
      error = e.message
    } finally {
      busy = false
    }
  }

  async function doImport() {
    error = ''
    busy = true
    try {
      const json = JSON.parse(await file.text())
      let payload
      if (json.format === 'larus-vault-export') {
        payload = await decryptExport(importPw, json).catch(() => { throw new Error('Wrong password or damaged file') })
      } else if (json.passwordProtected) {
        payload = fromBitwarden(await decryptBitwarden(importPw, json))
      } else if (json.encrypted) {
        throw new Error('This Bitwarden export is locked to its account. Export as "JSON (Encrypted)" with a file password, or plain JSON.')
      } else if (Array.isArray(json.items)) {
        payload = fromBitwarden(json)
      } else {
        throw new Error('Unrecognized file format')
      }
      const key = app.userKey
      const body = {
        folders: await Promise.all(payload.folders.map(async (f) => ({ ref: f.ref, parentRef: f.parentRef || '', name: await encryptText(key, f.name), color: f.color }))),
        vaults: await Promise.all(
          payload.vaults.map(async (v) => ({ folderRef: v.folderRef || '', archived: !!v.archived, data: await encryptJSON(key, vaultPayload(v)) })),
        ),
      }
      const res = await api('POST', '/api/import', body)
      await loadData()
      file = null
      importPw = ''
      toast(`Imported ${res.vaults} vaults and ${res.folders} folders`)
    } catch (e) {
      error = e.message
    } finally {
      busy = false
    }
  }
</script>

<div class="stack" style="padding:8px 0;overflow:auto;max-width:640px">
  <div class="card stack">
    <h3>Export</h3>
    <label>Format
      <select bind:value={format}>
        {#each Object.entries(formats) as [key, f]}<option value={key}>{f.label}</option>{/each}
      </select>
    </label>
    <p class="small muted" style="margin:0">{fmt.note}</p>
    {#if fmt.encrypted}
      <label>File password <input type="password" bind:value={exportPw} autocomplete="new-password" /></label>
      <label>Confirm <input type="password" bind:value={exportPw2} autocomplete="new-password" /></label>
    {:else}
      <div class="error">⚠ Not encrypted. Anyone with the file can read your passwords.</div>
    {/if}
    <label class="check"><input type="checkbox" bind:checked={includeArchived} /> Include archived</label>
    <div><button class="btn primary" class:danger={!fmt.encrypted} disabled={busy || (fmt.encrypted && !exportPw)} onclick={doExport}>Export</button></div>
  </div>
  <div class="card stack">
    <h3>Import</h3>
    <p class="small muted">Larus Vault export, Bitwarden/Vaultwarden password-protected JSON (PBKDF2), or Bitwarden plain JSON. Imported items are added; nothing is overwritten.</p>
    <input type="file" accept=".json,application/json" onchange={(e) => (file = e.currentTarget.files[0] || null)} />
    <label>File password (leave empty for plain JSON) <input type="password" bind:value={importPw} autocomplete="off" /></label>
    <div><button class="btn primary" disabled={busy || !file} onclick={doImport}>{busy ? 'Working…' : 'Import'}</button></div>
  </div>
  {#if error}<div class="error">{error}</div>{/if}
</div>
