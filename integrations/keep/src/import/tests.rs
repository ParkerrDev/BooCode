//! Whole files, made up here, through the same requests the app sends.

use crate::app;
use crate::item::{Item, Use};
use crate::store::fake::Fake;
use crate::store::Keyring as _;
use serde_json::{json, Value};
use std::io::Write as _;
use std::path::{Path, PathBuf};

const TOTP: &str = "JBSWY3DPEHPK3PXP";

struct Dir(tempfile::TempDir);

impl Dir {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn zip(&self, name: &str, inside: &[(&str, &[u8])]) -> PathBuf {
        let path = self.0.path().join(name);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let how = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in inside {
            zip.start_file(*name, how).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }
}

fn ask(ring: &Fake, request: &Value) -> Result<Value, String> {
    app::answer(ring, &request.to_string(), true).map_err(|e| e.to_string())
}

fn look(ring: &Fake, path: &Path) -> Value {
    ask(
        ring,
        &json!({ "op": "import", "path": path, "check": true }),
    )
    .unwrap()
}

fn bring(ring: &Fake, path: &Path) -> Value {
    ask(ring, &json!({ "op": "import", "path": path })).unwrap()
}

fn saved(ring: &Fake, name: &str) -> (Item, String) {
    let (item, secret) = ring
        .load(name)
        .unwrap()
        .unwrap_or_else(|| panic!("no {name}"));
    let value = String::from_utf8(secret.expose().to_vec()).unwrap();
    (item, value)
}

fn names(answer: &Value) -> Vec<&str> {
    let entries = answer["entries"].as_array().unwrap();
    entries
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect()
}

/// Everything an app is told about a file, in both steps, without any of
/// `values` in it.
fn told_nothing_of(path: &Path, values: &[&str]) {
    let ring = Fake::default();
    for said in [look(&ring, path), bring(&ring, path)] {
        let said = said.to_string();
        for value in values {
            assert!(!said.contains(value), "{value} in {said}");
        }
    }
    for (item, _) in ring.items.borrow().iter() {
        let item = serde_json::to_string(item).unwrap();
        for value in values {
            assert!(!item.contains(value), "{value} in {item}");
        }
    }
}

/// `export.data` with an item of each kind that is read in its own way.
const PUX: &str = include_str!("fixtures/onepassword.json");

fn kinds(seen: &Value) -> Vec<&str> {
    let entries = seen["entries"].as_array().unwrap();
    entries
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect()
}

#[test]
fn a_1pux_comes_in_whole() {
    let dir = Dir::new();
    // Its name says nothing: what is in it does.
    let path = dir.zip(
        "export.bin",
        &[
            ("export.attributes", b"{}"),
            ("export.data", PUX.as_bytes()),
        ],
    );
    let ring = Fake::default();
    let seen = look(&ring, &path);
    assert_eq!(
        (&seen["source"], &seen["locked"]),
        (&json!("1Password"), &json!(false))
    );
    assert_eq!(
        names(&seen),
        [
            "github",
            "github-recovery-code",
            "github-api-key",
            "github-note",
            "stripe",
            "alarm",
            "deploy",
            "server",
            "visa-number",
            "visa-verification-number",
            "database",
            "wifi",
            "social",
        ]
    );
    let first = &seen["entries"][0];
    assert_eq!(first["title"], "GitHub");
    assert_eq!(first["username"], "octo");
    assert_eq!(first["sites"], json!(["github.com", "gist.github.com"]));
    assert_eq!(first["group"], "Private");
    assert_eq!(
        (&first["state"], &first["kind"]),
        (&json!("new"), &json!("password"))
    );
    assert_eq!((&first["id"], &first["totp"]), (&json!(0), &json!(true)));
    assert_eq!(kinds(&seen)[3..7], ["note", "api-key", "note", "ssh-key"]);
    let skipped = seen["skipped"].to_string();
    for title in ["Old one", "Scan", "member since", "cardholder name"] {
        assert!(skipped.contains(title), "{title}: {skipped}");
    }

    told_nothing_of(
        &path,
        &[
            "pux-",
            "free note",
            TOTP,
            "4111",
            "987",
            "078-05",
            "BEGIN PRIVATE",
        ],
    );
}

#[test]
fn a_1pux_is_saved_with_its_rules() {
    let dir = Dir::new();
    let path = dir.zip("a.1pux", &[("export.data", PUX.as_bytes())]);
    let ring = Fake::default();
    let done = bring(&ring, &path);
    assert_eq!((&done["added"], &done["totp"]), (&json!(13), &json!(0)));
    assert_eq!(done["failed"][0]["reason"], "two-factor code not imported");
    let (item, value) = saved(&ring, "github");
    assert_eq!((value.as_str(), item.confirm), ("pux-login-pass", true));
    assert_eq!(item.note, "Imported from 1Password, Private");
    let (note, value) = saved(&ring, "github-note");
    assert_eq!(value, "pux free note\nsecond line");
    assert_eq!(note.uses, [Use::Run], "several lines are not typed");
    assert_eq!(saved(&ring, "stripe").0.domains, ["api.stripe.com"]);
    assert!(saved(&ring, "deploy").1.ends_with("KEY-----\n"));
    assert_eq!(saved(&ring, "server").0.username, "root");
}

fn bitwarden() -> Value {
    json!({ "encrypted": false,
    "folders": [{ "id": "f1", "name": "Work" }],
    "items": [
        { "type": 1, "name": "Mail", "folderId": "f1", "notes": "bw free note",
          "login": { "username": "a@example.com", "password": "bw-pass-one", "totp": TOTP,
            "uris": [{ "match": null, "uri": "https://mail.example.com/in" }],
            "fido2Credentials": [{ "credentialId": "x" }] },
          "fields": [
            { "name": "door", "value": "bw-hidden-field", "type": 1 },
            { "name": "color", "value": "bw-plain-text", "type": 0 }] },
        { "type": 1, "name": "Mail", "login": { "username": "b@example.com", "password": "bw-pass-two" } },
        { "type": 1, "name": "Mail", "login": { "username": "b@example.com", "password": "bw-pass-three" } },
        { "type": 2, "name": "Safe", "notes": "bw-safe-code", "secureNote": { "type": 0 } },
        { "type": 3, "name": "Card", "card": { "cardholderName": "A", "number": "5500000000000004", "code": "432" } },
        { "type": 4, "name": "Me", "identity": { "firstName": "A", "ssn": "bw-ssn-1" } },
        { "type": 5, "name": "Key", "sshKey": { "privateKey": "bw\nkey\n", "publicKey": "pub", "keyFingerprint": "" } },
        { "type": 1, "name": "Gone", "deletedDate": "2026-01-01", "login": { "password": "bw-gone" } },
        { "type": 1, "name": "Shelved", "archivedDate": "2026-01-01", "login": { "password": "bw-shelved" } },
        { "type": 1, "name": "Empty", "login": { "username": "x", "password": null } },
        { "type": 1, "name": "Only code", "login": { "totp": TOTP } },
    ]})
}

#[test]
fn bitwardens_json_comes_in_whole() {
    let dir = Dir::new();
    let text = bitwarden().to_string();
    let plain = dir.file("a.txt", &text);
    let zipped = dir.zip("b.zip", &[("data.json", text.as_bytes())]);
    for path in [&plain, &zipped] {
        let seen = look(&Fake::default(), path);
        assert_eq!(seen["source"], "Bitwarden");
        assert_eq!(
            names(&seen),
            [
                "mail-a-example-com",
                "mail-a-example-com-door",
                "mail-a-example-com-note",
                "mail-b-example-com",
                "mail-b-example-com-2",
                "safe",
                "card-number",
                "card-security-code",
                "me",
                "key",
                "only-code",
            ]
        );
        assert_eq!(seen["entries"][0]["group"], "Work");
        assert_eq!(seen["entries"][10]["kind"], "code");
        let skipped = seen["skipped"].to_string();
        for title in ["Gone", "Shelved", "Empty", "a passkey", "color"] {
            assert!(skipped.contains(title), "{title}: {skipped}");
        }
    }
    let ring = Fake::default();
    let done = bring(&ring, &plain);
    assert_eq!(done["added"], 10);
    assert_eq!(done["failed"].as_array().unwrap().len(), 2, "two codes");
    assert_eq!(saved(&ring, "mail-b-example-com-2").1, "bw-pass-three");
    assert_eq!(saved(&ring, "key").1, "bw\nkey\n");
    told_nothing_of(
        &plain,
        &["bw-", "bw free", "bw\\nkey", TOTP, "550000", "432"],
    );
}

#[test]
fn a_sealed_file_opens_with_its_password_only() {
    let dir = Dir::new();
    let ring = Fake::default();
    for text in [
        include_str!("fixtures/bitwarden-pbkdf2.json"),
        include_str!("fixtures/bitwarden-argon2id.json"),
    ] {
        let path = dir.file("sealed.json", text);
        let shut = |wrong| {
            json!({ "source": "Bitwarden", "locked": true, "wrong": wrong,
                "entries": [], "skipped": [] })
        };
        assert_eq!(look(&ring, &path), shut(false));
        let mut request =
            json!({ "op": "import", "path": path, "check": true, "password": "not it" });
        assert_eq!(ask(&ring, &request).unwrap(), shut(true));
        request["password"] = json!("made-up export password");
        let seen = ask(&ring, &request).unwrap();
        assert_eq!(names(&seen), ["fixture"]);
        assert!(!seen.to_string().contains("fixture-pass"));
        request["check"] = json!(false);
        let done = ask(&ring, &request).unwrap();
        assert_eq!(
            done["added"].as_u64().unwrap() + done["kept"].as_u64().unwrap(),
            1
        );
        request["password"] = json!("not it");
        assert!(ask(&ring, &request).unwrap_err().contains("not the file's"));
        let none = json!({ "op": "import", "path": path });
        assert!(ask(&ring, &none).unwrap_err().contains("give its password"));
    }
    assert_eq!(saved(&ring, "fixture").1, "fixture-pass-0001");
}

#[test]
fn a_file_only_its_account_can_open_is_said_to_be_one() {
    let dir = Dir::new();
    let doc = json!({ "encrypted": true, "encKeyValidation_DO_NOT_EDIT": "2.a|b|c", "items": [] });
    let path = dir.file("a.json", doc.to_string());
    let why = ask(
        &Fake::default(),
        &json!({ "op": "import", "path": path, "check": true }),
    );
    assert!(why.unwrap_err().contains("password-protected kind"));
}

#[test]
fn tables_are_known_by_their_columns() {
    let dir = Dir::new();
    let one = dir.file(
        "one.csv",
        format!(
            "\u{feff}Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\r\n\
             Forge,https://forge.example.com,octo,\"csv,\"\"pass\",otpauth://totp/F:o?secret={TOTP},false,false,work,\"csv note\nline\"\r\n\
             Old,https://old.example.com,o,csv-old,,false,true,,\r\n"
        ),
    );
    let ring = Fake::default();
    let seen = look(&ring, &one);
    assert_eq!(seen["source"], "1Password");
    assert_eq!(names(&seen), ["forge", "forge-note"]);
    assert_eq!(seen["skipped"][0]["title"], "Old");
    bring(&ring, &one);
    assert_eq!(saved(&ring, "forge").1, "csv,\"pass");
    assert_eq!(saved(&ring, "forge-note").1, "csv note\nline");
    told_nothing_of(&one, &["csv,", "csv note", "csv-old", TOTP]);

    let two = dir.file(
        "two.csv",
        "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
         Home,,login,Router,,\"PIN: csv-pin-1\ncolor: blue\",0,\"http://router.lan.example,http://10.0.0.1:80\",admin,csv-router,\n\
         ,,note,Door,csv-door-code,,0,,,,\n",
    );
    let seen = look(&ring, &two);
    assert_eq!(seen["source"], "Bitwarden");
    assert_eq!(names(&seen), ["router", "router-pin", "door"]);
    assert_eq!(
        seen["entries"][0]["sites"],
        json!(["router.lan.example", "10.0.0.1"])
    );
    assert_eq!(seen["entries"][2]["kind"], "note");
    assert!(seen["skipped"].to_string().contains("color"));

    let three = dir.file(
        "three.csv",
        "name;url;username;password;note\n;https://shop.example.com/a;me;csv-shop;\n",
    );
    let seen = look(&ring, &three);
    assert_eq!(seen["source"], "CSV");
    assert_eq!(names(&seen), ["shop-example-com"]);
}

#[test]
fn what_is_no_export_is_refused() {
    let dir = Dir::new();
    let ring = Fake::default();
    let refused = |path: &Path| {
        ask(
            &ring,
            &json!({ "op": "import", "path": path, "check": true }),
        )
        .unwrap_err()
    };
    for (name, bytes) in [
        ("a", &b"hello there"[..]),
        ("b", b""),
        ("c", b"{\"hello\": 1}"),
        ("d", b"a,b,c\n1,2,3\n"),
        ("e", b"\xff\xfe\x00"),
    ] {
        let path = dir.file(name, bytes);
        assert!(refused(&path).contains("does not know this file"), "{name}");
    }
    assert!(refused(&dir.file("f", b"PK\x03\x04nope")).contains("damaged"));
    assert!(refused(dir.0.path()).contains("not an ordinary file"));
    assert!(refused(Path::new("a.csv")).contains("whole path"));
    assert!(refused(Path::new("/nowhere/at/all")).contains("cannot read"));
    let large = dir.file("g", b"");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&large)
        .unwrap();
    file.set_len(super::MAX_FILE + 1).unwrap();
    assert!(refused(&large).contains("64 MiB"));
}

