//! Goals of threads, set and changed for the person.
use super::Server;
use crate::{Error, Result, check, goal::Rules, rpc::invalid};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Do {
    #[default]
    Read,
    Set,
    Pause,
    Resume,
    End,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Ask {
    thread: Option<i64>,
    #[serde(default, rename = "do")]
    what: Do,
    goal: Option<String>,
    can_pause: Option<bool>,
    can_give_up: Option<bool>,
}

impl Server<'_> {
    pub(super) fn goal(&self, ask: &Ask) -> Result<Value> {
        let thread = ask
            .thread
            .or(self.here)
            .ok_or_else(|| invalid("Say which thread"))?;
        let now = self.store.goal(thread)?;
        let changes = ask.what != Do::Read || ask.can_pause.is_some() || ask.can_give_up.is_some();
        check(
            !changes || now.is_none() || self.here != Some(thread),
            "You work toward this goal, so it is not yours to change. The person can, above the \
             prompt.",
        )?;
        let kept = match &now {
            Some(goal) => goal.rules,
            None => self.store.goal_rules()?,
        };
        let rules = Rules {
            can_pause: ask.can_pause.unwrap_or(kept.can_pause),
            can_give_up: ask.can_give_up.unwrap_or(kept.can_give_up),
        };
        if rules != kept {
            self.store.set_goal_rules(Some(thread), rules)?;
        }
        match ask.what {
            Do::Read => (),
            Do::Set => {
                let wanted = ask.goal.as_deref().unwrap_or_default();
                self.store.set_goal(thread, wanted)?;
            }
            Do::Pause => self.store.pause_goal(thread)?,
            Do::Resume => self.store.resume_goal(thread)?,
            Do::End => {
                self.store.end_goal(thread)?;
                return Ok(json!({"thread": thread, "ended": true}));
            }
        }
        serde_json::to_value(self.store.goal(thread)?).map_err(Error::from)
    }
}
