use super::*;
use crate::agents::{tree, visible};
use std::collections::BTreeSet;

fn thread(id: i64, parent: Option<i64>) -> net::Thread {
    net::Thread {
        id,
        parent,
        project: 1,
        title: format!("Task {id}"),
        provider: "Echo".into(),
        status: "running".into(),
    }
}

fn family(control: bool) -> Workspace {
    Workspace {
        control,
        projects: vec![net::Project {
            id: 1,
            name: "Notes".into(),
        }],
        threads: vec![
            thread(4, Some(3)),
            thread(3, Some(1)),
            thread(2, Some(1)),
            thread(1, None),
            thread(5, None),
        ],
        pending_reviews: BTreeSet::from([4]),
        ..Workspace::default()
    }
}

#[test]
fn folded_agents_count_live_work_without_exposing_unavailable_reviews() -> Result<()> {
    for control in [false, true] {
        let ws = family(control);
        let rows = tree(&ws, 1);
        let root = rows.first().context("parent")?;
        assert_eq!(root.thread.id, 1);
        assert_eq!(root.children.total, 3);
        assert_eq!(root.children.running, 3);
        assert_eq!(root.children.reviews, usize::from(control));
        let folded = |ids: &[i64], family| {
            visible(&rows, &ids.iter().copied().collect(), family)
                .map(|r| r.thread.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(folded(&[], None), [1, 3, 4, 2, 5]);
        assert_eq!(folded(&[3], Some(1)), [1, 3, 2]);
        assert_eq!(folded(&[1, 3], None), [1, 5]);
    }
    Ok(())
}

#[test]
fn imported_cycles_and_missing_parents_leave_each_thread_reachable_once() {
    let mut ws = family(true);
    ws.threads = vec![
        thread(2, Some(1)),
        thread(1, Some(2)),
        thread(3, Some(2)),
        thread(4, Some(4)),
        thread(5, Some(8)),
        thread(6, Some(9)),
        net::Thread {
            project: 2,
            ..thread(9, None)
        },
    ];
    let rows = tree(&ws, 1);
    let seen = visible(&rows, &BTreeSet::new(), None)
        .map(|a| a.thread.id)
        .collect::<Vec<_>>();
    assert_eq!(seen, [4, 5, 6, 2, 1, 3]);
    assert!(
        rows.iter()
            .filter(|a| a.thread.id >= 4)
            .all(|a| a.depth == 0)
    );
}

#[test]
fn full_index_of_nested_threads_folds_without_recursion() -> Result<()> {
    let ws = Workspace {
        threads: (1_i64..=4096)
            .rev()
            .map(|id| thread(id, id.checked_sub(1)))
            .collect(),
        ..Workspace::default()
    };
    let rows = tree(&ws, 1);
    assert_eq!(rows.last().context("last child")?.depth, 4095);
    assert_eq!(rows.first().context("root")?.children.total, 4095);
    assert_eq!(visible(&rows, &BTreeSet::from([3]), Some(1)).count(), 3);
    Ok(())
}

#[test]
fn family_view_keeps_drafts_separate_and_back_returns_to_the_same_page() -> Result<()> {
    let mut s = State::initial();
    s.ws = family(true);
    s.chat(4);
    s.before = 12;
    s.draft = TextEdit::new("One");
    s.folded = BTreeSet::from([1, 3, 5]);
    let mut rt = Runtime::new(s, view::screen, (320., 680.), Env::new(true, 2.));
    tap(&mut rt, "agents")?;
    assert!(rt.find("thread-5").is_none());
    assert_eq!(rt.state.folded, BTreeSet::from([5]));
    tap(&mut rt, "thread-4")?;
    assert_eq!(rt.state.before, 12);
    tap(&mut rt, "agents")?;
    tap(&mut rt, "thread-1")?;
    assert_eq!(rt.state.draft.text, "");
    rt.state.draft = TextEdit::new("Two");
    tap(&mut rt, "agents")?;
    tap(&mut rt, "fold-3")?;
    assert!(rt.find("thread-4").is_none());
    tap(&mut rt, "fold-3")?;
    tap(&mut rt, "thread-4")?;
    assert_eq!(rt.state.draft.text, "One");
    assert_eq!(rt.state.saved.get(&1).map(String::as_str), Some("Two"));
    rt.state.disconnect();
    assert!(rt.state.folded.is_empty());
    Ok(())
}

#[test]
fn reading_an_agent_does_not_enable_stopping_or_writing() -> Result<()> {
    let mut s = State::initial();
    s.ws = family(false);
    s.chat(2);
    let mut rt = Runtime::new(s, view::screen, (375., 690.), Env::new(false, 2.));
    tap(&mut rt, "agents")?;
    tap(&mut rt, "thread-3")?;
    rt.update(|s, _| {
        s.transcript.running = true;
        s.transcript.turn = Some("active".into());
    });
    rt.frame(0.);
    assert_eq!(rt.state.thread, 3);
    for key in ["stop", "draft", "delegate", "review-tool", "branches"] {
        assert!(rt.find(key).is_none());
    }
    Ok(())
}

#[test]
fn only_work_in_the_open_family_keeps_the_list_polling() -> Result<()> {
    let mut s = State::initial();
    s.ws = family(true);
    s.chat(2);
    let mut rt = Runtime::new(s, view::screen, (375., 690.), Env::new(true, 2.));
    tap(&mut rt, "agents")?;
    tap(&mut rt, "fold-1")?;
    rt.update(|s, tx| s.accept(Reply::Projects(family(true)), tx));
    assert!(rt.state.refresh.is_some());
    let mut updated = family(true);
    for thread in updated.threads.iter_mut().filter(|t| t.id != 5) {
        thread.status = "idle".into();
    }
    rt.update(|s, tx| s.accept(Reply::Projects(updated), tx));
    assert!(rt.state.refresh.is_none());
    assert!(rt.state.folded.contains(&1));
    assert!(rt.state.page == Page::Agents);
    Ok(())
}

fn fold_cost(rt: &mut Runtime<State>, folded: bool) -> Result<u128> {
    let (x, y) = rt.find("fold-1").context("Root disclosure")?;
    let started = Instant::now();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    let micros = started.elapsed().as_micros();
    assert_eq!(rt.state.folded.contains(&1), folded);
    assert_eq!(rt.find("thread-2").is_none(), folded);
    assert!(rt.find("thread-1").is_some());
    Ok(micros)
}

#[test]
fn repeated_folds_keep_children_reachable_at_two_list_sizes() -> Result<()> {
    let output = std::env::var_os("P3_PHONE_TREE_TIMINGS");
    let mut trials = BTreeMap::new();
    for total in [36_i64, 256] {
        let mut s = State::initial();
        s.ws = family(true);
        s.ws.threads = (1..=total)
            .map(|id| thread(id, (id > 1).then_some(1)))
            .collect();
        s.page = Page::Agents;
        s.thread = 1;
        let mut rt = Runtime::new(s, view::screen, (440., 956.), Env::new(true, 3.));
        rt.frame(0.);
        let mut samples = Vec::new();
        for _ in 0..if output.is_some() { 32 } else { 2 } {
            samples.push([fold_cost(&mut rt, true)?, fold_cost(&mut rt, false)?]);
        }
        trials.insert(total, samples);
    }
    if let Some(path) = output {
        let file = std::fs::File::create_new(path)?;
        serde_json::to_writer(file, &trials)?;
    }
    Ok(())
}

#[test]
fn losing_control_hides_review_and_stop_until_reconnected() -> Result<()> {
    let mut s = State::initial();
    s.ws = family(true);
    s.chat(4);
    s.draft = TextEdit::new("Keep private");
    s.transcript.running = true;
    s.transcript.turn = Some("active".into());
    let mut rt = Runtime::new(s, view::screen, (375., 690.), Env::new(false, 2.));
    tap(&mut rt, "agents")?;
    rt.update(|s, tx| s.accept(Reply::Projects(family(false)), tx));
    assert!(!rt.state.ws.control);
    assert!(rt.state.ws.pending_reviews.is_empty());
    tap(&mut rt, "back")?;
    for id in ["draft", "delegate", "stop", "branches"] {
        assert!(rt.find(id).is_none());
    }
    assert_eq!(rt.state.draft.text, "Keep private");
    tap(&mut rt, "agents")?;
    rt.update(|s, tx| s.accept(Reply::Projects(family(true)), tx));
    assert!(!rt.state.ws.control);
    Ok(())
}

#[test]
fn each_project_owns_its_agents_and_review_counts_at_the_workspace_limit() -> Result<()> {
    let mut ws = family(true);
    ws.threads.clear();
    ws.pending_reviews.clear();
    for project in 1_i64..=2048 {
        let id = project.saturating_mul(2);
        let parent = id.saturating_sub(1);
        ws.threads.push(net::Thread {
            project,
            ..thread(id, Some(parent))
        });
        ws.threads.push(net::Thread {
            project,
            ..thread(parent, Some(0))
        });
        if project.rem_euclid(2) == 0 {
            ws.pending_reviews.insert(id);
        }
    }
    let groups = crate::agents::projects(&ws);
    assert_eq!(groups.len(), 2048);
    for (project, rows) in groups {
        let root = rows.first().context("parent")?;
        assert_eq!(rows.len(), 2);
        assert_eq!(root.thread.project, project);
        assert_eq!(
            root.children.reviews,
            usize::from(project.rem_euclid(2) == 0)
        );
        assert_eq!(root.children.total, 1);
    }
    Ok(())
}
