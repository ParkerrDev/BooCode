// The prompt stays in the foreground owner's memory. The plugin can only
// request delivery of an already prepared message to its original destination.
use anyhow::{Context, Result, bail, ensure};
use omarchycode::Store;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

use tokio::{io::AsyncReadExt, net::UnixListener, time::timeout};

const IO_BOUND: Duration = Duration::from_millis(250);

fn address(store: &Store, thread: i64, ticket: &str) -> Result<PathBuf> {
    ensure!(
        thread > 0 && ticket.len() == 32 && ticket.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid launch"
    );
    let name = blake3::hash(format!("openair/{thread}/{ticket}").as_bytes()).to_hex();
    let short = name.get(..24).context("Missing launch identifier")?;
    Ok(store.directory().join(format!(".oa-{short}")))
}

struct Listener {
    path: PathBuf,
    socket: UnixListener,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _removed = std::fs::remove_file(&self.path);
    }
}

impl Listener {
    async fn accept(&self, ticket: &str) -> Result<UnixStream> {
        for _ in 0..64 {
            let (mut stream, _) = self.socket.accept().await?;
            let mut received = [0_u8; 32];
            let read = timeout(IO_BOUND, stream.read_exact(&mut received)).await;
            if matches!(read, Ok(Ok(32))) && received == ticket.as_bytes() {
                let connection = stream.into_std()?;
                connection.set_nonblocking(false)?;
                connection.set_write_timeout(Some(IO_BOUND))?;
                return Ok(connection);
            }
        }
        bail!("Too many invalid requests. No prompt was sent.")
    }

    async fn wait(path: PathBuf, thread: i64, ticket: &str, seconds: u64) -> Result<UnixStream> {
        let socket = UnixListener::bind(&path).context("Cannot prepare local launch")?;
        let listener = Self { path, socket };
        let info = json!({"thread":thread, "ticket":ticket, "seconds":seconds});
        writeln!(io::stdout(), "{info}")?;
        io::stdout().flush()?;
        timeout(Duration::from_secs(seconds), listener.accept(ticket))
            .await
            .context("Launch expired. No prompt was sent.")?
    }
}

pub fn ready(store: &Store, args: &[String]) -> Result<()> {
    let (thread, seconds) = match args {
        [id] => (id.parse()?, 120_u64),
        [id, limit] => (id.parse()?, limit.parse()?),
        _ => bail!("Use boocode openair-ready THREAD [SECONDS] with a prompt on stdin"),
    };
    ensure!((1..=120).contains(&seconds), "Choose 1 to 120 seconds");
    let text = crate::tail_input(omarchycode::MAX_PROMPT_BYTES)?;
    omarchycode::validate_body(&text)?;
    ensure!(
        !omarchycode::local_prompt(&text),
        "Choose a provider prompt"
    );
    let current = store.thread_by_id(thread)?;
    ensure!(
        store.inspect(thread)?.turn.is_none(),
        "Wait for the current turn"
    );
    let target = store.delivery_target(thread, &current.provider)?;
    let mut bytes = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let ticket = format!("{:032x}", u128::from_be_bytes(bytes));
    let path = address(store, thread, &ticket)?;
    let mut peer = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(Listener::wait(path, thread, &ticket, seconds))?;
    crate::send_to(store, (thread, Some(&target)), &text, &[], move |_| {
        // A disconnected requester may inspect the thread. Never resend.
        let _acknowledged = peer.write_all(b"1");
    })
}

pub(super) fn request(store: &Store, thread: i64, ticket: &str) -> Result<Value> {
    let mut peer = UnixStream::connect(address(store, thread, ticket)?)?;
    peer.set_write_timeout(Some(IO_BOUND))?;
    peer.set_read_timeout(Some(Duration::from_secs(2)))?;
    peer.write_all(ticket.as_bytes())?;
    let mut accepted = [0_u8; 1];
    peer.read_exact(&mut accepted)?;
    ensure!(&accepted == b"1", "Request was not accepted");
    Ok(json!({"started":true}))
}
