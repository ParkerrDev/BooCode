use super::{Kind, command, detect, entry, pull, skill};

fn at_end(text: &str) -> Option<(Kind, usize, String, bool)> {
    detect(text, text.len()).map(|t| (t.kind, t.start, t.query, t.opens))
}

#[test]
fn each_mark_opens_its_own_list() {
    let made = |kind, start, query: &str, opens| Some((kind, start, query.to_owned(), opens));
    assert_eq!(at_end("see @sr"), made(Kind::Path, 4, "sr", false));
    assert_eq!(at_end("@"), made(Kind::Path, 0, "", true));
    assert_eq!(at_end("(@src/a"), made(Kind::Path, 1, "src/a", false));
    assert_eq!(at_end("/mod"), made(Kind::Slash, 0, "mod", true));
    assert_eq!(at_end("  /"), made(Kind::Slash, 2, "", true));
    assert_eq!(at_end("use $rev"), made(Kind::Skill, 4, "rev", false));
    assert_eq!(at_end(":rev"), made(Kind::Skill, 0, "rev", true));
    assert_eq!(at_end("fix #12"), made(Kind::Pull, 4, "12", false));
    assert_eq!(at_end("(#"), made(Kind::Pull, 1, "", false));
    assert_eq!(at_end("请看，@src"), made(Kind::Path, 9, "src", false));
}

#[test]
fn paths_money_addresses_and_line_marks_open_nothing() {
    for text in [
        "/usr/bin",
        "/a\\b",
        "$5",
        "$9.99",
        "$10k",
        "$5-10",
        "$1,000+",
        "$20/month",
        "€40mn",
        "me@host",
        "@table.tsx:266-271",
        "(@src/a.ts)",
        "http://a",
        "a#1",
        ":)",
        "done ",
        "",
    ] {
        assert_eq!(at_end(text), None, "{text}");
    }
    assert_eq!(detect("/usr/bin", 4), None);
    assert_eq!(detect("é", 1), None);
    assert_eq!(at_end(&"a".repeat(9000)), None);
}

#[test]
fn a_name_beats_a_description_and_a_prefix_beats_the_middle() {
    let order = |query: &str| {
        let mut all = [
            ("github-prior-art", "Search GitHub"),
            ("prune", "Find unused things"),
            ("humanizer", "Makes prose read well"),
        ]
        .into_iter()
        .filter_map(|(name, detail)| Some((skill(name, detail, "Personal Skill", query)?, name)))
        .collect::<Vec<_>>();
        all.sort_unstable();
        all.into_iter().map(|(_, name)| name).collect::<Vec<_>>()
    };
    assert_eq!(order("pr"), ["prune", "github-prior-art", "humanizer"]);
    assert_eq!(order("unused"), ["prune"]);
    assert_eq!(order("hmnz"), ["humanizer"]);
    assert_eq!(order("").len(), 3);
    assert_eq!(command("model", "Switch model", "model"), Some(0));
    assert_eq!(command("clear", "Start fresh", "zzz"), None);
}

#[test]
fn files_go_by_name_first_and_pull_requests_by_number_or_words() {
    let mut files = ["docs/main/guide.md", "src/domain.rs", "src/main.rs"]
        .into_iter()
        .filter_map(|p| Some((entry(p, "main")?, p)))
        .collect::<Vec<_>>();
    files.sort_unstable();
    let files: Vec<_> = files.into_iter().map(|(_, p)| p).collect();
    assert_eq!(
        files,
        ["src/main.rs", "src/domain.rs", "docs/main/guide.md"]
    );
    assert_eq!(entry("src/main.rs", "zzz"), None);
    assert!(entry("a.rs", "") < entry("src/a.rs", ""));
    assert_eq!(pull(42, "Fix zoom", "0042"), Some(0));
    assert_eq!(pull(142, "Fix zoom", "42"), Some(1));
    assert_eq!(pull(9, "Fix zoom steps", "zoom-fix"), Some(2));
    assert_eq!(pull(9, "Fix zoom", "menu"), None);
}
