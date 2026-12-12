PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS projects(
 id INTEGER PRIMARY KEY, name TEXT NOT NULL, roots TEXT NOT NULL, source TEXT UNIQUE
);
CREATE TABLE IF NOT EXISTS threads(
 id INTEGER PRIMARY KEY, project INTEGER NOT NULL REFERENCES projects,
 parent INTEGER REFERENCES threads, title TEXT NOT NULL DEFAULT 'New thread',
 provider TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'idle'
 CHECK(status IN ('idle','running','failed','stopped')), source TEXT UNIQUE
);
CREATE TABLE IF NOT EXISTS messages(
 id INTEGER PRIMARY KEY, thread INTEGER NOT NULL REFERENCES threads,
 role TEXT NOT NULL CHECK(role IN ('user','assistant','error')), body TEXT NOT NULL,
 source TEXT UNIQUE
);
CREATE INDEX IF NOT EXISTS transcript ON messages(thread,id);
CREATE TABLE IF NOT EXISTS revisions(
 id INTEGER PRIMARY KEY, message INTEGER NOT NULL REFERENCES messages, body TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS edits ON revisions(message,id);
CREATE TABLE IF NOT EXISTS prompts(id INTEGER PRIMARY KEY,body TEXT NOT NULL UNIQUE);
CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY CHECK(id=1), body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS panes(
 position INTEGER PRIMARY KEY CHECK(position BETWEEN 0 AND 3),
 thread INTEGER UNIQUE NOT NULL REFERENCES threads
);
CREATE TABLE IF NOT EXISTS disabled(name TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS handoffs(
 child INTEGER PRIMARY KEY REFERENCES threads, last_message INTEGER NOT NULL
);
CREATE TRIGGER IF NOT EXISTS freeze_parent AFTER INSERT ON threads WHEN NEW.parent IS NOT NULL
BEGIN
 INSERT INTO handoffs(child,last_message)
 SELECT NEW.id,coalesce(max(id),0) FROM messages WHERE thread=NEW.parent;
END;
CREATE TABLE IF NOT EXISTS attachments(
 id INTEGER PRIMARY KEY, message INTEGER NOT NULL REFERENCES messages,
 source TEXT NOT NULL, name TEXT NOT NULL, mime TEXT NOT NULL,
 bytes INTEGER NOT NULL, content BLOB, UNIQUE(message,source)
);
CREATE TABLE IF NOT EXISTS activity(
 id INTEGER PRIMARY KEY, thread INTEGER NOT NULL REFERENCES threads,
 source TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL,
 title TEXT, updated TEXT NOT NULL, UNIQUE(thread,source)
);
CREATE INDEX IF NOT EXISTS activity_order ON activity(thread,id);
CREATE TABLE IF NOT EXISTS message_versions(
 message INTEGER PRIMARY KEY REFERENCES messages ON DELETE CASCADE,
 version INTEGER NOT NULL CHECK(typeof(version)='integer' AND version>0)
);
CREATE TRIGGER IF NOT EXISTS version_on_edit AFTER UPDATE OF body ON messages
WHEN NEW.body IS NOT OLD.body
BEGIN
 INSERT INTO message_versions(message,version) VALUES(NEW.id,1)
 ON CONFLICT(message) DO UPDATE SET version=version+1;
END;
CREATE TABLE IF NOT EXISTS thread_models(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 model TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS live_turns(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 turn TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(16)))),
 openair_stop INTEGER NOT NULL DEFAULT 0 CHECK(openair_stop IN (0,1)),
 stopping INTEGER NOT NULL DEFAULT 0 CHECK(stopping IN (0,1))
);
CREATE TRIGGER IF NOT EXISTS release_turn AFTER UPDATE OF status ON threads
WHEN NEW.status!='running'
BEGIN
 DELETE FROM live_turns WHERE thread=NEW.id;
