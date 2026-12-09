<script>
  import { app, setVaultState, deleteVault, emptyTrash, toast, ask, bulkVaults, copyText } from '../lib/store.svelte.js'
  import { childrenMap, folderPath, flatTree } from '../lib/folders.js'
  import VaultDialog from './VaultDialog.svelte'
  import Generator from './Generator.svelte'
  import FolderIcon from './FolderIcon.svelte'
  import { domainUrl } from '../lib/ui.js'

  let status = $state('active')
  let query = $state('')
  let sortKey = $state('name')
  let sortDir = $state(1)
  let page = $state(1)
  let pageSize = $state(Number(localStorage.getItem('lv-pagesize')) || 50)
  let expanded = $state(new Set(JSON.parse(localStorage.getItem('lv-expanded') || '[]')))
  let open = $state(null)
  let showGen = $state(false)
  let selected = $state(new Set())
  // Row action menu, positioned fixed so the scrolling table can't clip it.
  let menu = $state(null)
  function openMenu(e, r) {
    const b = e.currentTarget.getBoundingClientRect()
    menu = menu?.r.id === r.id ? null : { r, right: innerWidth - b.right, top: b.bottom + 4, up: b.bottom > innerHeight - 160, bottom: innerHeight - b.top + 4 }
  }
  function menuDo(fn) {
    const r = menu.r
    menu = null
    fn(r)
  }
  const copyPassword = (r) => {
    const pw = app.vaults.find((v) => v.id === r.id)?.password
    pw ? copyText(pw) : toast('No password', 'warn')
  }

  const clone = (v) => (open = { ...$state.snapshot(v), id: undefined, cloneOf: v.id, name: `${v.name} (copy)` })

  const searching = $derived(query.trim().length > 0)
  const columns = $derived([
    { key: 'name', label: 'Name' },
    ...(searching ? [{ key: 'folder', label: 'Folder' }] : []),
    { key: 'username', label: 'Username' },
    { key: 'domain', label: 'Domain' },
    { key: 'remark', label: 'Remark' },
    { key: 'labels', label: 'Labels' },
  ])

  const folderIds = $derived(new Set(app.folders.map((f) => f.id)))
  const vaultRows = $derived(
    app.vaults.map((v) => ({
      ...v,
      folderId: folderIds.has(v.folderId) ? v.folderId : null,
      folder: v.folderId ? folderPath(app.folders, v.folderId) : '',
      labels: [...new Set(v.items.map((i) => i.label.trim()).filter(Boolean))].join(', '),
    })),
  )
  const inStatus = (r) => (status === 'trash' ? !!r.deletedAt : !r.deletedAt && (status === 'archived') === !!r.archived)
  const counts = $derived({
    active: vaultRows.filter((r) => !r.deletedAt && !r.archived).length,
    archived: vaultRows.filter((r) => !r.deletedAt && r.archived).length,
    trash: vaultRows.filter((r) => r.deletedAt).length,
  })
  const cmp = (key) => (a, b) => (a[key] || '').localeCompare(b[key] || '', undefined, { sensitivity: 'base', numeric: true }) * sortDir

  // Finder-style list: folders first (always by name), then vaults; children only when expanded.
  const rows = $derived.by(() => {
    const visible = vaultRows.filter(inStatus)
    if (searching) {
      const q = query.trim().toLowerCase()
      return visible
        .filter((r) => [r.name, r.username, r.folder, r.domain, r.remark, r.labels].some((s) => s.toLowerCase().includes(q)))
        .sort(cmp(sortKey))
        .map((v) => ({ type: 'vault', depth: 0, v }))
    }
    const kids = childrenMap(app.folders)
    const byFolder = new Map()
    for (const v of visible) {
      if (!byFolder.has(v.folderId)) byFolder.set(v.folderId, [])
      byFolder.get(v.folderId).push(v)
    }
    const total = new Map()
    const countOf = (id, seen = new Set()) => {
      if (total.has(id)) return total.get(id)
      if (seen.has(id)) return 0
      seen.add(id)
      const n = (byFolder.get(id)?.length || 0) + (kids.get(id) || []).reduce((s, c) => s + countOf(c.id, seen), 0)
      total.set(id, n)
      return n
    }
    const out = []
    const seen = new Set()
    const walk = (parent, depth) => {
      const folders = [...(kids.get(parent) || [])].sort((a, b) => cmp('name')(a, b) * (sortKey === 'name' ? 1 : sortDir))
      for (const f of folders) {
        if (seen.has(f.id)) continue
        seen.add(f.id)
        const count = countOf(f.id)
        if (status !== 'active' && count === 0) continue
        const isOpen = expanded.has(f.id)
        out.push({ type: 'folder', depth, f, count, open: isOpen })
        if (isOpen) walk(f.id, depth + 1)
      }
      for (const v of (byFolder.get(parent) || []).sort(cmp(sortKey))) out.push({ type: 'vault', depth, v })
    }
    walk(null, 0)
    return out
  })
  const matchingIds = $derived.by(() => {
    const q = query.trim().toLowerCase()
    return vaultRows
      .filter(inStatus)
      .filter((r) => !q || [r.name, r.username, r.folder, r.domain, r.remark, r.labels].some((s) => s.toLowerCase().includes(q)))
      .map((r) => r.id)
  })
  const selectedIds = $derived(matchingIds.filter((id) => selected.has(id)))
  const allSelected = $derived(matchingIds.length > 0 && selectedIds.length === matchingIds.length)

  function toggleSel(id) {
    const next = new Set(selected)
    next.has(id) ? next.delete(id) : next.add(id)
    selected = next
  }
  const toggleAll = () => (selected = allSelected ? new Set() : new Set(matchingIds))

  async function bulk(kind) {
    const n = selectedIds.length
    const spec = {
      archive: { state: { archived: true }, title: `Archive ${n} vaults?`, message: 'They move to Archived. You can unarchive them any time.', label: 'Archive', done: 'Archived' },
      unarchive: { state: { archived: false }, title: `Unarchive ${n} vaults?`, message: 'They move back to your active vaults.', label: 'Unarchive', done: 'Unarchived' },
      trash: { state: { trashed: true }, title: `Move ${n} vaults to trash?`, message: 'You can restore them from Trash.', label: 'Move to trash', done: 'Moved to trash', danger: true },
      restore: { state: { trashed: false }, title: `Restore ${n} vaults?`, message: 'They move back out of Trash.', label: 'Restore', done: 'Restored' },
      delete: { state: 'delete', title: `Delete ${n} vaults forever?`, message: 'They will be permanently deleted. This cannot be undone.', label: 'Delete forever', done: 'Deleted', danger: true },
    }[kind]
    if (!(await ask({ title: spec.title, message: spec.message, confirmLabel: spec.label, danger: spec.danger }))) return
    await act(() => bulkVaults(selectedIds, spec.state), `${spec.done} ${n} vaults`)
    selected = new Set()
  }

  let moveTarget = $state('')
  async function moveTo(value) {
    moveTarget = ''
    if (value === '') return
    const folderId = value === 'root' ? null : Number(value)
    const n = selectedIds.length
    const where = folderId === null ? 'the top level' : `"${folderPath(app.folders, folderId)}"`
    await act(() => bulkVaults(selectedIds, { folderId }), `Moved ${n} vaults to ${where}`)
    selected = new Set()
  }

  // Drag vault rows onto a folder row (or the top-level strip). Dragging a selected row carries the whole selection.
  let dragIds = $state(null)
  let dropTarget = $state(undefined)
  function startDrag(e, id) {
    dragIds = selected.has(id) ? selectedIds : [id]
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', String(id))
  }
  function endDrag() {
    dragIds = null
    dropTarget = undefined
  }
  function overTarget(e, targetId) {
    if (!dragIds) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'move'
    dropTarget = targetId
  }
  async function dropOn(e, targetId) {
    e.preventDefault()
    const ids = dragIds.filter((id) => (vaultRows.find((v) => v.id === id)?.folderId ?? null) !== targetId)
    endDrag()
    if (!ids.length) return
    const where = targetId === null ? 'the top level' : `"${folderPath(app.folders, targetId)}"`
    await act(() => bulkVaults(ids, { folderId: targetId }), `Moved ${ids.length} vault${ids.length > 1 ? 's' : ''} to ${where}`)
    selected = new Set()
  }

  const pages = $derived(Math.max(1, Math.ceil(rows.length / pageSize)))
  const visibleRows = $derived(rows.slice((page - 1) * pageSize, page * pageSize))
  const vaultCount = $derived(rows.filter((r) => r.type === 'vault').length)

  $effect(() => {
    query, status, pageSize
    page = 1
  })
  $effect(() => {
    query, status
    selected = new Set()
  })
  $effect(() => {
    if (page > pages) page = pages
  })
  $effect(() => localStorage.setItem('lv-pagesize', String(pageSize)))

  function toggle(id) {
    const next = new Set(expanded)
    next.has(id) ? next.delete(id) : next.add(id)
    expanded = next
    localStorage.setItem('lv-expanded', JSON.stringify([...next]))
  }
  function setAll(on) {
    expanded = new Set(on ? app.folders.map((f) => f.id) : [])
    localStorage.setItem('lv-expanded', JSON.stringify([...expanded]))
  }
  function sortBy(key) {
    if (sortKey === key) sortDir = -sortDir
    else (sortKey = key), (sortDir = 1)
  }

  async function act(fn, msg) {
    try {
      await fn()
      if (msg) toast(msg)
    } catch (e) {
      toast(e.message, 'error')
    }
  }

  async function archive(r) {
    const ok = await ask({
      title: r.archived ? 'Unarchive vault?' : 'Archive vault?',
      message: r.archived ? `"${r.name}" moves back to your active vaults.` : `"${r.name}" moves to Archived. You can unarchive it any time.`,
      confirmLabel: r.archived ? 'Unarchive' : 'Archive',
    })
    if (ok) act(() => setVaultState(r.id, { archived: !r.archived }), r.archived ? 'Unarchived' : 'Archived')
  }
  async function trash(r) {
    const ok = await ask({ title: 'Move to trash?', message: `"${r.name}" moves to Trash. You can restore it from there.`, confirmLabel: 'Move to trash', danger: true })
    if (ok) act(() => setVaultState(r.id, { trashed: true }), 'Moved to trash')
  }
  async function destroy(r) {
    const ok = await ask({ title: 'Delete forever?', message: `"${r.name}" will be permanently deleted. This cannot be undone.`, confirmLabel: 'Delete forever', danger: true })
    if (ok) act(() => deleteVault(r.id), 'Deleted')
  }
  async function empty() {
    const ok = await ask({ title: 'Empty trash?', message: `All ${counts.trash} vaults in Trash will be permanently deleted. This cannot be undone.`, confirmLabel: 'Empty trash', danger: true })
    if (ok) act(emptyTrash, 'Trash emptied')
  }
