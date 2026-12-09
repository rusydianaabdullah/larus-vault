<script>
  import Modal from './Modal.svelte'
  import Generator from './Generator.svelte'
  import SecretValue from './SecretValue.svelte'
  import { app, saveVault, toast, copyText } from '../lib/store.svelte.js'
  import { flatTree, folderPath } from '../lib/folders.js'
  import FolderIcon from './FolderIcon.svelte'
  import { domainUrl } from '../lib/ui.js'

  let { vault, onclose, onclone } = $props()
  const blankItem = () => ({ label: '', key: '', value: '' })
  let editing = $state(!vault?.id)
  let draft = $state(
    vault?.id
      ? { ...$state.snapshot(vault), items: $state.snapshot(vault.items).map((i) => ({ ...i })) }
      : {
          name: vault?.name ?? '',
          folderId: vault?.folderId ?? null,
          username: vault?.username ?? '',
          password: vault?.password ?? '',
          domain: vault?.domain ?? '',
          remark: vault?.remark ?? '',
          items: (vault?.items ?? []).map((i) => ({ ...i })),
        },
  )
  let genFor = $state(null)
  let busy = $state(false)
  const folderOf = (id) => app.folders.find((f) => f.id === id)

  // Drag-and-drop reordering of additional items; dragging starts only from the handle.
  let dragArmed = $state(false)
  let dragFrom = $state(null)
  let dragOver = $state(null)

  function dropItem(e, to) {
    e.preventDefault()
    const from = dragFrom
    dragFrom = dragOver = null
    dragArmed = false
    if (from === null || from === to) return
    const [moved] = draft.items.splice(from, 1)
    draft.items.splice(to, 0, moved)
  }

  async function save() {
    if (!draft.name.trim()) return toast('Name is required', 'error')
    busy = true
    try {
      draft.items = draft.items.filter((i) => i.label || i.key || i.value)
      await saveVault(draft)
      toast('Saved')
      onclose()
    } catch (e) {
      toast(e.message, 'error')
    } finally {
      busy = false
    }
  }
</script>

