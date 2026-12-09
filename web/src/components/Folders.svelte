<script>
  import { app, saveFolder, deleteFolder, toast, ask } from '../lib/store.svelte.js'
  import { flatTree, subtreeIds } from '../lib/folders.js'
  import FolderIcon from './FolderIcon.svelte'

  let name = $state('')
  let color = $state('#0284c7')
  let parentId = $state(null)
  const tree = $derived(flatTree(app.folders))
  const direct = $derived(app.vaults.filter((v) => !v.deletedAt).reduce((m, v) => m.set(v.folderId, (m.get(v.folderId) || 0) + 1), new Map()))
  const indent = (d) => '   '.repeat(d)

  async function act(fn, msg) {
    try {
      await fn()
      toast(msg)
    } catch (e) {
      toast(e.message, 'error')
    }
  }
  const add = () =>
    name.trim() &&
    act(async () => {
      await saveFolder({ name: name.trim(), color, parentId })
      if (parentId) localStorage.setItem('lv-expanded', JSON.stringify([...new Set([...JSON.parse(localStorage.getItem('lv-expanded') || '[]'), parentId])]))
      name = ''
    }, 'Folder created')

  // Drag and drop: drop a folder on another folder to move it inside, or on the top strip to move it to the top level.
  let dragged = $state(null)
  let dropTarget = $state(undefined)
  const blockedTargets = $derived(dragged ? subtreeIds(app.folders, dragged.id) : new Set())
  const canDrop = (targetId) => dragged && !blockedTargets.has(targetId) && (dragged.parentId ?? null) !== targetId

  function startDrag(e, f) {
    dragged = f
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', String(f.id))
    e.dataTransfer.setDragImage(e.currentTarget.closest('.folder-row'), 12, 12)
  }
  function endDrag() {
    dragged = null
    dropTarget = undefined
  }
  function overTarget(e, targetId) {
    if (!canDrop(targetId)) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'move'
    dropTarget = targetId
  }
  function dropOn(e, targetId) {
    e.preventDefault()
    const f = dragged
    endDrag()
    if (!f || subtreeIds(app.folders, f.id).has(targetId)) return
    act(async () => {
      await saveFolder({ ...f, parentId: targetId })
      if (targetId) localStorage.setItem('lv-expanded', JSON.stringify([...new Set([...JSON.parse(localStorage.getItem('lv-expanded') || '[]'), targetId])]))
    }, 'Moved')
  }

  async function remove(f) {
    const ok = await ask({
      title: 'Delete folder?',
      message: `"${f.name}" will be deleted. Its subfolders and vaults move up one level; nothing inside is deleted.`,
      confirmLabel: 'Delete folder',
      danger: true,
    })
    if (ok) act(() => deleteFolder(f.id), 'Folder deleted')
  }
</script>

<div class="stack" style="padding:8px 0;overflow:auto;max-width:760px">
  <form class="card row" onsubmit={(e) => { e.preventDefault(); add() }}>
    <input type="color" bind:value={color} title="Folder color" />
    <input class="grow" style="min-width:140px" placeholder="New folder name" bind:value={name} />
    <select style="width:auto;max-width:200px" bind:value={parentId} title="Parent folder">
      <option value={null}>At top level</option>
      {#each tree as { folder, depth } (folder.id)}<option value={folder.id}>Inside: {indent(depth)}{folder.name}</option>{/each}
    </select>
    <button class="btn primary" disabled={!name.trim()}>Add</button>
  </form>
  <div class="small muted" style="padding:0 4px">Folders are sorted by name (A–Z). Drag ⠿ onto a folder to move it inside.</div>
  <div class="card stack" style="gap:6px">
    {#if dragged}
      <div class="drop-top" class:over={dropTarget === null} class:disabled={!canDrop(null)} role="listitem"
        ondragover={(e) => overTarget(e, null)} ondragleave={() => dropTarget === null && (dropTarget = undefined)} ondrop={(e) => dropOn(e, null)}>
        Drop here to move "{dragged.name}" to the top level
      </div>
    {/if}
    {#each tree as { folder: f, depth } (f.id)}
      {@const blocked = subtreeIds(app.folders, f.id)}
      <div class="row folder-row" role="listitem" style="flex-wrap:nowrap;padding-left:{depth * 22}px"
        class:dragging={dragged?.id === f.id} class:over={dropTarget === f.id}
        ondragover={(e) => overTarget(e, f.id)} ondragleave={(e) => !e.currentTarget.contains(e.relatedTarget) && dropTarget === f.id && (dropTarget = undefined)} ondrop={(e) => dropOn(e, f.id)}>
        <span class="handle" draggable="true" title="Drag to move into another folder" role="button" tabindex="-1"
          ondragstart={(e) => startDrag(e, f)} ondragend={endDrag}>⠿</span>
        <FolderIcon color={f.color} size={18} />
        <input type="color" value={f.color} title="Change color" onchange={(e) => act(() => saveFolder({ ...f, color: e.currentTarget.value }), 'Color updated')} />
        <input class="grow" style="min-width:80px" value={f.name} onchange={(e) => e.currentTarget.value.trim() && act(() => saveFolder({ ...f, name: e.currentTarget.value.trim() }), 'Renamed')} />
        <select class="hide-sm" style="width:auto;max-width:160px" title="Move into" value={f.parentId ?? null}
          onchange={(e) => act(() => saveFolder({ ...f, parentId: e.currentTarget.value ? Number(e.currentTarget.value) : null }), 'Moved')}>
          <option value={null}>Top level</option>
          {#each tree as { folder: o, depth: d } (o.id)}
            {#if !blocked.has(o.id)}<option value={o.id}>{indent(d)}{o.name}</option>{/if}
          {/each}
        </select>
        <span class="small muted" style="width:28px;text-align:right" title="Vaults directly inside">{direct.get(f.id) || 0}</span>
        <button class="btn sm" title="Add subfolder" onclick={() => (parentId = f.id)}>＋</button>
        <button class="btn sm danger" title="Delete folder" onclick={() => remove(f)}>✕</button>
      </div>
    {:else}
      <div class="muted">No folders yet.</div>
    {/each}
  </div>
</div>

<style>
  .folder-row { border-radius: var(--radius); outline: 2px solid transparent; outline-offset: 2px; }
  .folder-row.over { outline-color: var(--accent); background: var(--panel2); }
  .folder-row.dragging { opacity: 0.45; }
  .handle { cursor: grab; color: var(--muted); padding: 0 4px; user-select: none; font-size:1.286rem; line-height: 1; }
  .handle:active { cursor: grabbing; }
  .drop-top { border: 2px dashed var(--line); border-radius: var(--radius); padding: 10px; text-align: center; color: var(--muted); font-size:0.929rem; }
  .drop-top.over { border-color: var(--accent); color: var(--accent); }
  .drop-top.disabled { opacity: 0.5; }
</style>