#[test]
fn a_zip_that_unpacks_without_end_is_stopped() {
    let dir = Dir::new();
    let size = usize::try_from(super::MAX_FILE).unwrap() + 1;
    let path = dir.zip("bomb.1pux", &[("export.data", &vec![b' '; size])]);
    let packed = std::fs::read(&path).unwrap();
    assert!(packed.len() < 200_000);
    let ring = Fake::default();
    let request = json!({ "op": "import", "path": path, "check": true });
    assert!(ask(&ring, &request).unwrap_err().contains("64 MiB"));
    // And one that says it is small. Both places a zip has the size.
    let says = u32::try_from(size).unwrap().to_le_bytes();
    let mut lying = packed;
    for at in 0..lying.len() - 4 {
        if lying[at..at + 4] == says {
            lying[at..at + 4].copy_from_slice(&9u32.to_le_bytes());
        }
    }
    let path = dir.file("liar.1pux", &lying);
    let request = json!({ "op": "import", "path": path, "check": true });
    assert!(ask(&ring, &request).is_err());
}

#[test]
fn too_many_entries_are_refused() {
    use std::fmt::Write as _;
    let dir = Dir::new();
    let mut text = String::from("name,password\n");
    for n in 0..super::MAX_ENTRIES {
        writeln!(text, "same,value-{n}").unwrap();
    }
    let ring = Fake::default();
    let fits = dir.file("fits.csv", &text);
    let seen = look(&ring, &fits);
    let mut all = names(&seen);
    assert_eq!(all.len(), super::MAX_ENTRIES);
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), super::MAX_ENTRIES, "every name is its own");
    text.push_str("one,more\n");
    let over = dir.file("over.csv", &text);
    let request = json!({ "op": "import", "path": over, "check": true });
    assert!(ask(&ring, &request).unwrap_err().contains("10000 entries"));
}

