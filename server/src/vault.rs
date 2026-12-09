use std::collections::HashMap;

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use crate::{
    auth::User,
    util::{self, err, no_content, now, ok_json, parse, ClientIp, Res},
    AppState,
};

const MAX_VAULT_DATA: usize = 64 << 10;
const MAX_FOLDER_NAME: usize = 2 << 10;
pub const MAX_IMPORT: usize = 20 << 20;

// Everything except color, flags and timestamps is ciphertext produced in the browser.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
struct FolderReq {
    name: String,
    color: String,
    #[serde(default)]
    parent_id: Option<i64>,
}

fn valid_folder(name: &str, color: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_FOLDER_NAME && color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VaultReq {
    folder_id: Option<i64>,
    data: String,
}

pub async fn folders(State(app): State<AppState>, u: User) -> Res {
    let db = app.db();
    let mut stmt = db.prepare("SELECT id, name_enc, color, parent_id FROM folders WHERE user_id = ?1 ORDER BY id").map_err(util::db_err)?;
    let list: Vec<_> = stmt
        .query_map([u.id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "color": r.get::<_, String>(2)?, "parentId": r.get::<_, Option<i64>>(3)? })))
        .map_err(util::db_err)?
        .filter_map(Result::ok)
        .collect();
    ok_json(StatusCode::OK, json!(list))
}

pub async fn folder_create(State(app): State<AppState>, u: User, body: Bytes) -> Res {
    let req: FolderReq = parse(&body)?;
    if !valid_folder(&req.name, &req.color) || !owns_folder(&app, u.id, req.parent_id) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid folder"));
    }
    let db = app.db();
    db.execute(
        "INSERT INTO folders (user_id, name_enc, color, parent_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![u.id, req.name, req.color, req.parent_id, now()],
    )
        .map_err(util::db_err)?;
    ok_json(StatusCode::CREATED, json!({ "id": db.last_insert_rowid() }))
}

pub async fn folder_update(State(app): State<AppState>, u: User, Path(id): Path<i64>, body: Bytes) -> Res {
    let req: FolderReq = parse(&body)?;
    if !valid_folder(&req.name, &req.color) || !owns_folder(&app, u.id, req.parent_id) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid folder"));
    }
    if creates_cycle(&app, id, req.parent_id) {
        return Err(err(StatusCode::BAD_REQUEST, "a folder cannot be moved inside itself"));
    }
    let n = app
        .db()
        .execute(
            "UPDATE folders SET name_enc = ?1, color = ?2, parent_id = ?3 WHERE id = ?4 AND user_id = ?5",
            params![req.name, req.color, req.parent_id, id, u.id],
        )
        .map_err(util::db_err)?;
    if n == 0 {
        return Err(err(StatusCode::NOT_FOUND, "folder not found"));
    }
    no_content()
}

/// Deleting a folder moves its subfolders and vaults up to its parent; nothing is lost.
pub async fn folder_delete(State(app): State<AppState>, u: User, Path(id): Path<i64>) -> Res {
    let mut db = app.db();
    let tx = db.transaction().map_err(util::db_err)?;
    let parent: Option<Option<i64>> = tx
        .query_row("SELECT parent_id FROM folders WHERE id = ?1 AND user_id = ?2", params![id, u.id], |r| r.get(0))
        .optional()
        .map_err(util::db_err)?;
    let Some(parent) = parent else { return no_content() };
    tx.execute("UPDATE folders SET parent_id = ?1 WHERE parent_id = ?2 AND user_id = ?3", params![parent, id, u.id]).map_err(util::db_err)?;
    tx.execute("UPDATE vaults SET folder_id = ?1 WHERE folder_id = ?2 AND user_id = ?3", params![parent, id, u.id]).map_err(util::db_err)?;
    tx.execute("DELETE FROM folders WHERE id = ?1 AND user_id = ?2", params![id, u.id]).map_err(util::db_err)?;
    tx.commit().map_err(util::db_err)?;
    no_content()
}

/// True when making `parent` the parent of `id` would put the folder inside itself.
fn creates_cycle(app: &AppState, id: i64, parent: Option<i64>) -> bool {
    let db = app.db();
    let mut cur = parent;
    for _ in 0..1000 {
        match cur {
            None => return false,
            Some(p) if p == id => return true,
            Some(p) => cur = db.query_row("SELECT parent_id FROM folders WHERE id = ?1", [p], |r| r.get(0)).unwrap_or(None),
        }
    }
    true
}

fn owns_folder(app: &AppState, user_id: i64, folder_id: Option<i64>) -> bool {
    let Some(fid) = folder_id else { return true };
    app.db()
        .query_row("SELECT COUNT(*) FROM folders WHERE id = ?1 AND user_id = ?2", params![fid, user_id], |r| r.get::<_, i64>(0))
        .map(|n| n == 1)
        .unwrap_or(false)
}

fn valid_vault(app: &AppState, u: &User, req: &VaultReq) -> bool {
    !req.data.is_empty() && req.data.len() <= MAX_VAULT_DATA && owns_folder(app, u.id, req.folder_id)
}

pub async fn vaults(State(app): State<AppState>, u: User) -> Res {
    let db = app.db();
    let mut stmt = db
        .prepare("SELECT id, folder_id, data_enc, archived, deleted_at, created_at, updated_at FROM vaults WHERE user_id = ?1")
        .map_err(util::db_err)?;
    let list: Vec<_> = stmt
        .query_map([u.id], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "folderId": r.get::<_, Option<i64>>(1)?, "data": r.get::<_, String>(2)?,
                "archived": r.get::<_, bool>(3)?, "deletedAt": r.get::<_, Option<i64>>(4)?,
                "createdAt": r.get::<_, i64>(5)?, "updatedAt": r.get::<_, i64>(6)?,
            }))
        })
        .map_err(util::db_err)?
        .filter_map(Result::ok)
        .collect();
    ok_json(StatusCode::OK, json!(list))
}

