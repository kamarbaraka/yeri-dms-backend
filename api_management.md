# API Management Guide (brisk-dms-backend)

## 2.1 API Overview
- **Base URL**: `http://localhost:8080`
- **Versioning**: No `/v1` prefix currently (see versioning strategy section for recommendation).
- **Authentication**: JWT Bearer token (`Authorization: Bearer <token>`)
- **Standard response format**:
  - Success responses are typically:
    - `{"status":"success", ... }`
  - Error responses follow:
    ```json
    {
      "status": "error",
      "code": "<CODE>",
      "message": "<message>"
    }
    ```

## 2.2 Authentication & Security

### JWT Flow
1. **Login**: `POST /auth/login`
   - Validates user credentials.
   - Creates a row in `dmsapp.user_session` and persists the issued JWT into `user_session.auth_token`.
2. **Token validation**: enforced centrally by middleware:
   - File: `src/api/middleware/jwt_auth_middleware.rs`
   - Applied in: `src/api/router.rs`
3. **Expiration**:
   - JWT includes `exp`.
   - DB session includes `expires_at`.
4. **Revocation**:
   - Logout (`POST /auth/logout`) revokes the current session (`is_revoked = TRUE`).

### Centralized validation rules
For secured routes, the middleware performs:
- Extract `Authorization: Bearer <token>`
- Verify JWT signature using `JWT_SECRET`
- Reject expired tokens with:
  ```json
  {"status":"error","code":"EXPIREDTOKEN","message":"Token expired"}
  ```
- Validate session:
  - Query (high level):
    ```sql
    SELECT user_session_id, app_user_id
    FROM dmsapp.user_session
    WHERE auth_token = :jwt_token
      AND is_revoked = FALSE
      AND expires_at > CURRENT_TIMESTAMP
    LIMIT 1;
    ```
  - Reject invalid/revoked sessions with:
    ```json
    {"status":"error","code":"UNAUTHORIZED","message":"Invalid or revoked session"}
    ```
- Optional hardening (enabled): block inactive users (`dmsapp.app_user.is_active = FALSE`) with **403**.

### RBAC
- **Admin-only (DB-verified)**
  - Roles endpoints (`/role/*`)
  - User create/list/suspend/activate (`/user/create`, `/user/all`, `/user/{id}/suspend`, `/user/{id}/activate`)
- **Owner-or-admin**
  - File group/category/file lists and details are scoped to owner when not admin.
  - `GET /user/{app_user_id}` allows self, or admin.

### Security best practices
- Use **HTTPS** in production
- Do not log sensitive data (passwords, tokens)
- CORS is allowlist-based via `ALLOWED_CORS_ORIGINS`
- Consider rate limiting (not implemented in codebase today)

## 2.3 API Endpoint Specifications

### System

#### `GET /health`
- **Access**: Public
- **Description**: Liveness probe.
- **Success**: `200` → `{"status":"UP"}`

#### `GET /ready`
- **Access**: Public
- **Description**: Readiness probe; checks DB connectivity and Alfresco discovery endpoint.
- **Success**: `200` → `{"status":"READY"}`
- **Failure**: `503` → `{"status":"NOT_READY"}`

#### `GET /metrics`
- **Access**: Public
- **Description**: Prometheus text endpoint.

---

### Auth

#### `POST /auth/login`
- **Access**: Public
- **Body**:
  ```json
  {"username":"admin","password":"admin"}
  ```
- **Success (200)**:
  ```json
  {
    "token": "<jwt>",
    "profile": {
      "username": "...",
      "first_name": "...",
      "last_name": "...",
      "email": "...",
      "description": "...",
      "profile_url": "",
      "is_active": true,
      "created_at": "...",
      "updated_at": "...",
      "roles": ["admin"]
    }
  }
  ```
- **DB tables**:
  - `dmsapp.app_user`
  - `dmsapp.users_roles`, `dmsapp.user_role`
  - `dmsapp.user_session`

#### `POST /auth/logout`
- **Access**: Authenticated
- **Description**: Revokes current session.
- **Headers**:
  - `Authorization: Bearer <token>`
- **Success (200)**:
  ```json
  {"status":"success","message":"Logout successful"}
  ```

---

### Users

#### `POST /user/create`
- **Access**: Admin only
- **Description**: Creates an Alfresco Person and stores user in `dmsapp.app_user` + assigns roles.
- **Headers**:
  - `Authorization: Bearer <token>`
  - `Content-Type: application/json`
- **Body**:
  ```json
  {
    "username": "jdoe",
    "first_name": "John",
    "last_name": "Doe",
    "email": "jdoe@example.com",
    "description": "Document controller",
    "password": "ChangeMe123!",
    "user_role_ids": [1]
  }
  ```
- **Success (201)**:
  ```json
  {"status":"success","message":"User created successfully"}
  ```
- **DB tables**:
  - `dmsapp.app_user`
  - `dmsapp.users_roles`
  - `dmsapp.user_role`
- **External**:
  - `POST /alfresco/api/-default-/public/alfresco/versions/1/people`

#### `GET /user/all?page=1&page_size=10`
- **Access**: Admin only
- **Success (200)**:
  ```json
  {
    "status": "success",
    "data": [
      {
        "app_user_id": 1,
        "username": "admin",
        "roles": ["admin"],
        "created_at": "...",
        "updated_at": "..."
      }
    ],
    "meta": {
      "pagination": {
        "current_page": 1,
        "page_size": 10,
        "total_pages": 1,
        "total_items": 1
      }
    }
  }
  ```