</script>

<div class="row toolbar">
  <div class="row" style="gap:4px;flex-wrap:nowrap;flex:none">
    {#each [['active', 'Vaults'], ['archived', 'Archived'], ['trash', 'Trash']] as [key, label]}
      <button class="btn sm" class:primary={status === key} onclick={() => (status = key)}>{label} <span class="small">({counts[key]})</span></button>
    {/each}
  </div>
  <input class="grow" style="min-width:160px" type="search" placeholder="Quick search…" bind:value={query} />
  {#if !searching && app.folders.length}
    <button class="btn icon" title="Expand all" onclick={() => setAll(true)}>⊞</button>
    <button class="btn icon" title="Collapse all" onclick={() => setAll(false)}>⊟</button>
  {/if}
  <button class="btn icon" title="Password generator" onclick={() => (showGen = true)}>⚄</button>
  {#if status === 'trash'}
    <button class="btn danger" disabled={!counts.trash} onclick={empty}>Empty trash</button>
  {:else}
    <button class="btn primary" onclick={() => (open = {})}>+ New</button>
  {/if}
</div>

{#if selectedIds.length}
  <div class="bulkbar">
    <b>{selectedIds.length} selected</b>
    <span class="grow"></span>
    {#if status !== 'trash'}
      <select class="sm" title="Move selected vaults to a folder" bind:value={moveTarget} onchange={() => moveTo(moveTarget)}>
        <option value="">📁 Move to folder…</option>
        <option value="root">— none (top level) —</option>
        {#each flatTree(app.folders) as { folder, depth } (folder.id)}<option value={String(folder.id)}>{'\u00a0\u00a0\u00a0'.repeat(depth)}{folder.name}</option>{/each}
      </select>
    {/if}
    {#if status === 'active'}
      <button class="btn sm" onclick={() => bulk('archive')}>⇩ Archive</button>
      <button class="btn sm danger" onclick={() => bulk('trash')}>🗑 Move to trash</button>
    {:else if status === 'archived'}
      <button class="btn sm" onclick={() => bulk('unarchive')}>⇧ Unarchive</button>
      <button class="btn sm danger" onclick={() => bulk('trash')}>🗑 Move to trash</button>
    {:else}
      <button class="btn sm" onclick={() => bulk('restore')}>Restore</button>
      <button class="btn sm danger" onclick={() => bulk('delete')}>Delete forever</button>
    {/if}
    <button class="btn sm" onclick={() => (selected = new Set())}>Clear</button>
  </div>
{/if}

<div class="table-wrap">
  <div class="table-scroll" onscroll={() => (menu = null)}>
    <table>
      <thead>
        <tr>
          <th class="sel"><input type="checkbox" title="Select all {matchingIds.length}" checked={allSelected} indeterminate={selectedIds.length > 0 && !allSelected} disabled={!matchingIds.length} onchange={toggleAll} /></th>
          {#each columns as c}
            <th class="sortable {c.cls || ''}" onclick={() => sortBy(c.key)}>{c.label} {sortKey === c.key ? (sortDir > 0 ? '▲' : '▼') : ''}</th>
          {/each}
          <th class="actions" style="width:1%"></th>
        </tr>
      </thead>
      <tbody>
        {#each visibleRows as row (row.type + (row.f?.id ?? row.v.id))}
          {#if row.type === 'folder'}
            <tr class="folder" class:over={dropTarget === row.f.id} onclick={() => toggle(row.f.id)}
              ondragover={(e) => overTarget(e, row.f.id)} ondragleave={(e) => !e.currentTarget.contains(e.relatedTarget) && dropTarget === row.f.id && (dropTarget = undefined)} ondrop={(e) => dropOn(e, row.f.id)}>
              <td class="sel"></td>
              <td colspan={columns.length}>
                <span class="name" style="padding-left:{row.depth * 20}px">
                  <span class="chev" class:open={row.open}>▶</span>
                  <FolderIcon color={row.f.color} open={row.open} />
                  <b>{row.f.name}</b>
                  <span class="small muted">{row.count}</span>
                </span>
              </td>
              <td class="actions" onclick={(e) => e.stopPropagation()}>
                {#if status !== 'trash'}<button class="btn sm" title="New vault in this folder" onclick={() => (open = { folderId: row.f.id })}>＋</button>{/if}
              </td>
            </tr>
          {:else}
            {@const r = row.v}
            <tr class:picked={selected.has(r.id)} class:dragging={dragIds?.includes(r.id)} draggable={status !== 'trash' && !searching}
              ondragstart={(e) => startDrag(e, r.id)} ondragend={endDrag} onclick={() => (open = app.vaults.find((v) => v.id === r.id))}>
              <td class="sel" onclick={(e) => e.stopPropagation()}><input type="checkbox" checked={selected.has(r.id)} onchange={() => toggleSel(r.id)} aria-label="Select {r.name}" /></td>
              <td class="fill name-cell"><span class="name" style="padding-left:{row.depth * 20 + (searching ? 0 : 18)}px">🔑 <span>{r.name}</span></span></td>
              {#if searching}<td class="muted small">{r.folder}</td>{/if}
              <td class="mono small">{r.username}</td>
              <td>
                {#if domainUrl(r.domain)}<a class="ext" href={domainUrl(r.domain)} target="_blank" rel="noopener noreferrer" title="Open in new tab" onclick={(e) => e.stopPropagation()}>{r.domain} ↗</a>{:else}<span class="muted">{r.domain}</span>{/if}
              </td>
              <td class="muted">{r.remark}</td>
              <td class="small">{r.labels}</td>
              <td class="actions" onclick={(e) => e.stopPropagation()}>
                <div class="row" style="flex-wrap:nowrap;gap:4px">
                  <button class="btn sm" title="Actions" aria-label="Actions for {r.name}" aria-haspopup="menu" onclick={(e) => openMenu(e, r)}>⋯</button>
                </div>
              </td>
            </tr>
          {/if}
        {:else}
          <tr><td colspan={columns.length + 2} class="muted" style="text-align:center;padding:24px">Nothing here</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="table-foot">
    <span>{vaultCount} vaults{searching ? ' found' : ''} · rows {rows.length ? (page - 1) * pageSize + 1 : 0}–{Math.min(page * pageSize, rows.length)} of {rows.length}</span>
    <span class="grow"></span>
    <label class="row" style="flex-direction:row;gap:4px">Rows
      <select bind:value={pageSize}>{#each [25, 50, 100, 200] as n}<option value={n}>{n}</option>{/each}</select>
    </label>
    <button class="btn sm" disabled={page <= 1} onclick={() => (page = 1)}>«</button>
    <button class="btn sm" disabled={page <= 1} onclick={() => page--}>‹</button>
    <span>{page} / {pages}</span>
    <button class="btn sm" disabled={page >= pages} onclick={() => page++}>›</button>
    <button class="btn sm" disabled={page >= pages} onclick={() => (page = pages)}>»</button>
  </div>
</div>

{#if dragIds}
  <div class="drop-top" class:over={dropTarget === null} role="region"
    ondragover={(e) => overTarget(e, null)} ondragleave={() => dropTarget === null && (dropTarget = undefined)} ondrop={(e) => dropOn(e, null)}>
    Drop here to move {dragIds.length} vault{dragIds.length > 1 ? 's' : ''} to the top level
  </div>
{/if}

{#if selectedIds.length}<div class="bulkbar-space"></div>{/if}
{#if menu}
  <div class="menu-catch" role="presentation" onpointerdown={() => (menu = null)}></div>
  <div class="menu" role="menu" style="right:{menu.right}px;{menu.up ? `bottom:${menu.bottom}px` : `top:${menu.top}px`}">
    {#if status === 'trash'}
      <button role="menuitem" onclick={() => menuDo((r) => act(() => setVaultState(r.id, { trashed: false }), 'Restored'))}>↺ Restore</button>
      <button role="menuitem" class="danger" onclick={() => menuDo(destroy)}>✕ Delete forever</button>
    {:else}
      <button role="menuitem" onclick={() => menuDo(copyPassword)}>⧉ Copy password</button>
      <button role="menuitem" onclick={() => menuDo(archive)}>{menu.r.archived ? '⇧ Unarchive' : '⇩ Archive'}</button>
      <button role="menuitem" class="danger" onclick={() => menuDo(trash)}>🗑 Delete</button>
    {/if}
  </div>
{/if}
<svelte:window onkeydown={(e) => e.key === 'Escape' && (menu = null)} onresize={() => (menu = null)} />

{#if open}{#key open}<VaultDialog vault={open} onclose={() => (open = null)} onclone={clone} />{/key}{/if}
{#if showGen}<Generator onclose={() => (showGen = false)} />{/if}

<style>
  .menu-catch { position: fixed; inset: 0; z-index: 60; }
  .menu { position: fixed; z-index: 61; min-width: 170px; background: var(--panel); border: 1px solid var(--line); border-radius: 8px; box-shadow: var(--shadow); padding: 4px; display: grid; }
  .menu button { border: none; background: none; text-align: left; padding: 8px 10px; border-radius: 6px; cursor: pointer; white-space: nowrap; }
  .menu button:hover, .menu button:focus-visible { background: var(--panel2); outline: none; }
  .menu button.danger { color: var(--danger); }
  .toolbar { padding: 8px 0; flex-wrap: nowrap; overflow-x: auto; flex: none; scrollbar-width: thin; }
  .toolbar > :global(*) { flex-shrink: 0; }
  .toolbar > input { flex-shrink: 1; }
  .bulkbar-space { flex: none; height: 64px; }
  .name { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; }
  .name > :is(span:last-child, b) { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .name > :not(:is(span:last-child, b)) { flex: none; }
  .chev { display: inline-block; width: 12px; font-size:0.643rem; color: var(--muted); transition: transform 0.12s; }
  .chev.open { transform: rotate(90deg); }
  tr.folder td { background: var(--panel); }
  tr.picked td { background: color-mix(in srgb, var(--accent) 12%, var(--panel)); }
  tr.folder:hover td { background: var(--panel2); }
  tr.folder.over td { background: color-mix(in srgb, var(--accent) 22%, var(--panel)); outline: 1px solid var(--accent); }
  tr.dragging td { opacity: 0.45; }
  .drop-top { border: 2px dashed var(--line); border-radius: var(--radius); padding: 10px; margin-top: 8px; text-align: center; color: var(--muted); font-size:0.929rem; }
  .drop-top.over { border-color: var(--accent); color: var(--accent); }
</style>
