-- PREREQUISITES
-- -----------------
-- Install pg_partman for the database version
-- Add shared_preload_libraries = 'pg_partman_bgw' to the postgresql.conf
-- CREATE USER dmsapp WITH PASSWORD 'dmsapp';
-- CREATE DATABASE dmsapp WITH OWNER dmsapp;
-- GRANT ALL PRIVILEGES ON DATABASE dmsapp TO dmsapp;
-- -----------------------------

-- SCHEMA AND EXTENSIONS
CREATE SCHEMA IF NOT EXISTS dmsapp AUTHORIZATION dmsapp;
CREATE EXTENSION IF NOT EXISTS pg_partman;

-- TABLES DEFINITION
-- Users
CREATE TABLE IF NOT EXISTS dmsapp.app_user (
    app_user_id BIGSERIAL PRIMARY KEY ,
    username VARCHAR(60) UNIQUE NOT NULL ,
    first_name VARCHAR(100) ,
    last_name VARCHAR(100) ,
    email VARCHAR(254) NOT NULL ,
    description TEXT ,
--  password should not be hashed as its used to create basic auth token to communicate with alfresco ecms
    password VARCHAR(254) NOT NULL ,
    cmis_person_id VARCHAR(60) UNIQUE NOT NULL ,
    cmis_basic_auth_token TEXT NOT NULL ,
    profile_url TEXT ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    created_by BIGINT REFERENCES dmsapp.app_user(app_user_id) ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_by BIGINT REFERENCES dmsapp.app_user(app_user_id)
);

-- Roles
CREATE TABLE IF NOT EXISTS dmsapp.user_role (
    user_role_id BIGSERIAL PRIMARY KEY ,
    name VARCHAR(60) UNIQUE NOT NULL ,
    description TEXT ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    created_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id)
);

-- Users and their roles
CREATE TABLE IF NOT EXISTS dmsapp.users_roles (
    users_roles_id BIGSERIAL PRIMARY KEY ,
    app_user_id BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    user_role_id BIGINT NOT NULL REFERENCES dmsapp.user_role(user_role_id) ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    created_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id)
);

-- File groups
CREATE TABLE IF NOT EXISTS dmsapp.file_group (
    file_group_id BIGSERIAL PRIMARY KEY ,
    app_user_id BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    name VARCHAR(60) NOT NULL,
    description TEXT ,
    cmis_object_id TEXT NOT NULL ,
    cmis_path TEXT NOT NULL ,
    cmis_name TEXT NOT NULL ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    created_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_file_group_name ON dmsapp.file_group (name);
-- Refactor
ALTER TABLE IF EXISTS dmsapp.file_group ALTER COLUMN cmis_object_id DROP NOT NULL ;
ALTER TABLE IF EXISTS dmsapp.file_group ALTER COLUMN cmis_object_id DROP DEFAULT ;
ALTER TABLE IF EXISTS dmsapp.file_group ALTER COLUMN cmis_object_id TYPE UUID USING cmis_object_id::UUID;
CREATE UNIQUE INDEX IF NOT EXISTS uq_file_group_cmis_object_id ON  dmsapp.file_group(cmis_object_id);
ALTER TABLE IF EXISTS dmsapp.file_group ALTER COLUMN cmis_object_id SET DEFAULT gen_random_uuid();

-- File categories
CREATE TABLE IF NOT EXISTS dmsapp.file_category (
    file_category_id BIGSERIAL PRIMARY KEY ,
    app_user_id BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    name VARCHAR(60) NOT NULL,
    description TEXT ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    created_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id)
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_file_category_name ON dmsapp.file_category (name);

-- Files (indexed and partitioned)
CREATE TABLE IF NOT EXISTS dmsapp.file_store (
    file_store_id BIGSERIAL ,
    app_user_id BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    file_group_id BIGINT NOT NULL REFERENCES dmsapp.file_group(file_group_id) ,
    file_category_id BIGINT REFERENCES dmsapp.file_category(file_category_id) ,
    name VARCHAR(60) NOT NULL,
    description TEXT ,
    tags TEXT ,
    file_type VARCHAR(100) NOT NULL ,
    file_size BIGINT NOT NULL ,
    file_url TEXT NOT NULL ,
    cmis_stream_name TEXT NOT NULL ,
    cmis_name TEXT NOT NULL ,
    cmis_object_id TEXT NOT NULL ,
    cmis_store TEXT NOT NULL ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    created_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_by BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id),
    PRIMARY KEY (file_store_id, created_at)
) PARTITION BY RANGE (created_at);

ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id DROP NOT NULL ;
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id DROP DEFAULT ;
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id TYPE UUID USING cmis_object_id::UUID ;
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id SET DEFAULT gen_random_uuid();
CREATE INDEX IF NOT EXISTS idx_file_store_file_store_id ON dmsapp.file_store(file_store_id);
CREATE INDEX IF NOT EXISTS idx_file_store_created_at ON dmsapp.file_store(created_at DESC);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM public.part_config
        WHERE parent_table = 'dmsapp.file_store'
    ) THEN
        PERFORM public.create_parent(
               p_parent_table => 'dmsapp.file_store',
               p_control => 'created_at',
               p_type => 'range',
               p_interval => '1 month',
               p_premake => 3
        );
    END IF;
