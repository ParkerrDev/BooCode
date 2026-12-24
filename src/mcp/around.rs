//! Agents hearing of each other, and what they say.
use super::Server;
use crate::{Result, around::Room, rpc::invalid};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Say {
    text: String,
    #[serde(default)]
    everyone: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReadChat {
    #[serde(default)]
    everyone: bool,
    before: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Quiet {
    minutes: i64,
    #[serde(default)]
    reason: String,
}

impl Server<'_> {
    fn chat_room(&self, everyone: bool) -> Result<Room> {
        match self.here {
            Some(thread) if !everyone => {
                Ok(Room::Project(self.store.thread_by_id(thread)?.project))
            }
            _ => Ok(Room::Everyone),
        }
    }

    pub(super) fn around(&self) -> Result<Value> {
        self.store.around(self.here).map(Value::from)
    }

    pub(super) fn say(&self, args: &Say) -> Result<Value> {
        // Without a thread it would look as if the person had written it.
        let thread = self
            .here
            .ok_or_else(|| invalid("Only an agent in a thread can write there"))?;
        let room = self.chat_room(args.everyone)?;
        self.store.say(room, Some(thread), &args.text)?;
        Ok(json!({"said": true, "answers": "They come by themselves with your next tool results."}))
    }

    pub(super) fn read_chat(&self, args: &ReadChat) -> Result<Value> {
        let room = self.chat_room(args.everyone)?;
        Ok(json!(self.store.chat(room, args.before, 40)?))
    }

    pub(super) fn quiet(&self, args: &Quiet) -> Result<Value> {
        self.store
            .quiet(self.thread(None)?, args.minutes, &args.reason)?;
        self.around()
    }
}