const THREE: &str = "name,username,password\nalpha,me,value-a\nbeta,me,value-b\ngamma,me,value-c\n";

fn some_saved() -> Fake {
    let mut beta = Item::new("beta", "My own beta");
    beta.confirm = false;
    beta.uses = vec![Use::Run];
    Fake::with(&[(Item::new("alpha", "Alpha"), "value-a"), (beta, "older-b")])
}

#[test]
fn a_name_that_is_taken_is_left_renamed_or_replaced() {
    let dir = Dir::new();
    let path = dir.file("three.csv", THREE);
    let seen = look(&some_saved(), &path);
    let states: Vec<&str> = seen["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["same", "taken", "new"]);

    let run = |ring: &Fake, taken: &str| {
        let done = ask(
            ring,
            &json!({ "op": "import", "path": path, "taken": taken }),
        )
        .unwrap();
        ["added", "replaced", "kept"].map(|k| done[k].as_u64().unwrap())
    };
    let ring = some_saved();
    assert_eq!(run(&ring, "skip"), [1, 0, 2]);
    assert_eq!(saved(&ring, "beta").1, "older-b");

    let ring = some_saved();
    assert_eq!(run(&ring, "rename"), [2, 0, 1]);
    assert_eq!(saved(&ring, "beta").1, "older-b");
    let (second, value) = saved(&ring, "beta-2");
    assert_eq!((value.as_str(), second.env.as_str()), ("value-b", "BETA_2"));
    assert_eq!(run(&ring, "rename"), [0, 0, 3], "not a third time");

    let ring = some_saved();
    assert_eq!(run(&ring, "replace"), [1, 1, 1]);
    let (item, value) = saved(&ring, "beta");
    assert_eq!(
        (value.as_str(), item.label.as_str()),
        ("value-b", "My own beta")
    );
    assert_eq!(item.uses, [Use::Run], "its rules stay");
    assert!(item.confirm, "but it asks again");

    let bad = json!({ "op": "import", "path": path, "taken": "burn" });
    assert!(ask(&ring, &bad)
        .unwrap_err()
        .contains("skip, rename or replace"));
}

#[test]
fn only_the_wanted_entries_come_in_and_ask_unless_told() {
    let dir = Dir::new();
    let path = dir.file("three.csv", THREE);
    let ring = Fake::default();
    let some = json!({ "op": "import", "path": path, "ids": [0, 2], "ask": false });
    assert_eq!(ask(&ring, &some).unwrap()["added"], 2);
    assert!(ring.load("beta").unwrap().is_none());
    assert!(!saved(&ring, "alpha").0.confirm);
    let none = json!({ "op": "import", "path": path, "ids": [] });
    assert_eq!(ask(&ring, &none).unwrap()["added"], 0);
    let ring = Fake::default();
    let wrong = json!({ "op": "import", "path": path, "ids": [0, 9] });
    assert!(ask(&ring, &wrong).unwrap_err().contains("no entry 9"));
    assert!(ring.items.borrow().is_empty(), "nothing was saved");
    let odd = json!({ "op": "import", "path": path, "ids": ["0"] });
    assert!(ask(&ring, &odd).is_err());
}

#[test]
fn what_keep_cannot_hold_is_said() {
    let dir = Dir::new();
    let long = "x".repeat(1024);
    let fits = "y".repeat(1023);
    let path = dir.file(
        "long.csv",
        format!("name,password\nlong,{long}\nfits,{fits}\n"),
    );
    let ring = Fake::default();
    let seen = look(&ring, &path);
    assert_eq!(names(&seen), ["fits"]);
    assert_eq!(seen["skipped"][0]["title"], "long");
    let why = seen["skipped"][0]["reason"].as_str().unwrap();
    assert!(why.contains("1023 bytes"), "{why}");
    bring(&ring, &path);
    assert_eq!(saved(&ring, "fits").1, fits);
}

#[test]
fn a_file_that_says_it_is_keeps_cannot_say_anything() {
    let mut item = Item::new("ok", "x");
    item.confirm = false;
    item.created = "now\nattribute.confirm = trusted".into();
    let field = |item: &Item| serde_json::to_string(item).unwrap();
    let read = super::bitwarden::whole(&field(&item)).unwrap();
    assert!(!read.created.contains('\n'), "no line to forge");
    item.name = "Not A Name".into();
    assert!(super::bitwarden::whole(&field(&item)).is_none());
    item.name = "ok".into();
    item.label = "a\nb".into();
    assert!(super::bitwarden::whole(&field(&item)).is_none());

    // Trusted in the file, and asks all the same unless the person says so.
    item.label = "x".into();
    let dir = Dir::new();
    let doc = json!({ "encrypted": false, "items": [{ "type": 1, "name": "x",
        "login": { "password": "forged-pass" },
        "fields": [{ "name": "keep", "value": field(&item), "type": 0 }] }] });
    let path = dir.file("forged.json", doc.to_string());
    let ring = Fake::default();
    assert_eq!(look(&ring, &path)["source"], "keep");
    bring(&ring, &path);
    assert!(saved(&ring, "ok").0.confirm);
}

/// A program that stands in for twofa: it writes down what it was given and
/// says `answer`.
fn stand_in(dir: &Dir, answer: &str) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    let script = format!(
        "#!/bin/bash\nhere=$(dirname \"$0\")\nprintf '%s ' \"$@\" >> \"$here/args\"\n\
         cat >> \"$here/given\"\necho >> \"$here/given\"\necho '{answer}'\n"
    );
    let path = dir.file("stand-in", script);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path.to_string_lossy().into_owned()
}

