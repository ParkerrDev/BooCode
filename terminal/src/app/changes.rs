//! What changed in a thread's folder, out of the text the core writes.
use crate::model::Changed;

/// Lines of a diff that is read on the screen.
const LINES: usize = 40_000;

/// The files of a diff with the lines each gained and lost. New files that
/// git does not follow yet are in the list of files only.
pub fn files(review: &str) -> Vec<Changed> {
    let mut found: Vec<Changed> = Vec::new();
    let mut body = false;
    for line in review.lines().take(LINES) {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            body = false;
            let path = rest.rsplit_once(" b/").map_or(rest, |(_, path)| path);
            let path = path.trim_end_matches('"');
            // Staged and unstaged changes of one file are one line.
            if let Some(at) = found.iter().position(|c| c.path == path) {
                let known = found.remove(at);
                found.push(known);
            } else {
                found.push(Changed {
                    path: path.to_owned(),
                    ..Changed::default()
                });
            }
        } else if line.starts_with("@@") {
            body = true;
        } else if let Some(path) = line.strip_prefix("?? ") {
            found.push(Changed {
                path: path.trim_matches('"').to_owned(),
                ..Changed::default()
            });
        } else if body && let Some(file) = found.last_mut() {
            match line.as_bytes().first() {
                Some(b'+') => file.added = file.added.saturating_add(1),
                Some(b'-') => file.removed = file.removed.saturating_add(1),
                _ => {}
            }
        }
    }
    found
}

/// Only the diffs, without the lists of files that git prints above them.
pub fn diff(review: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in review.lines().take(LINES) {
        if line.starts_with("diff --git ") {
            inside = true;
        } else if matches!(line, "Staged" | "Working tree" | "") {
            // An empty line inside a diff starts with a space.
            inside = false;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REVIEW: &str = "/work/orchard
## master
MM src/a.rs
?? notes.md

Staged
diff --git a/src/a.rs b/src/a.rs
index 1..2 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,2 +1,2 @@
-old
+new
 same

Working tree
diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,2 +1,3 @@
 new
+++ counts as a line
 same
";

    #[test]
    fn a_review_becomes_files_and_a_diff() {
        let all: Vec<_> = files(REVIEW)
            .into_iter()
            .map(|c| (c.path, c.added, c.removed))
            .collect();
        assert_eq!(all, [("notes.md".into(), 0, 0), ("src/a.rs".into(), 2, 1)]);
        let text = diff(REVIEW);
        assert!(text.starts_with("diff --git") && !text.contains("Staged"));
        assert_eq!(text.matches("diff --git").count(), 2);
    }
}
