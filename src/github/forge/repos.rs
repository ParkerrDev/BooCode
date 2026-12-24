//! The repositories a signed-in person can clone, for the new project form.
use super::{
    gh::{Answer, block, rest},
    item::{one_line, text},
};
use serde_json::Value;

const PAGE: &str =
    "user/repos?sort=pushed&per_page=100&affiliation=owner,collaborator,organization_member";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repo {
    /// `owner/name`.
    pub name: String,
    pub about: String,
    pub private: bool,
}

fn read(page: &Value) -> Vec<Repo> {
    page.as_array()
        .into_iter()
        .flatten()
        .take(100)
        .map(|repo| Repo {
            name: one_line(&text(repo, "/full_name")),
            about: one_line(&text(repo, "/description")),
            private: repo.get("private").and_then(Value::as_bool) == Some(true),
        })
        .filter(|repo| repo.name.contains('/'))
        .collect()
}

/// The hundred repositories pushed to last.
/// # Errors
/// Says when `gh` is missing, signed out or offline.
pub fn repos() -> Answer<Vec<Repo>> {
    block(async { Ok(read(&rest(PAGE).await?)) })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn rows_without_a_name_are_left_out() {
        let page = json!([
            {"full_name": "owner/tool", "description": "Two\nlines", "private": true},
            {"full_name": null},
        ]);
        let found = super::read(&page);
        assert_eq!(found.len(), 1);
        assert!(found.iter().all(|r| r.name == "owner/tool" && r.private));
        assert!(found.iter().all(|r| !r.about.contains('\n')));
    }
}
