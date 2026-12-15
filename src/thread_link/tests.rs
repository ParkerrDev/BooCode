use super::*;

const W: u128 = 0x0123_4567_89ab_cdef_0011_2233_4455_6677;

fn link(thread: i64) -> ThreadLink {
    ThreadLink {
        workspace: W,
        thread,
    }
}

#[test]
fn a_link_round_trips_and_rejects_near_misses() {
    let url = link(42).url();
    assert_eq!(url, "p3code://thread/0123456789abcdef0011223344556677/42");
    assert_eq!(ThreadLink::parse(&format!("  {url}\n")), Some(link(42)));
    for bad in [
        format!("{url}x"),
        format!("{url}/"),
        "p3code://thread/0123456789ABCDEF0011223344556677/42".into(),
        "p3code://thread/0123456789abcdef0011223344556677/042".into(),
        "p3code://thread/0123456789abcdef0011223344556677/0".into(),
        "p3code://thread/0123456789abcdef001122334455667/42".into(),
        "p3code://thread/0123456789abcdef0011223344556677/99999999999999999999".into(),
        "p3code://pair#2~x".into(),
    ] {
        assert_eq!(ThreadLink::parse(&bad), None, "{bad}");
    }
}

#[test]
fn find_reads_bare_angled_and_labelled_links_in_order() -> crate::Result<()> {
    let a = link(1).url();
    let b = link(2).url();
    let c = link(3);
    let text = format!(
        "See {a}. Then <{b}> and {} too, not x{a}",
        c.markdown("Fix [the] login\\flow")
    );
    let found = find(&text);
    let links: Vec<_> = found.iter().map(|f| f.link.thread).collect();
    assert_eq!(links, [1, 2, 3]);
    let [first, second, third] = found.as_slice() else {
        return Err(crate::Error::Invalid("three links expected".into()));
    };
    assert_eq!(text.get(first.range.clone()), Some(a.as_str()));
    assert_eq!(
        text.get(second.range.clone()),
        Some(format!("<{b}>").as_str())
    );
    let labelled = c.markdown("Fix [the] login\\flow");
    assert_eq!(text.get(third.range.clone()), Some(labelled.as_str()));
    assert_eq!(third.label.as_deref(), Some("Fix [the] login\\flow"));
    assert_eq!(first.label, None);
    Ok(())
}

#[test]
fn a_link_inside_a_label_belongs_to_the_labelled_link() {
    let text = format!("[{}]({})", link(1).url(), link(2).url());
    let found = find(&text);
    assert_eq!(found.len(), 1);
    let only = found.first().map(|f| (f.range.clone(), f.link.thread));
    assert_eq!(only, Some((0..text.len(), 2)));
}

#[test]
fn markdown_labels_stay_on_one_line() {
    let md = link(7).markdown("Line one\nline two");
    assert_eq!(md, format!("[Line one line two]({})", link(7).url()));
}

#[test]
fn copy_reference_prefers_the_latest_linked_pull_request() -> crate::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let project = store.snapshot()?.projects.first().map_or(1, |p| p.id);
    let linked = store.thread(project, "Codex", None)?;
    let plain = store.thread(project, "Codex", None)?;
    store.writer()?.execute_batch(&format!(
        "INSERT INTO github_links(thread,url,title) VALUES
         ({linked},'https://github.com/o/r/pull/3','Older'),
         ({linked},'https://github.com/o/r/pull/7','Newer'),
         ({linked},'https://github.com/o/r/issues/9','Issue'),
         ({plain},'https://github.com/o/r/issues/4','Issue only');"
    ))?;
    let workspace = store.workspace_id()?;
    assert_eq!(workspace, store.workspace_id()?, "the identity is stable");
    assert_eq!(
        store.thread_reference(linked)?,
        Reference::Pull("https://github.com/o/r/pull/7".into())
    );
    let reference = store.thread_reference(plain)?;
    assert_eq!(
        reference,
        Reference::Thread(ThreadLink {
            workspace,
            thread: plain
        })
    );
    assert_eq!(reference.copied(), "Thread copied");
    let pulls: Vec<_> = store
        .snapshot()?
        .threads
        .into_iter()
        .map(|t| (t.id, t.pull))
        .collect();
    assert!(pulls.contains(&(linked, Some("https://github.com/o/r/pull/7".into()))));
    assert!(pulls.contains(&(plain, None)));
    assert_eq!(
        store.thread_by_id(linked)?.pull.as_deref(),
        Some("https://github.com/o/r/pull/7")
    );
    Ok(())
}

#[test]
fn links_open_only_threads_of_this_workspace() -> crate::Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let project = store.snapshot()?.projects.first().map_or(1, |p| p.id);
    let id = store.thread(project, "Codex", None)?;
    let own = store.thread_link(id)?;
    assert_eq!(store.linked_thread(own)?.id, id);
    assert_eq!(store.thread_argument(&own.url())?, id);
    assert_eq!(store.thread_argument(&id.to_string())?, id);
    let foreign = ThreadLink {
        workspace: own.workspace ^ 1,
        ..own
    };
    let err = store.linked_thread(foreign).err().map(|e| e.to_string());
    assert_eq!(
        err.as_deref(),
        Some("This thread belongs to another BooCode workspace")
    );
    let gone = ThreadLink {
        thread: id.saturating_add(100),
        ..own
    };
    let err = store.linked_thread(gone).err().map(|e| e.to_string());
    assert_eq!(
        err.as_deref(),
        Some("This thread is no longer in this workspace")
    );
    assert!(store.thread_argument("p3code://thread/x").is_err());
    assert!(store.thread_link(id.saturating_add(100)).is_err());
    Ok(())
}

#[test]
fn a_pull_request_is_named_by_its_number() {
    assert_eq!(pull_label("https://github.com/o/r/pull/7"), "PR #7");
    assert_eq!(pull_label("https://github.com/o/r/pull/"), "Pull request");
    assert_eq!(pull_label("https://github.com/o/r/pull/7x"), "Pull request");
}
