DROP TRIGGER IF EXISTS remember;
DROP TRIGGER IF EXISTS remember_edit;
CREATE TRIGGER IF NOT EXISTS remember AFTER INSERT ON messages WHEN NEW.role='user' AND coalesce(NEW.source,'') NOT GLOB 'fork:*' AND reusable(NEW.body)
BEGIN
 INSERT INTO prompts(body) VALUES(NEW.body) ON CONFLICT(body) DO UPDATE SET id=(SELECT max(id)+1 FROM prompts);
END;
CREATE TRIGGER IF NOT EXISTS remember_edit AFTER UPDATE OF body ON messages WHEN NEW.role='user' AND reusable(NEW.body)
BEGIN
 INSERT INTO prompts(body) VALUES(NEW.body) ON CONFLICT(body) DO UPDATE SET id=(SELECT max(id)+1 FROM prompts);
END;
PRAGMA user_version=3;
