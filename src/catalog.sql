DROP TRIGGER IF EXISTS remember;
DROP TRIGGER IF EXISTS remember_edit;
-- Threads of other computers were remembered here for a while. Only a copy
-- names its files in the text, so such a prompt came from one.
DELETE FROM prompts WHERE body IN (SELECT body FROM messages WHERE role='user'
 AND source GLOB 'away:*' AND body GLOB '*'||char(10)||char(10)||'_Attached: *_')
 AND body NOT IN (SELECT body FROM messages WHERE role='user' AND coalesce(source,'') NOT GLOB 'away:*');
CREATE TRIGGER IF NOT EXISTS remember AFTER INSERT ON messages WHEN NEW.role='user' AND coalesce(NEW.source,'') NOT GLOB 'fork:*' AND coalesce(NEW.source,'') NOT GLOB 'away:*' AND reusable(NEW.body)
BEGIN
 INSERT INTO prompts(body) VALUES(NEW.body) ON CONFLICT(body) DO UPDATE SET id=(SELECT max(id)+1 FROM prompts);
END;
CREATE TRIGGER IF NOT EXISTS remember_edit AFTER UPDATE OF body ON messages WHEN NEW.role='user' AND coalesce(NEW.source,'') NOT GLOB 'away:*' AND reusable(NEW.body)
BEGIN
 INSERT INTO prompts(body) VALUES(NEW.body) ON CONFLICT(body) DO UPDATE SET id=(SELECT max(id)+1 FROM prompts);
END;
