// Folder tree helpers. Robust against orphans and cycles (e.g. from a crafted import).
const byName = (a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true })

export function childrenMap(folders) {
  const ids = new Set(folders.map((f) => f.id))
  const map = new Map()
  for (const f of folders) {
    const parent = f.parentId && ids.has(f.parentId) && f.parentId !== f.id ? f.parentId : null
    if (!map.has(parent)) map.set(parent, [])
    map.get(parent).push(f)
  }
  for (const list of map.values()) list.sort(byName)
  return map
}

/** Depth-first list of { folder, depth } for indented selects. */
export function flatTree(folders) {
  const kids = childrenMap(folders)
  const out = []
  const seen = new Set()
  const walk = (parent, depth) => {
    for (const f of kids.get(parent) || []) {
      if (seen.has(f.id)) continue
      seen.add(f.id)
      out.push({ folder: f, depth })
      walk(f.id, depth + 1)
    }
  }
  walk(null, 0)
  // Folders caught in a cycle never hang off the root: show them at the top level.
  for (const f of folders) if (!seen.has(f.id)) out.push({ folder: f, depth: 0 })
  return out
}

export function folderPath(folders, id) {
  const map = new Map(folders.map((f) => [f.id, f]))
  const parts = []
  const seen = new Set()
  for (let f = map.get(id); f && !seen.has(f.id); f = map.get(f.parentId)) {
    seen.add(f.id)
    parts.unshift(f.name)
  }
  return parts.join(' / ')
}

/** The folder itself plus every folder below it. */
export function subtreeIds(folders, id) {
  const kids = childrenMap(folders)
  const out = new Set()
  const walk = (fid) => {
    if (out.has(fid)) return
    out.add(fid)
    for (const c of kids.get(fid) || []) walk(c.id)
  }
  walk(id)
  return out
}
