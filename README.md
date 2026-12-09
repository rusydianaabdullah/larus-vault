# Larus Vault

A small, self-hosted, zero-knowledge password vault. It runs as one Rust binary in a ~20 MB Docker image and comes with an installable PWA frontend.

Everything is encrypted in the browser before it leaves your device. The server stores only ciphertext, inside a database file that is itself encrypted.

## Features

**Vaults**
- Each vault has a name, folder, username, password, domain and remark, plus any number of additional *label / key / value* items. Values are always masked, with reveal and copy buttons.
- Finder-style list: folders come first and expand to show subfolders and vaults. Quick search, column sorting and pagination sit in a table whose header and footer stay fixed.
- Nested folders with custom colors.
- Archive and Trash (soft delete), with restore and delete forever.
- Multi-select for bulk archive, trash, restore, delete and move to folder (dropdown or drag and drop onto a folder).
- Clone a vault in one click.
- Password generator with length and character-set options and an "avoid ambiguous characters" switch.
- The domain opens as a link in a new tab. Copied values are wiped from the clipboard after 30 seconds.

**Users and sessions**
- The root admin comes from `.env`. First-time setup needs a one-time code printed in the server logs.
- Only root can add users. New users get an invite link by email and set their own password.
- Password change, and forgot password by email combined with a **recovery code**, so a reset keeps the vault data.
- At most 5 sessions per user, stored in the database. Each user can see and revoke their own sessions.
- "Keep me signed in" lasts 3 days. Otherwise a session ends after 1 hour idle. Access tokens last 10 minutes.
- Reloading the page doesn't ask you to sign in again (see [Security model](#security-model)).
- Login rate limiting and an audit log.

**Tools**
- Export to:
  - Larus (encrypted)
  - Bitwarden/Vaultwarden (password-protected JSON)
  - Apple Passwords (CSV)
  - Google Password Manager (CSV)
- Import from Larus exports and Bitwarden/Vaultwarden JSON, either plain or password-protected.

**UI**
- Installable PWA that works on phones and desktops.
- Light, dark or system theme.

## Security model

| Layer | What it does |
|---|---|
| Key derivation | The password is stretched **in the browser** with PBKDF2-SHA256 (600,000 iterations), then split by HKDF into an *auth key* and a *wrap key*. |
| Vault data | Each user has a random AES-256-GCM key. Every vault and folder name is encrypted with it in the browser. |
| Server | Stores an Argon2id hash of the auth key, plus ciphertext. It never sees the password or any plaintext. |
| Database file | Encrypted with SQLCipher using `DB_KEY`. |
| Recovery code | 160 random bits, shown once. It wraps the same user key, so a password reset can keep the data. Without it, a reset starts with an empty vault. |
| Sessions | Refresh token in an `HttpOnly`, `SameSite=Strict` cookie, rotated on every use. The access token lives only in memory. |
| Staying unlocked across reloads | The user key is kept in IndexedDB, wrapped twice: once by a **non-extractable** device key that never leaves the browser, and once by a per-session key that the server hands out only with a valid refresh cookie. When the session ends (logout, idle timeout, revocation or password change), the stored copy can no longer be decrypted. |
| Transport and headers | Meant to run behind HTTPS. Strict CSP, HSTS, `X-Frame-Options: DENY`, `no-referrer`. |
| Runtime | Distroless image, non-root user, read-only filesystem, all capabilities dropped. |

## Quick start

No need to clone the repository. Create a folder with two files:

```bash
mkdir larus-vault && cd larus-vault
```

**`compose.yml`**

```yaml
services:
  vault:
    image: rusydianaabdullah/larus-vault:latest
    container_name: larus-vault
    restart: unless-stopped
    env_file: .env
    environment:
      DB_PATH: /data/vault.db
    volumes:
      - ./data:/data
    # Bound to localhost only: put your reverse proxy (nginx/Caddy/Traefik) in front for HTTPS.
    ports:
      - "127.0.0.1:${HOST_PORT:-8080}:8080"
    read_only: true
    tmpfs:
      - /tmp
    cap_drop: [ALL]
    security_opt:
      - no-new-privileges:true
    mem_limit: 256m
    pids_limit: 100
    logging:
      driver: json-file
      options: { max-size: "10m", max-file: "3" }
```

**`.env`** (generate `DB_KEY` and `SECRET_KEY` with `openssl rand -hex 32` and paste the values in)