<Modal title={vault?.id ? (editing ? 'Edit vault' : draft.name) : vault?.cloneOf ? 'Clone vault' : 'New vault'} {onclose}>
  {#if editing}
    <div class="row" style="align-items:end">
      <label class="grow" style="min-width:180px">Name <input bind:value={draft.name} /></label>
      <label style="min-width:150px">Folder
        <select bind:value={draft.folderId}>
          <option value={null}>— none —</option>
          {#each flatTree(app.folders) as { folder, depth } (folder.id)}<option value={folder.id}>{'\u00a0\u00a0\u00a0'.repeat(depth)}{folder.name}</option>{/each}
        </select>
      </label>
    </div>
    <div class="row" style="align-items:end">
      <label class="grow" style="min-width:180px">Username <input bind:value={draft.username} autocomplete="off" autocapitalize="off" spellcheck="false" /></label>
      <label class="grow" style="min-width:220px">Password <SecretValue bind:value={draft.password} editable ongenerate={() => (genFor = 'password')} /></label>
    </div>
    <label>Domain (optional) <input bind:value={draft.domain} placeholder="example.com" autocapitalize="off" /></label>
    <label>Remark <textarea rows="2" bind:value={draft.remark}></textarea></label>
  {:else}
    <dl class="fields" style="margin:0">
      <dt>Username</dt>
      <dd>
        {#if draft.username}
          <span class="row" style="gap:4px;flex-wrap:nowrap"><span class="mono grow" style="overflow-wrap:anywhere">{draft.username}</span><button type="button" class="btn icon sm" title="Copy" onclick={() => copyText(draft.username)}>⧉</button></span>
        {:else}<span class="muted">—</span>{/if}
      </dd>
      <dt>Password</dt>
      <dd>{#if draft.password}<SecretValue value={draft.password} />{:else}<span class="muted">—</span>{/if}</dd>
      <dt>Folder</dt>
      <dd>
        {#if folderOf(draft.folderId)}<span class="row" style="gap:6px;flex-wrap:nowrap"><FolderIcon color={folderOf(draft.folderId).color} size={14} />{folderPath(app.folders, draft.folderId)}</span>{:else}<span class="muted">—</span>{/if}
      </dd>
      <dt>Domain</dt>
      <dd>
        {#if domainUrl(draft.domain)}
          <a class="ext" href={domainUrl(draft.domain)} target="_blank" rel="noopener noreferrer" title="Open in new tab">{draft.domain} ↗</a>
        {:else if draft.domain}{draft.domain}{:else}<span class="muted">—</span>{/if}
      </dd>
      <dt>Remark</dt>
      <dd style="white-space:pre-wrap">{#if draft.remark}{draft.remark}{:else}<span class="muted">—</span>{/if}</dd>
    </dl>
  {/if}

  <div>
    <div class="small muted" style="margin-bottom:4px">Additional items</div>
    <table class="items" class:editing>
      <thead><tr>{#if editing}<th style="width:22px"></th>{/if}<th style="width:24%">Label</th><th style="width:26%">Key</th><th>Value</th>{#if editing}<th style="width:34px"></th>{/if}</tr></thead>
      <tbody>
        {#each draft.items as item, i (i)}
          <tr
            style="cursor:default"
            class:dragging={dragFrom === i}
            class:over={dragOver === i && dragFrom !== i}
            draggable={editing && dragArmed}
            ondragstart={(e) => { dragFrom = i; e.dataTransfer.effectAllowed = 'move' }}
            ondragover={(e) => { if (dragFrom !== null) { e.preventDefault(); dragOver = i } }}
            ondrop={(e) => dropItem(e, i)}
            ondragend={() => { dragFrom = dragOver = null; dragArmed = false }}
          >
            {#if editing}
              <td class="handle" title="Drag to reorder" onpointerdown={() => (dragArmed = true)} onpointerup={() => (dragArmed = false)}>⠿</td>
              <td class="lbl"><input bind:value={item.label} placeholder="label" /></td>
              <td class="key"><input bind:value={item.key} placeholder="key" autocapitalize="off" /></td>
              <td class="val"><SecretValue bind:value={item.value} editable ongenerate={() => (genFor = i)} /></td>
              <td class="rm"><button class="btn icon sm danger" title="Remove" onclick={() => draft.items.splice(i, 1)}>✕</button></td>
            {:else}
              <td class="lbl">{item.label}</td>
              <td class="key mono">{item.key}</td>
              <td class="val" style="max-width:none"><SecretValue value={item.value} /></td>
            {/if}
          </tr>
        {:else}
          <tr><td colspan="5" class="muted empty">No items</td></tr>
        {/each}
      </tbody>
    </table>
    {#if editing}<button class="btn sm" style="margin-top:6px" onclick={() => draft.items.push(blankItem())}>+ Add item</button>{/if}
  </div>

  {#snippet footer()}
    <button class="btn" onclick={() => (genFor = -1)}>⚄ Generator</button>
    <span class="grow"></span>
    {#if editing}
      <button class="btn" onclick={onclose}>Cancel</button>
      <button class="btn primary" disabled={busy} onclick={save}>{busy ? 'Saving…' : 'Save'}</button>
    {:else}
      {#if onclone}<button class="btn" onclick={() => onclone(vault)}>⧉ Clone</button>{/if}
      <button class="btn primary" onclick={() => (editing = true)}>Edit</button>
    {/if}
  {/snippet}
</Modal>

{#if genFor !== null}
  <Generator
    onclose={() => (genFor = null)}
    onuse={editing && genFor !== -1
      ? (v) => {
          if (genFor === 'password') draft.password = v
          else draft.items[genFor].value = v
          genFor = null
        }
      : null}
  />
{/if}

<style>
  .items { table-layout: fixed; }
  .items th, .items td { padding: 3px 4px; max-width: none; }
  .items input { padding: 3px 6px; }
  .items .handle { cursor: grab; user-select: none; text-align: center; opacity: 0.6; }
  .items tr.dragging { opacity: 0.4; }
  .items tr.over td { box-shadow: inset 0 2px 0 var(--accent, #4c8bf5); }
  .items td { overflow: visible; white-space: normal; overflow-wrap: anywhere; vertical-align: middle; }

  /* Phones: each item becomes a card so value buttons stay reachable. */
  @media (max-width: 640px) {
    .items, .items tbody { display: block; }
    .items thead { display: none; }
    .items tr {
      display: grid; grid-template-columns: auto 1fr auto; gap: 4px 6px; align-items: center;
      padding: 8px; margin-bottom: 6px; border: 1px solid var(--line); border-radius: 6px;
    }
    .items td { display: block; border: none; padding: 0; white-space: normal; max-width: none; min-width: 0; }
    .items td.handle { grid-row: span 3; align-self: stretch; display: flex; align-items: center; touch-action: none; }
    .items td.lbl, .items td.key, .items td.val { grid-column: 2; }
    .items td.rm { grid-column: 3; grid-row: 1; }
    .items:not(.editing) tr { grid-template-columns: 1fr; }
    .items:not(.editing) td { grid-column: 1; }
    .items td.lbl:not(:has(input)) { font-weight: 600; }
    .items td.empty { grid-column: 1 / -1; }
  }
</style>
