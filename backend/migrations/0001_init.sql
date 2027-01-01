CREATE TABLE IF NOT EXISTS sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    prefix TEXT NOT NULL DEFAULT '',
    url TEXT NOT NULL DEFAULT '',
    fetch_mode TEXT NOT NULL DEFAULT 'auto' CHECK (fetch_mode IN ('auto', 'manual')),
    interval_minutes INTEGER NOT NULL DEFAULT 720,
    enabled INTEGER NOT NULL DEFAULT 1,
    user_agent TEXT NOT NULL DEFAULT 'clash.meta',
    exclude_regex TEXT NOT NULL DEFAULT '',
    cached_nodes_json TEXT NOT NULL DEFAULT '[]',
    node_count INTEGER NOT NULL DEFAULT 0,
    sub_userinfo TEXT NOT NULL DEFAULT '',
    last_success_at TEXT,
    last_attempt_at TEXT,
    last_error TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('mihomo', 'loon')),
    url TEXT NOT NULL DEFAULT '',
    interval_minutes INTEGER NOT NULL DEFAULT 1440,
    cached_content TEXT NOT NULL DEFAULT '',
    last_success_at TEXT,
    last_attempt_at TEXT,
    last_error TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS fetch_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    target_type TEXT NOT NULL,
    target_name TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('success', 'error')),
    node_count INTEGER NOT NULL DEFAULT 0,
    message TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_fetch_logs_created_at ON fetch_logs(created_at DESC);
