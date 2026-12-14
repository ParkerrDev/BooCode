CREATE TABLE IF NOT EXISTS projects(
 id INTEGER PRIMARY KEY, name TEXT NOT NULL, roots TEXT NOT NULL, source TEXT UNIQUE
);
CREATE TABLE IF NOT EXISTS import_roots(
 project INTEGER PRIMARY KEY REFERENCES projects ON DELETE CASCADE,
 path TEXT NOT NULL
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
CREATE INDEX IF NOT EXISTS message_roles ON messages(thread,role,id);
CREATE TABLE IF NOT EXISTS revisions(
 id INTEGER PRIMARY KEY, message INTEGER NOT NULL REFERENCES messages, body TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS edits ON revisions(message,id);
CREATE TABLE IF NOT EXISTS prompts(id INTEGER PRIMARY KEY,body TEXT NOT NULL UNIQUE);
CREATE TABLE IF NOT EXISTS preference_receipts(
 sender INTEGER NOT NULL CHECK(sender IN (0,1)),
 pair BLOB NOT NULL CHECK(length(pair)=32),
 request BLOB NOT NULL CHECK(length(request)=16),
 accepted_provider INTEGER CHECK(accepted_provider IN (0,1)),
 PRIMARY KEY(sender,pair)
) WITHOUT ROWID;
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
CREATE TABLE IF NOT EXISTS skill_reviews(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 ticket TEXT UNIQUE NOT NULL DEFAULT(lower(hex(randomblob(12)))),
 reply INTEGER NOT NULL REFERENCES messages ON DELETE CASCADE,
 fingerprint BLOB NOT NULL CHECK(length(fingerprint)=32),
 proposal TEXT NOT NULL CHECK(length(proposal)<=65536)
);
CREATE TABLE IF NOT EXISTS brain_menus(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 ticket TEXT NOT NULL UNIQUE DEFAULT(lower(hex(randomblob(6)))),
 inputs TEXT NOT NULL CHECK(length(inputs)<=8192), fingerprint TEXT NOT NULL,
 created INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE TABLE IF NOT EXISTS brain_choices(
 id INTEGER PRIMARY KEY,
 thread INTEGER NOT NULL REFERENCES threads ON DELETE CASCADE,
 bucket BLOB NOT NULL CHECK(length(bucket)=32),
 picked INTEGER NOT NULL CHECK(picked IN (0,1))
);
CREATE INDEX IF NOT EXISTS choices_by_thread ON brain_choices(thread,id);
CREATE TABLE IF NOT EXISTS brain_failures(
 id INTEGER PRIMARY KEY,
 thread INTEGER NOT NULL REFERENCES threads ON DELETE CASCADE,
 request BLOB NOT NULL CHECK(length(request)=32),
 attempts INTEGER NOT NULL CHECK(attempts BETWEEN 1 AND 255),
 UNIQUE(thread,request)
);
CREATE INDEX IF NOT EXISTS failures_by_thread ON brain_failures(thread,id);
CREATE TABLE IF NOT EXISTS name_formats(
 revision INTEGER PRIMARY KEY CHECK(revision BETWEEN 1000000000000 AND 9007199254740991),
 project INTEGER NOT NULL REFERENCES projects ON DELETE CASCADE,
 root TEXT NOT NULL, identity TEXT NOT NULL,
 action TEXT NOT NULL CHECK(action IN ('name-branch','name-file','name-identifier','name-release')),
 parent INTEGER NOT NULL, model TEXT NOT NULL CHECK(length(model)<=32768),
 source TEXT NOT NULL, created INTEGER NOT NULL DEFAULT(unixepoch())
);
CREATE INDEX IF NOT EXISTS formats_by_folder ON name_formats(project,root,identity,action,revision);
CREATE TABLE IF NOT EXISTS count_evidence(
 message INTEGER PRIMARY KEY REFERENCES messages ON DELETE CASCADE,
 prompt INTEGER NOT NULL REFERENCES messages, root TEXT NOT NULL,
 provider TEXT NOT NULL, request TEXT UNIQUE
);
CREATE TABLE IF NOT EXISTS count_reviews(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 message INTEGER UNIQUE NOT NULL REFERENCES count_evidence ON DELETE CASCADE,
 route BLOB NOT NULL CHECK(length(route)=32)
);
CREATE TABLE IF NOT EXISTS count_learning(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 route BLOB NOT NULL CHECK(length(route)=32),
 action TEXT NOT NULL, revision INTEGER NOT NULL,
 remaining INTEGER NOT NULL CHECK(remaining BETWEEN 0 AND 8),
 notice TEXT NOT NULL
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
CREATE TABLE IF NOT EXISTS context_versions(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 version INTEGER NOT NULL CHECK(typeof(version)='integer' AND version>0)
);
CREATE TRIGGER IF NOT EXISTS context_on_edit AFTER UPDATE OF body ON messages
WHEN NEW.body IS NOT OLD.body AND NEW.role!='error'
BEGIN
 INSERT INTO context_versions(thread,version)
 SELECT NEW.thread,1
 UNION ALL
 SELECT h.child,1 FROM threads t JOIN handoffs h ON h.child=t.id
 WHERE t.parent=NEW.thread AND NEW.id<=h.last_message
 ON CONFLICT(thread) DO UPDATE SET version=version+1;
END;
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

CREATE TABLE IF NOT EXISTS github_creations(
 turn TEXT NOT NULL REFERENCES live_turns(turn) ON DELETE CASCADE,
 item TEXT NOT NULL,
 url TEXT NOT NULL,
 withdrawn INTEGER NOT NULL DEFAULT 0,
 PRIMARY KEY(turn,item),
 UNIQUE(turn,url)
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

CREATE TABLE IF NOT EXISTS github_watches(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 thread INTEGER NOT NULL,
 url TEXT NOT NULL,
 snapshot TEXT NOT NULL,
 failures INTEGER NOT NULL DEFAULT 0,
 rounds INTEGER NOT NULL DEFAULT 0,
 partial INTEGER NOT NULL,
 next_poll INTEGER NOT NULL DEFAULT (unixepoch()+120),
 stopped TEXT,
 UNIQUE(thread,url),
 FOREIGN KEY(thread,url) REFERENCES github_links(thread,url) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS github_due ON github_watches(next_poll) WHERE stopped IS NULL;
CREATE TABLE IF NOT EXISTS github_review_events(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 watch INTEGER NOT NULL REFERENCES github_watches(id) ON DELETE CASCADE,
 head TEXT NOT NULL,
 notice TEXT NOT NULL,
 created TEXT NOT NULL DEFAULT (datetime('now')),
 delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS github_delivery ON github_review_events(watch,delivered,id);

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
CREATE TABLE IF NOT EXISTS thread_effort(
 thread INTEGER PRIMARY KEY REFERENCES thread_models(thread) ON DELETE CASCADE,
 level TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS thread_speed(
 thread INTEGER PRIMARY KEY REFERENCES threads(id) ON DELETE CASCADE,
 tier TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS draft_files(
 token TEXT PRIMARY KEY, name TEXT NOT NULL, mime TEXT NOT NULL,
 bytes INTEGER NOT NULL, content BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS attachment_source ON attachments(source);
CREATE TABLE IF NOT EXISTS t3_configuration(
 id INTEGER PRIMARY KEY CHECK(id=1), preferences TEXT NOT NULL, documents TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS t3_selections(
 thread INTEGER PRIMARY KEY REFERENCES threads, selection TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS t3_work(
 id INTEGER PRIMARY KEY, thread INTEGER NOT NULL REFERENCES threads,
 source TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL, detail TEXT NOT NULL,
 child INTEGER REFERENCES threads, updated REAL, UNIQUE(thread,source,kind)
);
CREATE INDEX IF NOT EXISTS t3_work_owner ON t3_work(thread,id);
CREATE INDEX IF NOT EXISTS t3_work_child ON t3_work(child,id);
CREATE TABLE IF NOT EXISTS t3_work_turns(
 work INTEGER PRIMARY KEY REFERENCES t3_work ON DELETE CASCADE, created INTEGER, reported INTEGER
);
CREATE INDEX IF NOT EXISTS t3_work_paused ON t3_work(kind,status);
CREATE TABLE IF NOT EXISTS t3_schedules(
 id INTEGER PRIMARY KEY, project INTEGER NOT NULL REFERENCES projects,
 thread INTEGER REFERENCES threads, source TEXT NOT NULL UNIQUE,
 title TEXT NOT NULL, prompt TEXT NOT NULL, schedule TEXT NOT NULL, mode TEXT NOT NULL,
 model TEXT NOT NULL, enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
 webhook INTEGER NOT NULL CHECK(webhook IN (0,1)), next_run TEXT, last_run TEXT,
 last_status TEXT NOT NULL, runs INTEGER NOT NULL, updated TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS t3_thread_state(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE, state TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS t3_project_state(
 project INTEGER PRIMARY KEY REFERENCES projects ON DELETE CASCADE, state TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS t3_unsupported(
 scope TEXT NOT NULL, key TEXT NOT NULL, count INTEGER NOT NULL CHECK(count>0),
 PRIMARY KEY(scope,key)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS interface(
 id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL CHECK(revision>0), body TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recovery_roots(
 project INTEGER NOT NULL REFERENCES projects, root TEXT NOT NULL, identity TEXT NOT NULL,
 PRIMARY KEY(project, root)
);
CREATE TABLE IF NOT EXISTS recovery_turns(
 prompt INTEGER PRIMARY KEY REFERENCES messages, project INTEGER NOT NULL REFERENCES projects,
 created INTEGER NOT NULL DEFAULT(unixepoch()), warning TEXT, bytes INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS recovery_by_project ON recovery_turns(project,prompt);
CREATE TABLE IF NOT EXISTS recovery_files(
 id INTEGER PRIMARY KEY AUTOINCREMENT, prompt INTEGER NOT NULL REFERENCES recovery_turns ON DELETE CASCADE,
 root TEXT NOT NULL, identity TEXT NOT NULL, path TEXT NOT NULL,
 old_mode INTEGER, old_body BLOB, new_mode INTEGER, new_body BLOB,
 UNIQUE(prompt,root,path)
);
CREATE TABLE IF NOT EXISTS github_views(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 repo TEXT NOT NULL,
 name TEXT NOT NULL COLLATE NOCASE,
 listing TEXT NOT NULL,
 revision INTEGER NOT NULL DEFAULT 1,
 UNIQUE(repo,name)
);

CREATE TABLE IF NOT EXISTS github_link_shares(
 channel TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(8)))),
 thread INTEGER NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
 peer TEXT NOT NULL,
 device INTEGER,
 round INTEGER NOT NULL DEFAULT 0 CHECK(round>=0),
 synced_at INTEGER,
 proposal TEXT,
 agreed TEXT NOT NULL DEFAULT '[]',
 UNIQUE(peer,thread)
);
CREATE TABLE IF NOT EXISTS thread_groups(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE, name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS organization_undo(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE,
 old_title TEXT NOT NULL, old_group TEXT NOT NULL, new_title TEXT NOT NULL, new_group TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS thread_merges(
 thread INTEGER PRIMARY KEY REFERENCES threads ON DELETE CASCADE, source INTEGER REFERENCES threads,
 through INTEGER REFERENCES messages
);
CREATE TABLE IF NOT EXISTS message_citations(
 message INTEGER PRIMARY KEY REFERENCES messages ON DELETE CASCADE, quotes TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS organization_plans(
 message INTEGER PRIMARY KEY REFERENCES messages ON DELETE CASCADE,
 plan TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS reply_turns(
 turn TEXT PRIMARY KEY, thread INTEGER NOT NULL REFERENCES threads ON DELETE CASCADE,
 prompt INTEGER NOT NULL UNIQUE REFERENCES messages ON DELETE CASCADE,
 reply INTEGER UNIQUE REFERENCES messages ON DELETE CASCADE,
 elapsed_ms INTEGER NOT NULL DEFAULT 0, tools INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS tool_details(
 activity INTEGER PRIMARY KEY REFERENCES activity ON DELETE CASCADE,
 detail TEXT NOT NULL, elapsed_ms INTEGER, number INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS turn_issues(
 turn TEXT PRIMARY KEY REFERENCES reply_turns ON DELETE CASCADE,
 problems INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS experiment_runs (
 id INTEGER PRIMARY KEY,
 digest TEXT NOT NULL UNIQUE,
 report TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS organizer_versions (
 id INTEGER PRIMARY KEY,
 run INTEGER REFERENCES experiment_runs(id),
 instructions TEXT NOT NULL,
 previous INTEGER NOT NULL,
 restored_from INTEGER,
 skill TEXT NOT NULL,
 created INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE IF NOT EXISTS project_drafts(
 seq INTEGER PRIMARY KEY AUTOINCREMENT,
 project INTEGER NOT NULL REFERENCES projects ON DELETE CASCADE,
 draft TEXT NOT NULL UNIQUE DEFAULT(lower(hex(randomblob(16)))),
 body TEXT
);
CREATE INDEX IF NOT EXISTS drafts_by_project ON project_drafts(project,seq);

CREATE TABLE IF NOT EXISTS draft_families(
 draft TEXT PRIMARY KEY REFERENCES project_drafts(draft) ON DELETE CASCADE,
 family TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS drafts_by_family ON draft_families(family);
CREATE TABLE IF NOT EXISTS draft_undo(
 project INTEGER PRIMARY KEY REFERENCES projects ON DELETE CASCADE,
 original TEXT NOT NULL,
 replacement TEXT REFERENCES project_drafts(draft) ON DELETE CASCADE,
 family TEXT NOT NULL,
 body TEXT NOT NULL,
 expires INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS draft_undo_expires ON draft_undo(expires);

CREATE TABLE IF NOT EXISTS provider_transfers(
 message INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
 sender TEXT NOT NULL, recipient TEXT NOT NULL
);
-- The model the sender ran when the thread moved, and what the send that
-- carried the context shared. Added without a schema version: older
-- clients ignore it and their handoffs read with no model or count.
CREATE TABLE IF NOT EXISTS transfer_details(
 message INTEGER PRIMARY KEY REFERENCES provider_transfers(message) ON DELETE CASCADE,
 sender_model TEXT CHECK(length(sender_model)<=32768),
 shared_messages INTEGER CHECK(shared_messages BETWEEN 0 AND 32),
 shared_bytes INTEGER CHECK(shared_bytes BETWEEN 0 AND 134217728),
 shared_files INTEGER CHECK(shared_files BETWEEN 0 AND 1024)
);
-- The provider, model and effort each prompt was sent with.
CREATE TABLE IF NOT EXISTS prompt_models(
 message INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
 provider TEXT NOT NULL,
 model TEXT CHECK(length(model)<=32768),
 effort TEXT CHECK(length(effort)<=256)
);
CREATE TABLE IF NOT EXISTS plan_fees(
 identity TEXT PRIMARY KEY,
 cents INTEGER NOT NULL CHECK(cents BETWEEN 0 AND 99999999)
);
CREATE TABLE IF NOT EXISTS harness_modes(
 command TEXT PRIMARY KEY CHECK(command IN ('codex','claude')),
 lean INTEGER NOT NULL CHECK(lean IN (0,1))
);
CREATE TABLE IF NOT EXISTS reply_context(
 message INTEGER PRIMARY KEY REFERENCES messages ON DELETE CASCADE,
 tokens INTEGER NOT NULL CHECK(tokens BETWEEN 0 AND 100000000),
 lean INTEGER NOT NULL CHECK(lean IN (0,1))
);
CREATE TABLE IF NOT EXISTS source_cache(
 source TEXT PRIMARY KEY, result TEXT NOT NULL, saved INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS reply_usage(
 message INTEGER NOT NULL REFERENCES messages ON DELETE CASCADE,
 model TEXT NOT NULL, harness TEXT NOT NULL, at INTEGER NOT NULL,
 input INTEGER CHECK(input>=0), cached INTEGER CHECK(cached>=0),
 cache_write INTEGER CHECK(cache_write>=0), output INTEGER CHECK(output>=0),
 reasoning INTEGER CHECK(reasoning>=0), cost_micros INTEGER CHECK(cost_micros>=0),
 PRIMARY KEY(message,model)
);
CREATE INDEX IF NOT EXISTS reply_usage_at ON reply_usage(at);