END $$;

-- ReFactor
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id DROP NOT NULL ;
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id TYPE UUID USING cmis_object_id::UUID;
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN cmis_object_id SET DEFAULT gen_random_uuid();
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN  cmis_store DROP NOT NULL ;
ALTER TABLE IF EXISTS dmsapp.file_store ALTER COLUMN file_url DROP NOT NULL ;

-- User sessions (indexed and partitioned)
CREATE TABLE IF NOT EXISTS dmsapp.user_session (
    user_session_id BIGSERIAL ,
    app_user_id BIGINT NOT NULL REFERENCES dmsapp.app_user(app_user_id) ,
    user_agent TEXT NOT NULL ,
    ip_address INET NOT NULL ,
    auth_token TEXT NOT NULL ,
    expires_at TIMESTAMPTZ NOT NULL ,
    is_revoked BOOLEAN NOT NULL DEFAULT FALSE ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP ,

    PRIMARY KEY (user_session_id, created_at)
) PARTITION BY RANGE (created_at);

CREATE INDEX IF NOT EXISTS idx_user_session_auth_token ON dmsapp.user_session(auth_token);
CREATE INDEX IF NOT EXISTS idx_user_session_user_session_id ON dmsapp.user_session(user_session_id);
CREATE INDEX IF NOT EXISTS idx_user_session_created_at ON dmsapp.user_session(created_at);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM public.part_config
        WHERE parent_table = 'dmsapp.user_session'
    ) THEN
        PERFORM public.create_parent(
               p_parent_table => 'dmsapp.user_session',
               p_control => 'created_at',
               p_type => 'range',
               p_interval => '1 month',
               p_premake => 3
        );
    END IF;
END $$;

-- Initial data
-- Initial admin user
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM dmsapp.app_user
        WHERE username = 'admin'
    ) THEN
        INSERT INTO dmsapp.app_user (username, first_name, last_name, email, description, password, cmis_person_id, cmis_basic_auth_token)
        VALUES ('admin', 'admin', 'admin', 'samson.baraka@bsl.co.ke', 'admin',
                'admin', 'admin', 'Basic ' || ENCODE('admin:admin'::BYTEA, 'base64') /*generate the basic auth token for this user record*/);
    END IF;
END $$;

-- Initial roles
-- admin role
DO $$
    DECLARE v_admin_id BIGINT;
BEGIN
    SELECT app_user_id INTO v_admin_id FROM dmsapp.app_user WHERE username='admin';
    IF NOT EXISTS (
        SELECT 1
        FROM dmsapp.user_role
        WHERE name = 'admin'
    ) THEN
        INSERT INTO dmsapp.user_role (name, description, created_by, updated_by)
        VALUES ('admin', 'administrator', v_admin_id, v_admin_id);
    END IF;
END $$;

-- user role
DO $$
    DECLARE v_admin_id BIGINT;
BEGIN
    SELECT app_user_id INTO v_admin_id FROM dmsapp.app_user WHERE username='admin';
    IF NOT EXISTS (
        SELECT 1
        FROM dmsapp.user_role
        WHERE name = 'user'
    ) THEN
        INSERT INTO dmsapp.user_role (name, description, created_by, updated_by)
        VALUES ('user', 'application user', v_admin_id, v_admin_id);
    END IF;
END $$;

-- Initial user roles mapping
-- admin, admin role mapping
DO $$
    DECLARE v_admin_id BIGINT;
    DECLARE v_admin_role_id BIGINT;
BEGIN
    SELECT app_user_id INTO v_admin_id FROM dmsapp.app_user WHERE username='admin';
    SELECT user_role_id INTO v_admin_role_id FROM dmsapp.user_role WHERE name='admin';
    IF NOT EXISTS (
        SELECT 1
        FROM dmsapp.users_roles
        WHERE app_user_id = v_admin_id AND user_role_id= v_admin_role_id
    ) THEN
        INSERT INTO dmsapp.users_roles (app_user_id, user_role_id, created_by, updated_by)
        VALUES (v_admin_id, v_admin_role_id, v_admin_id, v_admin_id);
    END IF;
END $$;

-- admin, user role mapping
DO $$
    DECLARE v_admin_id BIGINT;
    DECLARE v_user_role_id BIGINT;
BEGIN
    SELECT app_user_id INTO v_admin_id FROM dmsapp.app_user WHERE username='admin';
    SELECT user_role_id INTO v_user_role_id FROM dmsapp.user_role WHERE name='user';
    IF NOT EXISTS (
        SELECT 1
        FROM dmsapp.users_roles
        WHERE app_user_id = v_admin_id AND user_role_id= v_user_role_id
    ) THEN
        INSERT INTO dmsapp.users_roles (app_user_id, user_role_id, created_by, updated_by)
        VALUES (v_admin_id, v_user_role_id, v_admin_id, v_admin_id);
    END IF;
END $$;


