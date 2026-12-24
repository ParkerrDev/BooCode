//! A single review can wait for the user without blocking the socket listener.
use crate::frame;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::io::{self, Read};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const WAIT: Duration = Duration::from_secs(50);

#[derive(Default, Clone)]
pub struct Review(Arc<Mutex<Option<(usize, UnixStream)>>>);

impl Review {
    pub fn available(&self) -> Result<()> {
        let active = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("review closed"))?;
        ensure!(active.is_none(), "a link request is awaiting review");
        Ok(())
    }

    fn take(&self, id: usize) -> Option<UnixStream> {
        let mut active = self.0.lock().ok()?;
        if active.as_ref()?.0 != id {
            return None;
        }
        active.take().map(|(_, client)| client)
    }

    pub fn begin(&self, local: &UnixStream, id: usize, command: &[u8]) -> Result<()> {
        local.set_read_timeout(Some(WAIT))?;
        let mut reader = local.try_clone()?;
        let writer = local.try_clone()?;
        let mut active = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("review closed"))?;
        ensure!(active.is_none(), "a link request is awaiting review");
        let watch = self.clone();
        // The caller sends only one frame. EOF or a timeout withdraws the
        // popup. A normal reply wakes this reader after taking its slot.
        std::thread::Builder::new()
            .name("link-review".into())
            .spawn(move || {
                let _ = reader.read(&mut [0]);
                if watch.take(id).is_some() {
                    let withdraw = json!({"type":"withdraw","id":id});
                    let _ = frame::write_frame(
                        &mut io::stdout().lock(),
                        withdraw.to_string().as_bytes(),
                    );
                }
            })
            .context("starting link review")?;
        *active = Some((id, writer));
        if let Err(e) = frame::write_frame(&mut io::stdout().lock(), command) {
            active.take();
            let _ = local.shutdown(Shutdown::Read);
            return Err(e.into());
        }
        Ok(())
    }

    pub fn deliver(&self, bytes: &[u8]) -> Result<bool> {
        let response = serde_json::from_slice::<Value>(bytes)?;
        let Some(id) = response
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
        else {
            return Ok(false);
        };
        let review = response.get("type").and_then(Value::as_str) == Some("review");
        let Some(mut client) = self.take(id) else {
            // Cancellation can race the extension. Keep late answers out
            // of the bounded queue used by snapshots and scrolling.
            return Ok(review);
        };
        if !review {
            let error = br#"{"error":"reload the BooCode extension for link review"}"#;
            let _ = frame::write_frame(&mut client, error);
            let _ = client.shutdown(Shutdown::Read);
            return Ok(true);
        }
        let _ = frame::write_frame(&mut client, bytes);
        let _ = client.shutdown(Shutdown::Read);
        let ack = json!({"type":"received","id":id});
        frame::write_frame(&mut io::stdout().lock(), ack.to_string().as_bytes())?;
        Ok(true)
    }
}