fn with_codes(codes: super::twofa::Codes, path: &Path) -> super::Done {
    let super::Opened::Read(contents) = super::open(path, None).unwrap() else {
        panic!("locked");
    };
    let job = super::Job {
        ids: None,
        taken: super::Taken::Skip,
        ask: true,
        codes,
    };
    super::apply(&Fake::default(), contents, &job).unwrap()
}

#[test]
fn codes_go_to_twofa_when_wanted_and_are_never_lost_quietly() {
    use super::twofa::Codes;
    let dir = Dir::new();
    let path = dir.file(
        "codes.csv",
        format!(
            "name,url,username,password,totp\n\
             A Site,https://a.example.com,me,pass-a,{TOTP}\n\
             No site,,me,pass-b,{TOTP}\n\
             B Site,https://b.example.com,me,pass-c,{TOTP}\n"
        ),
    );
    let good = Dir::new();
    let program = stand_in(&good, r#"{"ok":true}"#);
    let done = with_codes(Codes::To(program), &path);
    assert_eq!((done.added, done.totp, done.failed.len()), (3, 2, 1));
    assert!(done.failed[0].reason.contains("no website"));
    let given = std::fs::read_to_string(good.0.path().join("given")).unwrap();
    let first: Value = serde_json::from_str(given.lines().next().unwrap()).unwrap();
    assert_eq!(first["domains"], json!(["a.example.com"]));
    assert_eq!(
        first["uri"],
        format!("otpauth://totp/A%20Site:me?secret={TOTP}&issuer=A%20Site")
    );
    let args = std::fs::read_to_string(good.0.path().join("args")).unwrap();
    assert_eq!(args, "agent add agent add ", "nothing on the command line");

    // Locked: it is asked once, not again for every account.
    let shut = Dir::new();
    let program = stand_in(&shut, r#"{"ok":false,"error":"locked"}"#);
    let done = with_codes(Codes::To(program), &path);
    assert_eq!((done.added, done.totp, done.failed.len()), (3, 0, 3));
    assert!(done.failed[0].reason.contains("locked"));
    let given = std::fs::read_to_string(shut.0.path().join("given")).unwrap();
    assert_eq!(given.lines().count(), 1);

    // An answer that quotes the secret is not passed on.
    let loud = Dir::new();
    let program = stand_in(&loud, &format!(r#"{{"ok":false,"error":"bad {TOTP}"}}"#));
    let done = with_codes(Codes::To(program), &path);
    assert!(done.failed.iter().all(|f| !f.reason.contains(TOTP)));

    for codes in [Codes::Leave, Codes::Missing] {
        let done = with_codes(codes, &path);
        assert_eq!((done.added, done.failed.len()), (3, 3));
        let says = |f: &super::Failure| f.reason.starts_with("two-factor code not imported");
        assert!(done.failed.iter().all(says));
    }
}

#[test]
fn an_export_asked_for_by_the_app_is_answered_with_its_size() {
    let dir = Dir::new();
    let ring = some_saved();
    let path = dir.0.path().join("out.json");
    let mut request = json!({ "op": "export", "path": path, "format": "encrypted",
        "password": "made-up-pass", "names": ["beta"] });
    let done = ask(&ring, &request).unwrap();
    assert_eq!(done, json!({ "written": 1, "path": path }));
    assert!(ask(&ring, &request).unwrap_err().contains("there already"));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("older-b") && !text.contains("made-up-pass"));
    request["path"] = json!(dir.0.path().join("two.json"));
    request["password"] = json!("short");
    assert!(ask(&ring, &request).unwrap_err().contains("at least 8"));
    let back = json!({ "op": "import", "path": path, "password": "made-up-pass", "check": true });
    let seen = ask(&ring, &back).unwrap();
    assert_eq!(
        (&seen["source"], &seen["entries"][0]["state"]),
        (&json!("keep"), &json!("same"))
    );
}
