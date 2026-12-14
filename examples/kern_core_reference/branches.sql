INSERT INTO threads(id,project,title,provider,status,source) VALUES
 (1,1,'First','Example','idle','import:one'),
 (2,1,'Second','Other','idle',NULL),
 (3,2,'Elsewhere','Example','idle',NULL),
 (4,1,'Empty','Example','idle',NULL),
 (5,1,'Live','Example','running',NULL),
 (6,1,'Commands','Example','idle',NULL),
 (7,1,'Outdated','Other','running',NULL),
 (8,1,'Files','Example','idle',NULL),
 (9,1,'Separate','Example','idle',NULL);
INSERT INTO thread_models VALUES(1,'first model'),(2,'ignored'),(5,'a model');
INSERT INTO thread_effort VALUES(1,'high');
INSERT INTO thread_speed VALUES(1,'fast');
INSERT INTO thread_folders VALUES(1,'trees/a'),(2,'trees/a'),(3,'trees/a'),
 (4,'trees/a'),(5,'trees/a'),(9,'trees/b');

INSERT INTO messages VALUES
 (2,1,'user','original','import:x'), (5,2,'assistant','orphan',NULL),
 (7,1,'assistant','answer A',NULL), (9,2,'user','second prompt',NULL),
 (12,3,'user','wrong project',NULL), (14,1,'error','connection',NULL),
 (17,2,'assistant','answer B',NULL), (19,5,'user','live prompt',NULL),
 (21,1,'user','follow up',NULL), (23,6,'user','/github status',NULL),
 (27,1,'assistant','last answer','import:y'), (30,7,'user','stale',NULL),
 (34,8,'user','many files',NULL), (40,9,'user','other folder',NULL);
INSERT INTO provider_transfers VALUES(2,'A','B'),(9,'D','E'),(21,'B','C');
INSERT INTO transfer_details VALUES(2,'a model',3,2048,1),(9,NULL,0,NULL,0);
INSERT INTO prompt_models VALUES(2,'B','b model','low'),(9,'E',NULL,NULL),(21,'C','extra',NULL);
INSERT INTO message_citations VALUES
 (21,'[{"thread":1,"message":7,"version":0,"span":{"start":0,"end":6},"text":"answer","comment":"why?"}]'),
 (9,'[{"thread":2,"message":5,"version":0,"span":{"start":0,"end":6},"text":"orphan","comment":"詳しく"}]');
INSERT INTO attachments VALUES
 (2,21,'tasto:ffffffffffffffffffffffffffffffff','z','image/png',4,x'ff00f0ab'),
 (3,9,'remote:9','second','text/plain',1,x'0a'),
 (5,2,'tasto:11111111111111111111111111111111','first','image/jpeg',2,x'ffff'),
 (7,21,'tasto:22222222222222222222222222222222','empty','text/plain',0,x''),
 (8,21,'tasto:00000000000000000000000000000000','missing','image/png',1,NULL),
 (9,21,'Tasto:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','case','image/png',1,x'01'),
 (10,21,'tasto:short','short','text/plain',1,x'02'),
 (14,21,'tasto:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa界','note ☀','text/plain',1,x'03'),
 (15,27,'remote:27','last','text/plain',1234,NULL);
WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<101)
 INSERT INTO attachments(message,source,name,mime,bytes,content)
 SELECT 34,printf('tasto:%032d',i),'many','text/plain',1,x'01' FROM ids;
INSERT INTO reply_turns(turn,thread,prompt,reply) VALUES
 ('prior',1,2,7),('finished',1,21,27),('live',5,19,NULL),
 ('old',7,30,NULL),('trailing',2,9,NULL);
INSERT INTO live_turns VALUES(5,'live',1,0),(7,'new',1,0);
INSERT INTO attachments(message,source,name,mime,bytes,content)
 SELECT 12,source,name,mime,bytes,content FROM attachments WHERE message=34 ORDER BY id LIMIT 100;
