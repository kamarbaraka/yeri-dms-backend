# brisk-dms-backend

## 1. Project Overview
`brisk-dms-backend` is a Rust (Axum) REST API that provides a secure backend for a Document Management System (DMS). It integrates with **Alfresco ECM** (CMIS + Alfresco Public REST APIs) for document and user provisioning, and persists application metadata in **PostgreSQL**.

### Key features
- JWT Bearer authentication with centralized validation middleware
- Server-side session validation and revocation via `dmsapp.user_session`
- Role-based access control (RBAC)
  - Admin-only role and user management
  - Owner-or-admin access for certain resources
- File upload to Alfresco via CMIS (streamed via temp file spooling)
- File groups and categories management
- Prometheus metrics endpoint and readiness checks (DB + Alfresco)

### Architecture summary
- **Monolith REST API** following Clean Architecture style layering:
  - **Routes/Controllers** (`src/api/*`)
  - **Services** (`src/services/*`)
  - **Repositories** (`src/repositories/*`)
  - **Integrations** (`src/integrations/alfresco/*`)
  - **Observability** (`src/observability/*`)

## 2. Technology Stack
- **Language**
  - Rust (edition 2024)
- **Web framework**
  - Axum 0.8
- **Database**
  - PostgreSQL (target: 16+)
  - SQLx 0.8 (async, pooled)
- **Auth/Security**
  - `jwt-simple` (HS256)
  - Session table validation (`dmsapp.user_session`) for revocation and expiry
- **External integrations**
  - Alfresco ECM
    - CMIS Browser binding for documents
    - Alfresco Public API for People provisioning
- **Observability**
  - `tracing` JSON logs
  - Prometheus metrics

## 3. Environment Setup
This project is configured via environment variables and ships with `environment.sh`.

### 3.1 Required variables
The configuration loader (`src/config/app_config.rs`) requires the following to be present and non-empty:

```bash
export DB_HOST="localhost"
export DB_NAME="dmsapp"
export DB_USER="dmsapp"
export DB_PASSWORD="dmsapp"
export DB_SEED_DIR="/absolute/path/to/src/resources/db"

export SSL_BYPASS_LIST="192.168.100.6,102.210.148.33,localhost"
export ALLOWED_CORS_ORIGINS="https://example.com,http://localhost:3000"

export ALFRESCO_PROTOCOL="http"
export ALFRESCO_HOST="102.210.148.33"
export ALFRESCO_PORT="8080"

export JWT_SECRET="<your-secret>"
```

- **DB_HOST**: Postgres host (and optional port if you embed it, e.g. `localhost:5432`).
- **DB_NAME**: Database name.
- **DB_USER**: Database username.
- **DB_PASSWORD**: Database password.
- **DB_SEED_DIR**: Absolute path to DB seed/migration SQL directory.
- **SSL_BYPASS_LIST**: Comma-separated hostnames allowed for TLS verification bypass (used for Alfresco HTTP client when needed).
- **ALLOWED_CORS_ORIGINS**: Comma-separated allowlist used by CORS layer.
- **ALFRESCO_PROTOCOL/HOST/PORT**: Alfresco base connection details.
- **JWT_SECRET**: HS256 signing secret for JWT.

### 3.2 Optional variables
```bash
export SERVER_PORT="8080"       # Default: 8080
export DB_SEED_ENABLED="true"   # Default: true
export JWT_EXPIRY_MS="259200000" # Or set JWT_EXP_SECONDS
export JWT_EXP_SECONDS="3600"   # Used only if JWT_EXPIRY_MS is not set
```

- **SERVER_PORT**: REST API port.
- **DB_SEED_ENABLED**: Enables DB seeding/migration at startup (defaults to `true`).
- **JWT_EXPIRY_MS / JWT_EXP_SECONDS**: Token/session expiration window used at login.

## 4. Prerequisites
- **Rust toolchain** compatible with the codebase (see `rust_alfresco_backend_rules.md` guidance; target Rust 1.93.1)
- **PostgreSQL** 16+
- Network access to:
  - Postgres (`DB_HOST`)
  - Alfresco (`ALFRESCO_HOST:ALFRESCO_PORT`)

## 5. Build Instructions
```bash
cargo build
```

Clean build:
```bash
cargo clean && cargo build
```

## 6. Run Instructions
Load environment variables and run:

```bash
source ./environment.sh
cargo run
```

## 7. API Base URL
The server listens on:

```text
http://localhost:8080
```

## 8. Sample Requests
### 8.1 Login (get JWT)
```bash
curl -X POST "http://localhost:8080/auth/login" \
  -H "Content-Type: application/json" \
  -d '{"username":"admin","password":"admin"}'
```

### 8.2 List users (admin-only)
```bash
curl -X GET "http://localhost:8080/user/all?page=1&page_size=10" \
  -H "Authorization: Bearer <token>"
```

### 8.3 Upload file (multipart)
```bash
curl -X POST "http://localhost:8080/file/upload" \
  -H "Authorization: Bearer <token>" \
  -F "file_name=example.pdf" \
  -F "file_group_id=1" \
  -F "file=@./example.pdf"
```

## 9. Logging & Monitoring
- **Logs**: emitted to stdout as structured JSON via `tracing`.
- **Log levels**: controlled by `RUST_LOG` (e.g. `export RUST_LOG=info`).
- **Health/Readiness**:
  - `GET /health`
  - `GET /ready` (checks DB + Alfresco discovery)
- **Metrics**:
  - `GET /metrics` (Prometheus text format)

## 10. Troubleshooting
- **Startup fails due to missing env vars**
  - Ensure all required exports exist and `DB_SEED_DIR` points to an existing directory.

- **401 Unauthorized on secured endpoints**
  - Ensure `Authorization: Bearer <token>` is set.
  - Ensure token is not expired and session is not revoked in `dmsapp.user_session`.

- **403 Forbidden**
  - The authenticated account may be inactive, or you may lack required permissions (admin/owner checks).
