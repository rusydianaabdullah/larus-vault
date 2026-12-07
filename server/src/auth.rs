use axum::{
    body::Bytes,
    extract::{FromRequestParts, Path, State},
    http::{header, request::Parts, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    util::{self, err, no_content, now, ok_json, parse, sha256hex, ClientIp, Res},
    AppState,
};

const REFRESH_COOKIE: &str = "lv_rt";
const REMEMBER_TTL: i64 = 3 * 86400;
const IDLE_TTL: i64 = 3600;
const MAX_SESSIONS: i64 = 5;
const MIN_KDF_ITER: i64 = 600_000;
const RESET_TTL: i64 = 3600;
const INVITE_TTL: i64 = 72 * 3600;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub is_root: bool,
    #[serde(skip)]
    pub sid: String,
}

impl FromRequestParts<AppState> for User {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, Response> {
        let unauthorized = || err(StatusCode::UNAUTHORIZED, "unauthorized");
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(unauthorized)?;
        let (uid, sid) = app.parse_access(token).ok_or_else(unauthorized)?;
        app.db()
            .query_row(
                "SELECT u.id, u.username, u.email, u.is_root FROM sessions s JOIN users u ON u.id = s.user_id
                 WHERE s.id = ?1 AND s.user_id = ?2 AND s.expires_at > ?3",
                params![sid, uid, now()],
                |r| Ok(User { id: r.get(0)?, username: r.get(1)?, email: r.get(2)?, is_root: r.get(3)?, sid: sid.clone() }),
            )
            .map_err(|_| unauthorized())
    }
}

/// Root-only guard.
pub struct Root(pub User);

impl FromRequestParts<AppState> for Root {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, Response> {
        let u = User::from_request_parts(parts, app).await?;
        if !u.is_root {
            return Err(err(StatusCode::FORBIDDEN, "forbidden"));
        }
        Ok(Root(u))
    }
}

/// Everything the browser derives from a password; the server stores it opaquely.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyMaterial {
    salt: String,
    iter: i64,
    auth_key: String,
    protected_key: String,
    #[serde(default)]
    recovery_key: String,
}