#### `GET /user/{app_user_id}`
- **Access**: Owner or Admin
- **Success (200)**:
  ```json
  {
    "app_user_id": 1,
    "username": "admin",
    "first_name": "...",
    "last_name": "...",
    "email": "...",
    "description": "...",
    "profile_url": "",
    "roles": [{"user_role_id": 1, "name": "admin"}],
    "is_active": true,
    "created_at": "...",
    "updated_at": "..."
  }
  ```

#### `POST /user/{app_user_id}/suspend`
- **Access**: Admin only
- **Success (200)**:
  ```json
  {"status":"success","message":"User suspended successfully"}
  ```

#### `POST /user/{app_user_id}/activate`
- **Access**: Admin only
- **Success (200)**:
  ```json
  {"status":"success","message":"User activated successfully"}
  ```

---

### Roles

#### `GET /role/all?page=1&page_size=10`
- **Access**: Admin only

#### `GET /role/{user_role_id}`
- **Access**: Admin only

#### `POST /role/{user_role_id}/suspend`
- **Access**: Admin only

#### `POST /role/{user_role_id}/activate`
- **Access**: Admin only

---

### Categories

#### `POST /category/create`
- **Access**: Authenticated
- **Body**:
  ```json
  {"name":"Invoices","description":"Invoice documents"}
  ```

#### `GET /category/all?page=1&page_size=10`
- **Access**: Authenticated
- **Notes**:
  - If admin: lists all
  - Else: lists only owned

#### `GET /category/{file_category_id}`
- **Access**: Owner or Admin

#### `POST /category/{file_category_id}/suspend`
- **Access**: Owner or Admin

#### `POST /category/{file_category_id}/activate`
- **Access**: Owner or Admin

---

### Groups

#### `POST /group/create`
- **Access**: Authenticated
- **Body**:
  ```json
  {"name":"Shared","description":"Shared documents"}
  ```
- **External**:
  - Creates Alfresco CMIS folder

#### `GET /group/all?page=1&page_size=10`
- **Access**: Authenticated (scoped by owner if not admin)

#### `GET /group/{file_group_id}`
- **Access**: Owner or Admin

#### `POST /group/{file_group_id}/suspend`
- **Access**: Owner or Admin

#### `POST /group/{file_group_id}/activate`
- **Access**: Owner or Admin

---

### Files

#### `POST /file/upload`
- **Access**: Authenticated
- **Content-Type**: `multipart/form-data`
- **Form fields**:
  - `file_name` (required)
  - `description` (optional)
  - `tags` (optional)
  - `file_group_id` (required, integer)
  - `file_category_id` (optional, integer)
  - `file` (required, binary)

#### `GET /file/all?page=1&page_size=10`
- **Access**: Authenticated (scoped by owner if not admin)

#### `GET /file/{file_store_id}`
- **Access**: Owner or Admin
- **Success includes**:
  - `url` (absolute Alfresco CMIS browser URL)
  - `file_access_token` (user’s `cmis_basic_auth_token`)

#### `DELETE /file/{file_store_id}`
- **Access**: Owner or Admin

## 2.4 Illustrations (ASCII)

### Authentication flow
```text
Client
  → POST /auth/login
  ← JWT

Client
  → Request + Authorization: Bearer <JWT>
  → Middleware (JWT verify)
  → DB lookup: dmsapp.user_session by auth_token
  → Controller → Service → Repository/Integration
  ← Response
```

### Request lifecycle
```text
Request
  → Router
  → Middleware (metrics)
  → Middleware (JWT/session validation for secured routes)
  → Controller
  → Service
  → Repository / Alfresco Integration
  → Response
```

## 2.5 Performance & P99 Latency (estimates)
Assumptions:
- DB indexes exist for lookup keys (particularly `user_session.auth_token`)
- Typical network latency to Alfresco is stable
- No major contention on DB pool

| Endpoint | Avg Latency | P95 | P99 |
| --- | ---:| ---:| ---:|
| POST /auth/login | 40ms | 120ms | 250ms |
| POST /auth/logout | 20ms | 60ms | 120ms |
| GET /user/all | 35ms | 90ms | 180ms |
| POST /user/create | 250ms | 700ms | 1500ms |
| POST /group/create | 200ms | 600ms | 1200ms |
| POST /file/upload | 500ms | 1500ms | 4000ms |

Notes:
- Endpoints that call **Alfresco** are network-bound and can vary significantly.

## 2.6 Error Handling Standard
Codebase uses:
```json
{
  "status": "error",
  "code": "<CODE>",
  "message": "<reason>"
}
```

Common codes:
- `VALIDATION_ERROR`
- `UNAUTHORIZED`
- `INVALID_TOKEN`
- `EXPIREDTOKEN`
- `SYSTEM_ERROR`
- `FORBIDDEN`
- `NOT_FOUND`

## 2.7 Pagination Standard
List endpoints respond with:
```json
{
  "status": "success",
  "data": [],
  "meta": {
    "pagination": {
      "current_page": 1,
      "page_size": 10,
      "total_pages": 1,
      "total_items": 0
    }
  }
}
```

## 2.8 API Versioning Strategy (recommended)
Current routes are unversioned. For production, prefer URI versioning:
- `/v1/auth/login`
- `/v1/user/all`

## 2.9 Rate Limiting
Not implemented in codebase today. Recommended starting point:
- 100 req/min per token
- lower limits for file upload endpoints

## 2.10 Audit & Logging
The controllers emit structured logs via `tracing`, commonly including:
- `correlation_id` (from `x-request-id` or generated)
- `app_user_id`
- endpoint path / event name
- status code