pub async fn vault_create(State(app): State<AppState>, u: User, body: Bytes) -> Res {
    let req: VaultReq = parse(&body)?;
    if !valid_vault(&app, &u, &req) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid vault"));
    }
    let t = now();
    let db = app.db();
    db.execute(
        "INSERT INTO vaults (user_id, folder_id, data_enc, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![u.id, req.folder_id, req.data, t],
    )
    .map_err(util::db_err)?;
    ok_json(StatusCode::CREATED, json!({ "id": db.last_insert_rowid() }))
}

pub async fn vault_update(State(app): State<AppState>, u: User, Path(id): Path<i64>, body: Bytes) -> Res {
    let req: VaultReq = parse(&body)?;
    if !valid_vault(&app, &u, &req) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid vault"));
    }
    let n = app
        .db()
        .execute(
            "UPDATE vaults SET folder_id = ?1, data_enc = ?2, updated_at = ?3 WHERE id = ?4 AND user_id = ?5",
            params![req.folder_id, req.data, now(), id, u.id],
        )
        .map_err(util::db_err)?;
    if n == 0 {
        return Err(err(StatusCode::NOT_FOUND, "vault not found"));
    }
    no_content()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StateReq {
    archived: Option<bool>,
    trashed: Option<bool>,
    /// Present (even as null) means "move to this folder"; null is the top level.
    #[serde(default, deserialize_with = "present")]
    folder_id: Option<Option<i64>>,
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    Option::deserialize(d).map(Some)
}

pub async fn vault_state(State(app): State<AppState>, u: User, Path(id): Path<i64>, body: Bytes) -> Res {
    let req: StateReq = parse(&body)?;
    if let Some(f) = req.folder_id {
        if !owns_folder(&app, u.id, f) {
            return Err(err(StatusCode::BAD_REQUEST, "invalid folder"));
        }
    }
    let db = app.db();
    if let Some(f) = req.folder_id {
        db.execute("UPDATE vaults SET folder_id = ?1 WHERE id = ?2 AND user_id = ?3", params![f, id, u.id]).map_err(util::db_err)?;
    }
    if let Some(a) = req.archived {
        db.execute("UPDATE vaults SET archived = ?1 WHERE id = ?2 AND user_id = ?3", params![a, id, u.id]).map_err(util::db_err)?;
    }
    if let Some(t) = req.trashed {
        let deleted_at = t.then(now);
        db.execute("UPDATE vaults SET deleted_at = ?1 WHERE id = ?2 AND user_id = ?3", params![deleted_at, id, u.id]).map_err(util::db_err)?;
    }
    no_content()
}

pub async fn vault_delete(State(app): State<AppState>, u: User, Path(id): Path<i64>) -> Res {
    let n = app
        .db()
        .execute("DELETE FROM vaults WHERE id = ?1 AND user_id = ?2 AND deleted_at IS NOT NULL", params![id, u.id])
        .map_err(util::db_err)?;
    if n == 0 {
        return Err(err(StatusCode::BAD_REQUEST, "move the vault to trash first"));
    }
    no_content()
}

pub async fn empty_trash(State(app): State<AppState>, u: User) -> Res {
    app.db().execute("DELETE FROM vaults WHERE user_id = ?1 AND deleted_at IS NOT NULL", [u.id]).map_err(util::db_err)?;
    no_content()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
struct ImportFolder {
    #[serde(rename = "ref")]
    reference: String,
    name: String,
    color: String,
    #[serde(default)]
    parent_ref: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ImportVault {
    #[serde(default)]
    folder_ref: String,
    data: String,
    #[serde(default)]
    archived: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportReq {
    folders: Vec<ImportFolder>,
    vaults: Vec<ImportVault>,
}

pub async fn import(State(app): State<AppState>, ClientIp(ip): ClientIp, u: User, body: Bytes) -> Res {
    let req: ImportReq = parse(&body)?;
    if req.folders.iter().any(|f| !valid_folder(&f.name, &f.color)) || req.vaults.iter().any(|v| v.data.is_empty() || v.data.len() > MAX_VAULT_DATA) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid item in import"));
    }
    let t = now();
    {
        let mut db = app.db();
        let tx = db.transaction().map_err(util::db_err)?;
        let mut refs = HashMap::new();
        for f in &req.folders {
            tx.execute("INSERT INTO folders (user_id, name_enc, color, created_at) VALUES (?1, ?2, ?3, ?4)", params![u.id, f.name, f.color, t])
                .map_err(util::db_err)?;
            refs.insert(f.reference.as_str(), tx.last_insert_rowid());
        }
        // Second pass: parents may appear after their children in the file.
        for f in req.folders.iter().filter(|f| !f.parent_ref.is_empty()) {
            if let (Some(id), Some(parent)) = (refs.get(f.reference.as_str()), refs.get(f.parent_ref.as_str())) {
                if id != parent {
                    tx.execute("UPDATE folders SET parent_id = ?1 WHERE id = ?2", params![parent, id]).map_err(util::db_err)?;
                }
            }
        }
        for v in &req.vaults {
            tx.execute(
                "INSERT INTO vaults (user_id, folder_id, data_enc, archived, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![u.id, refs.get(v.folder_ref.as_str()), v.data, v.archived, t],
            )
            .map_err(util::db_err)?;
        }
        tx.commit().map_err(util::db_err)?;
    }
    app.audit(u.id, &u.username, "import", &ip, &format!("{} vaults", req.vaults.len()));
    ok_json(StatusCode::OK, json!({ "folders": req.folders.len(), "vaults": req.vaults.len() }))
}