```bash
APP_URL=https://vault.example.com        # public URL (used for email links and secure cookies)
DB_KEY=<64 hex characters>               # SQLCipher key — back it up separately!
SECRET_KEY=<64 hex characters>           # token signing key
ROOT_USERNAME=you@example.com
ROOT_EMAIL=you@example.com
# SMTP_* for forgot password and invites (optional, see Configuration)
```

Start it:

```bash
mkdir -p data && sudo chown 65532:65532 data   # the container runs as non-root user 65532
docker compose up -d
docker compose logs vault     # copy the FIRST-TIME SETUP code
```

The image is [`rusydianaabdullah/larus-vault`](https://hub.docker.com/r/rusydianaabdullah/larus-vault) on Docker Hub (tags: `latest`, `0.2.0`, `0.1.0`).

Open the site and choose **First-time setup**. Enter the root username, the setup code and a strong password, then store the recovery code somewhere offline.

> ⚠️ If you lose `DB_KEY`, the database can never be opened again. Back up `data/` and `DB_KEY` separately.

### Build from source

```bash
git clone https://github.com/rusydianaabdullah/larus-vault.git
cd larus-vault
cp .env.example .env    # then edit it as above
docker compose up -d --build
```

## Configuration

| Variable | Default | Description |
|---|---|---|
| `APP_URL` | `http://localhost:8080` | Public URL. Must be `https://` in production. |
| `DB_KEY` | — | 64 hex characters. Required. |
| `SECRET_KEY` | — | At least 32 characters. Required. |
| `ROOT_USERNAME` | — | Root admin username. Required. |
| `ROOT_EMAIL` | — | Root email, used for password resets. |
| `TRUST_PROXY` | `true` | Read the client IP from `X-Real-IP` / `X-Forwarded-For`. |
| `HOST_PORT` | `8080` | Port published on `127.0.0.1`. |
| `SMTP_HOST`, `SMTP_PORT` | —, `587` | Mail server. |
| `SMTP_SECURITY` | `starttls` | `starttls`, `tls` (port 465) or `none`. |
| `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | — | Mail credentials and sender. |

## Reverse proxy

The container is published only on `127.0.0.1:${HOST_PORT}`. Put any HTTPS proxy in front of it.

**nginx**

```nginx
location / {
  proxy_pass http://127.0.0.1:8080;
  proxy_set_header Host              $http_host;
  proxy_set_header X-Real-IP         $remote_addr;
  proxy_set_header X-Forwarded-For   $proxy_add_x_forwarded_for;
  proxy_set_header X-Forwarded-Proto https;
  client_max_body_size 25M;
}
```

The `X-Real-IP` header matters. Without it every visitor shares the proxy's IP, so 5 failed logins would lock everyone out.

**Traefik (Docker)**: run `cp compose.override.example.yml compose.override.yml` and set your host name. That file is gitignored.

## Moving to another password manager

Go to **Tools › Export** and pick a format:

| Format | Encrypted | Import it in |
|---|---|---|
| Larus Vault | ✅ | Larus Vault (full backup, keeps folders and archive state) |
| Bitwarden / Vaultwarden JSON | ✅ | Bitwarden › Tools › Import data › *Bitwarden (json)* |
| Apple Passwords CSV | ❌ | Passwords app (macOS) › File › Import Passwords |
| Google Password Manager CSV | ❌ | passwords.google.com › Settings › Import passwords |

Username, password, URL and TOTP map to each manager's own fields. Additional items become hidden custom fields in Bitwarden, and go into the notes in the CSV formats. Delete CSV files right after you import them.

## Development

```
server/   Rust backend (axum, rusqlite + SQLCipher, argon2, lettre). Embeds the built frontend.
web/      Svelte 5 + Vite PWA. All cryptography lives in web/src/lib/crypto.js.
```

```bash
# frontend (proxies /api to :8080)
cd web && npm install && npm run dev

# backend
cd web && npm run build          # outputs to server/dist (embedded into the binary)
cd server && DB_PATH=./dev.db DB_KEY=$(openssl rand -hex 32) SECRET_KEY=$(openssl rand -hex 32) \
  ROOT_USERNAME=admin APP_URL=http://localhost:5173 cargo run --release
```

## Backup and restore

- **Server:** stop the container, copy `data/`, and keep `DB_KEY` somewhere safe.
- **Per user:** Tools › Export › *Larus Vault (encrypted)* produces a password-protected file you can import again later.

## License

[MIT](LICENSE)
