pub const MIGRATIONS: &[&str] = &[
    r#"
    CREATE TABLE projects (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        path TEXT NOT NULL UNIQUE,
        hue INTEGER NOT NULL,
        instructions TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL,
        last_opened INTEGER NOT NULL
    );

    CREATE TABLE chats (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        provider_id TEXT NOT NULL,
        model_id TEXT NOT NULL,
        effort TEXT NOT NULL,
        approval_mode TEXT NOT NULL,
        architect INTEGER NOT NULL DEFAULT 0,
        architect_config TEXT,
        pinned INTEGER NOT NULL DEFAULT 0,
        archived INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );

    CREATE TABLE chat_projects (
        chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        position INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (chat_id, project_id)
    );

    CREATE TABLE messages (
        id TEXT PRIMARY KEY,
        chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
        parent_id TEXT,
        role TEXT NOT NULL,
        parts TEXT NOT NULL,
        model TEXT,
        provider_id TEXT,
        usage TEXT,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX messages_by_chat ON messages(chat_id, created_at);

    CREATE TABLE providers (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        base_url TEXT NOT NULL,
        headers TEXT NOT NULL DEFAULT '{}',
        enabled INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE models (
        provider_id TEXT NOT NULL REFERENCES providers(id) ON DELETE CASCADE,
        model_id TEXT NOT NULL,
        label TEXT NOT NULL,
        context_window INTEGER NOT NULL,
        caps TEXT NOT NULL,
        efforts TEXT NOT NULL,
        favorite INTEGER NOT NULL DEFAULT 0,
        position INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (provider_id, model_id)
    );

    CREATE TABLE memories (
        id TEXT PRIMARY KEY,
        scope TEXT NOT NULL,
        project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
        content TEXT NOT NULL,
        tags TEXT NOT NULL DEFAULT '',
        pinned INTEGER NOT NULL DEFAULT 0,
        source_chat_id TEXT,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE VIRTUAL TABLE memories_fts USING fts5(content, tags, content='memories', content_rowid='rowid');
    CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN
        INSERT INTO memories_fts(rowid, content, tags) VALUES (new.rowid, new.content, new.tags);
    END;
    CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, content, tags) VALUES ('delete', old.rowid, old.content, old.tags);
    END;
    CREATE TRIGGER memories_au AFTER UPDATE ON memories BEGIN
        INSERT INTO memories_fts(memories_fts, rowid, content, tags) VALUES ('delete', old.rowid, old.content, old.tags);
        INSERT INTO memories_fts(rowid, content, tags) VALUES (new.rowid, new.content, new.tags);
    END;

    CREATE TABLE skills (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        description TEXT NOT NULL,
        dir TEXT NOT NULL,
        source TEXT NOT NULL,
        source_ref TEXT,
        enabled INTEGER NOT NULL DEFAULT 1,
        hash TEXT NOT NULL,
        installed_at INTEGER NOT NULL
    );

    CREATE TABLE checkpoints (
        id TEXT PRIMARY KEY,
        chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
        message_id TEXT NOT NULL,
        call_id TEXT NOT NULL,
        path TEXT NOT NULL,
        before BLOB,
        after_hash TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX checkpoints_by_chat ON checkpoints(chat_id, created_at);

    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE TABLE approval_rules (
        id TEXT PRIMARY KEY,
        project_id TEXT,
        tool TEXT NOT NULL,
        pattern TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    "#,
    r#"
    ALTER TABLE memories ADD COLUMN status TEXT NOT NULL DEFAULT 'active';
    CREATE INDEX memories_status ON memories(status, updated_at);
    "#,
    r#"
    ALTER TABLE chats ADD COLUMN summary TEXT;
    ALTER TABLE chats ADD COLUMN summary_upto INTEGER;
    "#,
    r#"
    ALTER TABLE chats ADD COLUMN mode TEXT NOT NULL DEFAULT 'agent';
    UPDATE chats SET mode = 'architect' WHERE architect = 1;
    "#,
    r#"
    ALTER TABLE projects ADD COLUMN icon TEXT;
    CREATE TABLE project_covers (
        project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
        data TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    );
    "#,
    r#"
    CREATE TABLE kits (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        skills TEXT NOT NULL DEFAULT '[]',
        mcp TEXT NOT NULL DEFAULT '[]',
        instructions TEXT NOT NULL DEFAULT '',
        created_at INTEGER NOT NULL
    );
    CREATE TABLE project_kits (
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        kit_id TEXT NOT NULL REFERENCES kits(id) ON DELETE CASCADE,
        PRIMARY KEY (project_id, kit_id)
    );
    "#,
    r#"
    CREATE TABLE active_runs (
        chat_id TEXT PRIMARY KEY REFERENCES chats(id) ON DELETE CASCADE,
        message_id TEXT NOT NULL,
        model TEXT,
        provider_id TEXT,
        created_at INTEGER NOT NULL
    );
    "#,
    r#"
    ALTER TABLE models ADD COLUMN max_output INTEGER;
    ALTER TABLE models ADD COLUMN price TEXT;
    ALTER TABLE models ADD COLUMN custom TEXT;
    "#,
    r#"
    ALTER TABLE checkpoints ADD COLUMN exec INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX checkpoints_by_time ON checkpoints(created_at);
    "#,
    r#"
    CREATE TABLE workflows (
        id TEXT PRIMARY KEY,
        data TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE TABLE workflow_runs (
        chat_id TEXT PRIMARY KEY REFERENCES chats(id) ON DELETE CASCADE,
        data TEXT NOT NULL
    );
    "#,
    r#"
    CREATE TABLE worktrees (
        chat_id TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        repo TEXT NOT NULL,
        root TEXT NOT NULL,
        path TEXT NOT NULL,
        branch TEXT NOT NULL,
        base TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        PRIMARY KEY (chat_id, project_id)
    );
    "#,
    r#"
    ALTER TABLE models ADD COLUMN older INTEGER NOT NULL DEFAULT 0;
    "#,
    r#"
    ALTER TABLE models ADD COLUMN max_context INTEGER;
    "#,
    r#"
    ALTER TABLE chats ADD COLUMN media INTEGER NOT NULL DEFAULT 0;
    "#,
    r#"
    ALTER TABLE messages ADD COLUMN duration_ms INTEGER;
    "#,
    r#"
    ALTER TABLE projects ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE projects ADD COLUMN away_at INTEGER NOT NULL DEFAULT 0;
    "#,
    r#"
    CREATE TABLE planned (
        id TEXT PRIMARY KEY,
        data TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    "#,
];
