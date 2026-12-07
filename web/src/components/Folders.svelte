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
  <div class="card stack" style="gap:6px">
    {#each tree as { folder: f, depth } (f.id)}
      {@const blocked = subtreeIds(app.folders, f.id)}
      <div class="row" style="flex-wrap:nowrap;padding-left:{depth * 22}px">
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