END;
CREATE TABLE IF NOT EXISTS thread_folders(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 path TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS folder_identities(
 project INTEGER NOT NULL REFERENCES projects ON DELETE CASCADE,
 path TEXT NOT NULL, identity TEXT NOT NULL, PRIMARY KEY(project,path)
);
CREATE TRIGGER IF NOT EXISTS inherit_folder AFTER INSERT ON threads WHEN NEW.parent IS NOT NULL
BEGIN
 INSERT INTO thread_folders(thread,path)
 SELECT NEW.id,path FROM thread_folders WHERE thread=NEW.parent;
END;
CREATE TABLE IF NOT EXISTS model_links(
 profile TEXT NOT NULL, variant TEXT NOT NULL, model TEXT NOT NULL,
 PRIMARY KEY(profile,variant)
);
CREATE TABLE IF NOT EXISTS analysis_cache(
 lookup TEXT PRIMARY KEY, result TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS analysis_backoff(
 singleton INTEGER PRIMARY KEY CHECK(singleton=1), until INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS count_evidence(
 message INTEGER PRIMARY KEY REFERENCES messages ON DELETE CASCADE,
 prompt INTEGER NOT NULL REFERENCES messages, root TEXT NOT NULL,
 provider TEXT NOT NULL, request TEXT UNIQUE
);
CREATE TABLE IF NOT EXISTS bs_sessions(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 scope TEXT NOT NULL, message INTEGER NOT NULL, session TEXT NOT NULL, usage TEXT
);
CREATE TRIGGER IF NOT EXISTS invalidate_bs_session AFTER UPDATE OF body ON messages
WHEN NEW.body IS NOT OLD.body
BEGIN
 DELETE FROM bs_sessions WHERE thread=NEW.thread;
END;
CREATE TABLE IF NOT EXISTS bs_permissions(
 thread INTEGER PRIMARY KEY REFERENCES live_turns(thread) ON DELETE CASCADE,
 ticket TEXT NOT NULL UNIQUE DEFAULT(lower(hex(randomblob(16)))),
 what TEXT NOT NULL, decision INTEGER
);

CREATE TABLE IF NOT EXISTS ci_repos(
 repo TEXT PRIMARY KEY, project INTEGER NOT NULL REFERENCES projects,
 enabled INTEGER NOT NULL DEFAULT 1, since INTEGER NOT NULL DEFAULT(unixepoch()),
 next_poll INTEGER NOT NULL DEFAULT 0, failures INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS ci_owners(
 repo TEXT NOT NULL REFERENCES ci_repos, target TEXT NOT NULL, thread INTEGER NOT NULL REFERENCES threads,
 PRIMARY KEY(repo,target)
);
CREATE TABLE IF NOT EXISTS ci_turns(
 tag TEXT PRIMARY KEY, thread INTEGER NOT NULL REFERENCES threads
);
CREATE TABLE IF NOT EXISTS ci_events(
 id INTEGER PRIMARY KEY, repo TEXT NOT NULL REFERENCES ci_repos,
 run INTEGER NOT NULL, attempt INTEGER NOT NULL, digest TEXT NOT NULL UNIQUE,
 sha TEXT NOT NULL, prs TEXT NOT NULL, event TEXT NOT NULL,
 thread INTEGER REFERENCES threads, UNIQUE(repo,run,attempt)
);
CREATE INDEX IF NOT EXISTS ci_inbox ON ci_events(thread,id);
CREATE TABLE IF NOT EXISTS ci_receipts(
 id INTEGER PRIMARY KEY, digest TEXT NOT NULL UNIQUE
);

CREATE INDEX IF NOT EXISTS child_threads ON threads(parent,id);
CREATE TABLE IF NOT EXISTS handoff_revisions(
 child INTEGER NOT NULL REFERENCES handoffs(child) ON DELETE CASCADE,
 message INTEGER NOT NULL REFERENCES messages ON DELETE CASCADE,
 version INTEGER NOT NULL, PRIMARY KEY(child,message)
);
CREATE TRIGGER IF NOT EXISTS remember_handoff_edits AFTER INSERT ON handoffs
BEGIN
 INSERT INTO handoff_revisions(child,message,version)
 SELECT NEW.child,m.id,v.version FROM
 (SELECT id FROM messages WHERE thread=(SELECT parent FROM threads WHERE id=NEW.child)
  AND id<=NEW.last_message AND role!='error' ORDER BY id DESC LIMIT 32) m
 JOIN message_versions v ON v.message=m.id;
END;
CREATE TABLE IF NOT EXISTS child_progress(
 turn TEXT PRIMARY KEY REFERENCES live_turns(turn) ON DELETE CASCADE,
 output_bytes INTEGER NOT NULL, tools INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS github_links(
 thread INTEGER NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
 url TEXT NOT NULL,
 title TEXT NOT NULL,
 PRIMARY KEY(thread,url)
);

CREATE TABLE IF NOT EXISTS github_link_status(
 thread INTEGER NOT NULL,
 url TEXT NOT NULL,
 status TEXT NOT NULL CHECK(status IN ('open','draft','closed','merged')),
 checked_at TEXT NOT NULL,
 revision TEXT NOT NULL,
 PRIMARY KEY(thread,url),
 FOREIGN KEY(thread,url) REFERENCES github_links(thread,url) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS incidents(
 id INTEGER PRIMARY KEY,
 fingerprint TEXT NOT NULL,
 source TEXT NOT NULL,
 component TEXT NOT NULL,
 symptom TEXT NOT NULL,
 pid INTEGER,
 thread INTEGER REFERENCES threads(id) ON DELETE SET NULL,
 occurrences INTEGER NOT NULL DEFAULT 1,
 first_seen INTEGER NOT NULL DEFAULT(unixepoch()),
 last_seen INTEGER NOT NULL DEFAULT(unixepoch()),
 status TEXT NOT NULL DEFAULT 'open',
 repository TEXT,
 issue INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS active_incident ON incidents(fingerprint) WHERE status='open';
CREATE INDEX IF NOT EXISTS recent_incidents ON incidents(last_seen,id);

CREATE TABLE IF NOT EXISTS upstream_heads(
 repo TEXT PRIMARY KEY, tip TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS upstream_reviews(
 id INTEGER PRIMARY KEY, repo TEXT NOT NULL, sha TEXT NOT NULL,
 title TEXT NOT NULL, analysis TEXT, sample TEXT, model TEXT,
 state TEXT NOT NULL DEFAULT 'queued', detail TEXT, attempts INTEGER DEFAULT 0,
 retry INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL DEFAULT(unixepoch()),
 UNIQUE(repo,sha)
);
CREATE INDEX IF NOT EXISTS next_review ON upstream_reviews(state,retry,id);

CREATE TABLE IF NOT EXISTS conversation_branches(
 thread INTEGER PRIMARY KEY REFERENCES threads,
 root INTEGER NOT NULL REFERENCES threads, origin INTEGER NOT NULL REFERENCES threads,
 message INTEGER NOT NULL REFERENCES messages, version INTEGER NOT NULL,
 action TEXT NOT NULL CHECK(action IN ('branch','resend','regenerate')),
 CHECK(thread > origin AND origin >= root)
);
CREATE INDEX IF NOT EXISTS branch_tree ON conversation_branches(root,thread);
CREATE TABLE IF NOT EXISTS redo_edits(
 id INTEGER PRIMARY KEY, message INTEGER NOT NULL REFERENCES messages, body TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS redo_order ON redo_edits(message,id);