fn is_b64(s: &str) -> bool {
    (16..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

impl KeyMaterial {
    fn valid(&self, need_recovery: bool) -> bool {
        is_b64(&self.salt)
            && is_b64(&self.auth_key)
            && (MIN_KDF_ITER..=10_000_000).contains(&self.iter)
            && (20..=512).contains(&self.protected_key.len())
            && (!need_recovery || (20..=512).contains(&self.recovery_key.len()))
    }
}

fn invalid_keys() -> Response {
    err(StatusCode::BAD_REQUEST, "invalid key material")
}

fn too_many(msg: &str) -> Response {
    err(StatusCode::TOO_MANY_REQUESTS, msg)
}

pub async fn status(State(app): State<AppState>) -> Res {
    let needs_setup = !app.setup_code.lock().unwrap().is_empty();
    ok_json(StatusCode::OK, json!({ "needsSetup": needs_setup, "mail": !app.cfg.smtp_host.is_empty() }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsernameReq {
    username: String,
}

pub async fn prelogin(State(app): State<AppState>, body: Bytes) -> Res {
    let req: UsernameReq = parse(&body)?;
    let found: Option<(String, i64)> = app
        .db()
        .query_row("SELECT kdf_salt, kdf_iter FROM users WHERE username = ?1 AND auth_hash != ''", [&req.username], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(util::db_err)?;
    // Unknown usernames get a deterministic fake salt so they look like real ones.
    let (salt, iter) = found.unwrap_or_else(|| {
        let mac = util::hmac_b64(&app.cfg.secret, format!("salt:{}", req.username.to_lowercase()).as_bytes());
        (util::b64std(&mac[..16]), MIN_KDF_ITER)
    });
    ok_json(StatusCode::OK, json!({ "salt": salt, "iter": iter }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupReq {
    code: String,
    username: String,
    keys: KeyMaterial,
}

pub async fn setup(State(app): State<AppState>, ClientIp(ip): ClientIp, body: Bytes) -> Res {
    let req: SetupReq = parse(&body)?;
    let key = [format!("setup:{ip}")];
    if app.limiter.blocked(&key) {
        return Err(too_many("too many attempts, try again later"));
    }
    let mut setup_code = app.setup_code.lock().unwrap();
    let code: String = req.code.trim().replace(' ', "").to_uppercase();
    if setup_code.is_empty() || !util::ct_eq(code.as_bytes(), setup_code.as_bytes()) || !req.username.eq_ignore_ascii_case(&app.cfg.root_user) {
        app.limiter.fail(&key);
        return Err(err(StatusCode::BAD_REQUEST, "invalid username or setup code"));
    }
    if !req.keys.valid(true) {
        return Err(invalid_keys());
    }
    let k = &req.keys;
    let n = app
        .db()
        .execute(
            "UPDATE users SET kdf_salt = ?1, kdf_iter = ?2, auth_hash = ?3, protected_key = ?4, recovery_key = ?5, updated_at = ?6
             WHERE is_root = 1 AND auth_hash = ''",
            params![k.salt, k.iter, util::hash_auth_key(&k.auth_key), k.protected_key, k.recovery_key, now()],
        )
        .map_err(util::db_err)?;
    if n != 1 {
        return Err(err(StatusCode::CONFLICT, "already set up"));
    }
    setup_code.clear();
    drop(setup_code);
    app.audit(0, &app.cfg.root_user, "setup", &ip, "");
    no_content()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LoginReq {
    username: String,
    auth_key: String,
    #[serde(default)]
    remember: bool,
}

fn user_agent(headers: &HeaderMap) -> String {
    headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
}

pub async fn login(State(app): State<AppState>, ClientIp(ip): ClientIp, headers: HeaderMap, body: Bytes) -> Res {
    let req: LoginReq = parse(&body)?;
    let keys = [format!("ip:{ip}"), format!("user:{}", req.username.to_lowercase())];
    if app.limiter.blocked(&keys) {
        app.audit(0, &req.username, "login_blocked", &ip, "");
        return Err(too_many("too many failed attempts, try again in 15 minutes"));
    }
    let found: Option<(User, String)> = app
        .db()
        .query_row(
            "SELECT id, username, email, is_root, auth_hash FROM users WHERE username = ?1 AND auth_hash != ''",
            [&req.username],
            |r| Ok((User { id: r.get(0)?, username: r.get(1)?, email: r.get(2)?, is_root: r.get(3)?, sid: String::new() }, r.get(4)?)),
        )
        .optional()
        .map_err(util::db_err)?;
    let user = match found {
        Some((u, stored)) if util::verify_auth_key(&stored, &req.auth_key) => u,
        other => {
            if other.is_none() {
                util::dummy_verify(&req.auth_key);
            }
            app.limiter.fail(&keys);
            app.audit(other.map_or(0, |(u, _)| u.id), &req.username, "login_failed", &ip, "");
            return Err(err(StatusCode::UNAUTHORIZED, "invalid username or password"));
        }
    };
    app.limiter.reset(&keys);
    let ua = user_agent(&headers);
    let (sid, cookie) = create_session(&app, user.id, req.remember, &ip, &ua)?;
    app.audit(user.id, &user.username, "login", &ip, &util::device_name(&ua));
    auth_response(&app, &user, &sid, cookie)
}

fn create_session(app: &AppState, user_id: i64, remember: bool, ip: &str, ua: &str) -> Result<(String, HeaderValue), Response> {
    let (sid, secret) = (util::rand_token(16), util::rand_token(32));
    let t = now();
    let ttl = if remember { REMEMBER_TTL } else { IDLE_TTL };
    let db = app.db();
    db.execute(
        "INSERT INTO sessions (id, user_id, token_hash, device, ip, remember, created_at, last_used_at, expires_at, client_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9)",
        params![sid, user_id, sha256hex(&format!("{sid}.{secret}")), util::device_name(ua), ip, remember, t, t + ttl, util::b64std(&util::random_bytes(32))],
    )
    .map_err(util::db_err)?;
    // Keep only the newest sessions; the oldest devices are signed out.
    db.execute(
        "DELETE FROM sessions WHERE user_id = ?1 AND id NOT IN
         (SELECT id FROM sessions WHERE user_id = ?1 ORDER BY last_used_at DESC, created_at DESC LIMIT ?2)",
        params![user_id, MAX_SESSIONS],
    )
    .map_err(util::db_err)?;
    let cookie = refresh_cookie(app, &format!("{sid}.{secret}"), remember);
    Ok((sid, cookie))
}

fn refresh_cookie(app: &AppState, value: &str, remember: bool) -> HeaderValue {
    let mut c = format!("{REFRESH_COOKIE}={value}; Path=/api/auth; HttpOnly; SameSite=Strict");
    if app.cfg.app_url.starts_with("https://") {
        c.push_str("; Secure");
    }
    if value.is_empty() {
        c.push_str("; Max-Age=0");
    } else if remember {
        c.push_str(&format!("; Max-Age={REMEMBER_TTL}"));
    }
    HeaderValue::from_str(&c).unwrap()
}

fn auth_response(app: &AppState, user: &User, sid: &str, cookie: HeaderValue) -> Res {
    let (protected_key, session_key): (String, String) = app
        .db()
        .query_row(
            "SELECT u.protected_key, s.client_key FROM users u JOIN sessions s ON s.user_id = u.id WHERE u.id = ?1 AND s.id = ?2",
            params![user.id, sid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(util::db_err)?;
    // sessionKey only ever travels with a valid refresh cookie: it unlocks the browser's
    // locally stored vault key, so that copy dies with the session.
    let body = json!({
        "sessionKey": session_key,
        "accessToken": app.issue_access(user.id, sid),
        "expiresIn": util::ACCESS_TTL,
        "user": user,
        "protectedKey": protected_key,
    });
    Ok(([(header::SET_COOKIE, cookie)], axum::Json(body)).into_response())
}

fn read_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|p| p.trim().strip_prefix(&format!("{REFRESH_COOKIE}=")).map(str::to_string))
}

pub async fn refresh(State(app): State<AppState>, ClientIp(ip): ClientIp, headers: HeaderMap) -> Res {
    let expired = |app: &AppState| ([(header::SET_COOKIE, refresh_cookie(app, "", false))], err(StatusCode::UNAUTHORIZED, "session expired")).into_response();
    let Some(cookie) = read_cookie(&headers) else {
        return Err(err(StatusCode::UNAUTHORIZED, "no session"));
    };
    let t = now();
    let found: Option<(String, bool, User)> = app
        .db()
        .query_row(
            "SELECT s.id, s.remember, u.id, u.username, u.email, u.is_root FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = ?1 AND s.expires_at > ?2",
            params![sha256hex(&cookie), t],
            |r| Ok((r.get(0)?, r.get(1)?, User { id: r.get(2)?, username: r.get(3)?, email: r.get(4)?, is_root: r.get(5)?, sid: String::new() })),
        )
        .optional()
        .map_err(util::db_err)?;
    let Some((sid, remember, user)) = found else {
        return Err(expired(&app));
    };
    let ttl = if remember { REMEMBER_TTL } else { IDLE_TTL };
    let secret = util::rand_token(32);
    app.db()
        .execute(
            "UPDATE sessions SET token_hash = ?1, last_used_at = ?2, expires_at = ?3, ip = ?4 WHERE id = ?5",
            params![sha256hex(&format!("{sid}.{secret}")), t, t + ttl, ip, sid],
        )
        .map_err(util::db_err)?;
    let cookie = refresh_cookie(&app, &format!("{sid}.{secret}"), remember);
    auth_response(&app, &user, &sid, cookie)
}

pub async fn logout(State(app): State<AppState>, headers: HeaderMap) -> Res {
    if let Some(c) = read_cookie(&headers) {
        let _ = app.db().execute("DELETE FROM sessions WHERE token_hash = ?1", [sha256hex(&c)]);
    }
    Ok(([(header::SET_COOKIE, refresh_cookie(&app, "", false))], StatusCode::NO_CONTENT).into_response())
}

fn create_token(app: &AppState, user_id: i64, kind: &str, ttl: i64) -> String {
    let token = util::rand_token(32);
    let db = app.db();
    let _ = db.execute("DELETE FROM tokens WHERE user_id = ?1 AND kind = ?2", params![user_id, kind]);
    let _ = db.execute(
        "INSERT INTO tokens (token_hash, user_id, kind, expires_at) VALUES (?1, ?2, ?3, ?4)",
        params![sha256hex(&token), user_id, kind, now() + ttl],
    );
    format!("{}/#/{kind}/{token}", app.cfg.app_url)
}

pub async fn forgot(State(app): State<AppState>, ClientIp(ip): ClientIp, body: Bytes) -> Res {
    let req: UsernameReq = parse(&body)?;
    let key = [format!("forgot:{ip}")];
    if app.limiter.blocked(&key) {
        return Err(too_many("too many requests, try again later"));
    }
    app.limiter.fail(&key); // every request counts: at most 5 emails per 15 minutes per IP
    let found: Option<(i64, String, String)> = app
        .db()
        .query_row(
            "SELECT id, username, email FROM users WHERE (username = ?1 OR email = ?1 COLLATE NOCASE) AND auth_hash != '' AND email != ''",
            [&req.username],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(util::db_err)?;
    if let Some((id, username, email)) = found {
        let link = create_token(&app, id, "reset", RESET_TTL);
        app.send_mail(
            email,
            "Reset your Larus Vault password".into(),
            format!("Hello {username},\n\nOpen this link within 1 hour to reset your password:\n\n{link}\n\nYou will need your recovery code to keep your vault data.\nIf you did not ask for this, ignore this email.\n"),
        );
        app.audit(id, &username, "reset_requested", &ip, "");
    }
    ok_json(StatusCode::OK, json!({ "message": "If the account exists, a reset link has been sent." }))
}

struct TokenRow {
    user_id: i64,
    kind: String,
    username: String,
    recovery_key: String,
}

fn lookup_token(app: &AppState, ip: &str, token: &str) -> Result<TokenRow, Response> {
    let key = [format!("token:{ip}")];
    if app.limiter.blocked(&key) {
        return Err(too_many("too many attempts, try again later"));
    }
    let row = app
        .db()
        .query_row(
            "SELECT t.user_id, t.kind, u.username, u.recovery_key FROM tokens t JOIN users u ON u.id = t.user_id
             WHERE t.token_hash = ?1 AND t.expires_at > ?2",
            params![sha256hex(token), now()],
            |r| Ok(TokenRow { user_id: r.get(0)?, kind: r.get(1)?, username: r.get(2)?, recovery_key: r.get(3)? }),
        )
        .optional()
        .map_err(util::db_err)?;
    row.ok_or_else(|| {
        app.limiter.fail(&key);
        err(StatusCode::BAD_REQUEST, "this link is invalid or has expired")
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenReq {
    token: String,
}

pub async fn token_info(State(app): State<AppState>, ClientIp(ip): ClientIp, body: Bytes) -> Res {
    let req: TokenReq = parse(&body)?;
    let t = lookup_token(&app, &ip, &req.token)?;
    ok_json(StatusCode::OK, json!({ "kind": t.kind, "username": t.username, "recoveryKey": t.recovery_key }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenCompleteReq {
    token: String,
    #[serde(default)]
    wipe: bool,
    keys: KeyMaterial,
}

pub async fn token_complete(State(app): State<AppState>, ClientIp(ip): ClientIp, body: Bytes) -> Res {
    let req: TokenCompleteReq = parse(&body)?;
    if !req.keys.valid(true) {
        return Err(invalid_keys());
    }
    let t = lookup_token(&app, &ip, &req.token)?;
    let k = &req.keys;
    let auth_hash = util::hash_auth_key(&k.auth_key);
    {
        let mut db = app.db();
        let tx = db.transaction().map_err(util::db_err)?;
        tx.execute(
            "UPDATE users SET kdf_salt = ?1, kdf_iter = ?2, auth_hash = ?3, protected_key = ?4, recovery_key = ?5, updated_at = ?6 WHERE id = ?7",
            params![k.salt, k.iter, auth_hash, k.protected_key, k.recovery_key, now(), t.user_id],
        )
        .map_err(util::db_err)?;
        if req.wipe || t.kind == "invite" {
            tx.execute("DELETE FROM vaults WHERE user_id = ?1", [t.user_id]).map_err(util::db_err)?;
            tx.execute("DELETE FROM folders WHERE user_id = ?1", [t.user_id]).map_err(util::db_err)?;
        }
        tx.execute("DELETE FROM tokens WHERE user_id = ?1", [t.user_id]).map_err(util::db_err)?;
        tx.execute("DELETE FROM sessions WHERE user_id = ?1", [t.user_id]).map_err(util::db_err)?;
        tx.commit().map_err(util::db_err)?;
    }
    app.audit(t.user_id, &t.username, &format!("{}_completed", t.kind), &ip, if req.wipe { "vault wiped" } else { "" });
    no_content()
}

pub async fn me(State(app): State<AppState>, u: User) -> Res {
    let (salt, iter, pk): (String, i64, String) = app
        .db()
        .query_row("SELECT kdf_salt, kdf_iter, protected_key FROM users WHERE id = ?1", [u.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(util::db_err)?;
    ok_json(StatusCode::OK, json!({ "user": u, "salt": salt, "iter": iter, "protectedKey": pk }))
}

fn verify_current(app: &AppState, u: &User, ip: &str, auth_key: &str) -> Result<(), Response> {
    let key = [format!("pw:{}", u.username)];
    if app.limiter.blocked(&key) {
        return Err(too_many("too many failed attempts, try again later"));
    }
    let stored: String = app.db().query_row("SELECT auth_hash FROM users WHERE id = ?1", [u.id], |r| r.get(0)).map_err(util::db_err)?;
    if !util::verify_auth_key(&stored, auth_key) {
        app.limiter.fail(&key);
        app.audit(u.id, &u.username, "password_check_failed", ip, "");
        return Err(err(StatusCode::BAD_REQUEST, "current password is wrong"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChangePasswordReq {
    current_auth_key: String,
    keys: KeyMaterial,
}

pub async fn change_password(State(app): State<AppState>, ClientIp(ip): ClientIp, u: User, body: Bytes) -> Res {
    let req: ChangePasswordReq = parse(&body)?;
    if !req.keys.valid(false) {
        return Err(invalid_keys());
    }
    verify_current(&app, &u, &ip, &req.current_auth_key)?;
    let k = &req.keys;
    let auth_hash = util::hash_auth_key(&k.auth_key);
    {
        let db = app.db();
        db.execute(
            "UPDATE users SET kdf_salt = ?1, kdf_iter = ?2, auth_hash = ?3, protected_key = ?4, updated_at = ?5 WHERE id = ?6",
            params![k.salt, k.iter, auth_hash, k.protected_key, now(), u.id],
        )
        .map_err(util::db_err)?;
        let _ = db.execute("DELETE FROM sessions WHERE user_id = ?1 AND id != ?2", params![u.id, u.sid]);
    }
    app.audit(u.id, &u.username, "password_changed", &ip, "other sessions signed out");
    no_content()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RecoveryReq {
    current_auth_key: String,
    recovery_key: String,
}

pub async fn rotate_recovery(State(app): State<AppState>, ClientIp(ip): ClientIp, u: User, body: Bytes) -> Res {
    let req: RecoveryReq = parse(&body)?;
    if !(20..=512).contains(&req.recovery_key.len()) {
        return Err(err(StatusCode::BAD_REQUEST, "invalid recovery key"));
    }
    verify_current(&app, &u, &ip, &req.current_auth_key)?;
    app.db()
        .execute("UPDATE users SET recovery_key = ?1, updated_at = ?2 WHERE id = ?3", params![req.recovery_key, now(), u.id])
        .map_err(util::db_err)?;
    app.audit(u.id, &u.username, "recovery_code_rotated", &ip, "");
    no_content()
}

pub async fn sessions(State(app): State<AppState>, u: User) -> Res {
    let db = app.db();
    let mut stmt = db
        .prepare("SELECT id, device, ip, remember, created_at, last_used_at, expires_at FROM sessions WHERE user_id = ?1 AND expires_at > ?2 ORDER BY last_used_at DESC")
        .map_err(util::db_err)?;
    let list: Vec<_> = stmt
        .query_map(params![u.id, now()], |r| {
            let id: String = r.get(0)?;
            Ok(json!({
                "current": id == u.sid, "id": id, "device": r.get::<_, String>(1)?, "ip": r.get::<_, String>(2)?,
                "remember": r.get::<_, bool>(3)?, "createdAt": r.get::<_, i64>(4)?, "lastUsedAt": r.get::<_, i64>(5)?, "expiresAt": r.get::<_, i64>(6)?,
            }))
        })
        .map_err(util::db_err)?
        .filter_map(Result::ok)
        .collect();
    ok_json(StatusCode::OK, json!(list))
}

pub async fn revoke_session(State(app): State<AppState>, ClientIp(ip): ClientIp, u: User, Path(id): Path<String>) -> Res {
    let _ = app.db().execute("DELETE FROM sessions WHERE id = ?1 AND user_id = ?2", params![id, u.id]);
    app.audit(u.id, &u.username, "session_revoked", &ip, "");
    no_content()
}

pub async fn audit_list(State(app): State<AppState>, u: User) -> Res {
    let db = app.db();
    let (sql, uid) = if u.is_root {
        ("SELECT username, action, ip, detail, created_at FROM audit WHERE ?1 = ?1 ORDER BY id DESC LIMIT 300", 0)
    } else {
        ("SELECT username, action, ip, detail, created_at FROM audit WHERE user_id = ?1 ORDER BY id DESC LIMIT 300", u.id)
    };
    let mut stmt = db.prepare(sql).map_err(util::db_err)?;
    let list: Vec<_> = stmt
        .query_map([uid], |r| {
            Ok(json!({
                "username": r.get::<_, String>(0)?, "action": r.get::<_, String>(1)?, "ip": r.get::<_, String>(2)?,
                "detail": r.get::<_, String>(3)?, "createdAt": r.get::<_, i64>(4)?,
            }))
        })
        .map_err(util::db_err)?
        .filter_map(Result::ok)
        .collect();
    ok_json(StatusCode::OK, json!(list))
}

pub async fn audit_export(State(app): State<AppState>, ClientIp(ip): ClientIp, u: User) -> Res {
    app.audit(u.id, &u.username, "export", &ip, "");
    no_content()
}

pub async fn users(State(app): State<AppState>, _root: Root) -> Res {
    let db = app.db();
    let mut stmt = db
        .prepare("SELECT id, username, email, is_root, auth_hash != '', created_at FROM users ORDER BY is_root DESC, username")
        .map_err(util::db_err)?;
    let list: Vec<_> = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "username": r.get::<_, String>(1)?, "email": r.get::<_, String>(2)?,
                "isRoot": r.get::<_, bool>(3)?, "active": r.get::<_, bool>(4)?, "createdAt": r.get::<_, i64>(5)?,
            }))
        })
        .map_err(util::db_err)?
        .filter_map(Result::ok)
        .collect();
    ok_json(StatusCode::OK, json!(list))
}

fn send_invite(app: &AppState, user_id: i64, username: &str, email: &str) -> (String, bool) {
    let link = create_token(app, user_id, "invite", INVITE_TTL);
    if app.cfg.smtp_host.is_empty() || email.is_empty() {
        return (link, false);
    }
    app.send_mail(
        email.to_string(),
        "You are invited to Larus Vault".into(),
        format!("Hello {username},\n\nAn account was created for you. Open this link within 72 hours to set your password:\n\n{link}\n"),
    );
    (link, true)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserCreateReq {
    username: String,
    email: String,
}

fn valid_username(s: &str) -> bool {
    (3..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub async fn user_create(State(app): State<AppState>, ClientIp(ip): ClientIp, Root(u): Root, body: Bytes) -> Res {
    let req: UserCreateReq = parse(&body)?;
    let email = req.email.trim();
    if !valid_username(&req.username) {
        return Err(err(StatusCode::BAD_REQUEST, "username must be 3-32 characters: letters, digits, dot, dash or underscore"));
    }
    if email.len() > 254 || !email.contains('@') || email.contains(['\r', '\n']) {
        return Err(err(StatusCode::BAD_REQUEST, "a valid email is required"));
    }
    let t = now();
    let id = {
        let db = app.db();
        db.execute("INSERT INTO users (username, email, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)", params![req.username, email, t])
            .map_err(|_| err(StatusCode::CONFLICT, "username already exists"))?;
        db.last_insert_rowid()
    };
    let (link, emailed) = send_invite(&app, id, &req.username, email);
    app.audit(u.id, &u.username, "user_created", &ip, &req.username);
    ok_json(StatusCode::CREATED, json!({ "inviteLink": link, "emailed": emailed }))
}

pub async fn user_invite(State(app): State<AppState>, _root: Root, Path(id): Path<i64>) -> Res {
    let found: Option<(String, String, bool)> = app
        .db()
        .query_row("SELECT username, email, auth_hash != '' FROM users WHERE id = ?1 AND is_root = 0", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .map_err(util::db_err)?;
    let Some((username, email, active)) = found else {
        return Err(err(StatusCode::NOT_FOUND, "user not found"));
    };
    if active {
        return Err(err(StatusCode::CONFLICT, "user already set a password; they can use forgot password"));
    }
    let (link, emailed) = send_invite(&app, id, &username, &email);
    ok_json(StatusCode::OK, json!({ "inviteLink": link, "emailed": emailed }))
}

pub async fn user_delete(State(app): State<AppState>, ClientIp(ip): ClientIp, Root(u): Root, Path(id): Path<i64>) -> Res {
    let username: Option<String> = {
        let db = app.db();
        let name = db
            .query_row("SELECT username FROM users WHERE id = ?1 AND is_root = 0", [id], |r| r.get(0))
            .optional()
            .map_err(util::db_err)?;
        if name.is_some() {
            db.execute("DELETE FROM users WHERE id = ?1 AND is_root = 0", [id]).map_err(util::db_err)?;
        }
        name
    };
    let Some(username) = username else {
        return Err(err(StatusCode::NOT_FOUND, "user not found"));
    };
    app.audit(u.id, &u.username, "user_deleted", &ip, &username);
    no_content()
}
