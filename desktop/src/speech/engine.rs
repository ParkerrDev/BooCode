use super::{Rate, script::Part, voice::Voice};
use anyhow::{Context, Result, ensure};
use rustix::process::{Pid, Signal, kill_process};
use std::{
    fs::{self, File},
    io::{Seek, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Control {
    cancelled: AtomicBool,
    paused: AtomicBool,
}

pub(super) struct Ticket {
    control: Arc<Control>,
    pub events: Receiver<Report>,
}

impl Ticket {
    pub fn sample() -> Self {
        Self {
            control: Arc::default(),
            events: mpsc::sync_channel(1).1,
        }
    }

    pub fn pause(&self, paused: bool) {
        self.control.paused.store(paused, Ordering::Release);
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.control.cancelled.store(true, Ordering::Release);
    }
}

pub(super) enum Report {
    Loading(usize),
    Playing(usize),
    Done(Result<()>),
}

pub(super) struct Request {
    pub voice: Voice,
    pub rate: Rate,
    pub parts: Arc<[Part]>,
    pub first: usize,
}

struct Work {
    request: Request,
    control: Arc<Control>,
    events: SyncSender<Report>,
    wake: rune::Waker,
}

impl Work {
    fn report(&self, event: Report) {
        if self.events.try_send(event).is_ok() {
            (self.wake)();
        }
    }
}

pub(super) struct Engine {
    sender: Option<SyncSender<Work>>,
    handle: Option<JoinHandle<()>>,
    shutdown: Arc<AtomicBool>,
}

impl Engine {
    pub fn new() -> Result<Self> {
        let (sender, rx) = mpsc::sync_channel::<Work>(4);
        let shutdown = Arc::new(AtomicBool::new(false));
        let quit = shutdown.clone();
        let handle = thread::Builder::new()
            .name("reply audio".into())
            .spawn(move || {
                for work in rx.into_iter().take(1_000_000) {
                    if quit.load(Ordering::Acquire) {
                        break;
                    }
                    if !work.control.cancelled.load(Ordering::Acquire) {
                        work.report(Report::Done(play(&work, &quit)));
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            handle: Some(handle),
            shutdown,
        })
    }

    pub fn start(&self, request: Request, paused: bool, wake: rune::Waker) -> Result<Ticket> {
        let control = Arc::new(Control::default());
        control.paused.store(paused, Ordering::Release);
        let (events, rx) = mpsc::sync_channel(1025);
        let work = Work {
            request,
            control: control.clone(),
            events,
            wake,
        };
        self.sender
            .as_ref()
            .context("Speech unavailable")?
            .try_send(work)
            .map_err(|_| anyhow::anyhow!("Voice is busy. Try again."))?;
        Ok(Ticket {
            control,
            events: rx,
        })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        self.sender.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct Process {
    child: Child,
    since: Instant,
    paused: bool,
    file: PathBuf,
}

impl Process {
    fn start(mut cmd: Command, file: &Path, input: Stdio) -> Result<Self> {
        let child = cmd
            .current_dir(file.parent().context("Missing audio directory")?)
            .stdin(input)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("Could not start the local speech or audio tool")?;
        Ok(Self {
            child,
            since: Instant::now(),
            paused: false,
            file: file.into(),
        })
    }

    fn finished(&mut self, paused: bool) -> Result<bool> {
        if let Some(status) = self.child.try_wait()? {
            ensure!(
                status.success(),
                "The local voice or audio player failed. Check Voice settings."
            );
            return Ok(true);
        }
        if self.paused != paused {
            let signal = if paused { Signal::STOP } else { Signal::CONT };
            kill_process(Pid::from_child(&self.child), signal)?;
            self.paused = paused;
            self.since = Instant::now();
        }
        ensure!(
            paused || self.since.elapsed() < Duration::from_secs(180),
            "Speech timed out"
        );
        Ok(false)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn render(job: &Request, dir: &Path, index: usize) -> Result<Process> {
    let part = job.parts.get(index).context("Missing speech passage")?;
    let output = job.voice.path(dir, index);
    let cmd = job.voice.prepare(job.rate, &output);
    let mut stdin = tempfile::tempfile_in(dir)?;
    writeln!(stdin, "{}", part.text)?;
    stdin.rewind()?;
    Process::start(cmd, &output, stdin.into())
}

fn audio_ready(path: &Path) -> Result<()> {
    use std::io::Read;
    let mut file = File::open(path).context("No audio was generated")?;
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    let valid = header.starts_with(b"RIFF") && header.ends_with(b"WAVE")
        || header.starts_with(b"FORM") && (header.ends_with(b"AIFC") || header.ends_with(b"AIFF"));
    ensure!(
        valid && (64..=64 * 1024 * 1024).contains(&file.metadata()?.len()),
        "No playable audio from this voice"
    );
    Ok(())
}

fn audio_folder() -> Result<tempfile::TempDir> {
    Ok(tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()?)
}

fn play(work: &Work, quit: &AtomicBool) -> Result<()> {
    let folder = audio_folder()?;
    let dir = folder.path().canonicalize()?;
    let job = &work.request;
    let mut next = job.first;
    let mut playing = None::<Process>;
    let mut rendering = Some(render(job, &dir, next)?);
    for _ in 0..4_320_000 {
        if quit.load(Ordering::Acquire) || work.control.cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        let paused = work.control.paused.load(Ordering::Acquire);
        if let Some(player) = &mut playing
            && player.finished(paused)?
        {
            fs::remove_file(&player.file)?;
            playing = None;
            if rendering.is_none() {
                return Ok(());
            }
            work.report(Report::Loading(next));
        }
        if let Some(process) = &mut rendering
            && process.finished(false)?
            && playing.is_none()
            && !paused
        {
            audio_ready(&process.file)?;
            let cmd = job.voice.player(&process.file)?;
            if work.control.cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            playing = Some(Process::start(cmd, &process.file, Stdio::null())?);
            work.report(Report::Playing(next));
            next = next.saturating_add(1);
            rendering = if next < job.parts.len() {
                Some(render(job, &dir, next)?)
            } else {
                None
            };
        }
        thread::sleep(Duration::from_millis(20));
    }
    anyhow::bail!("Reading session expired")
}

pub fn check_voice() -> Result<()> {
    let voices = super::voice::discover()?;
    let voice = voices.first().context("No local speech voice found")?;
    let folder = audio_folder()?;
    let dir = folder.path().canonicalize()?;
    for rate in Rate::ALL {
        let request = Request {
            voice: voice.clone(),
            rate,
            first: 0,
            parts: super::script::script(
                "This is an offline test of the desktop voice. Reading starts here.",
                0,
                true,
            )?
            .into(),
        };
        let mut process = render(&request, &dir, 0)?;
        for _ in 0..3000 {
            if process.finished(false)? {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        ensure!(
            process.child.try_wait()?.is_some(),
            "Could not prepare the voice sample in 30 seconds"
        );
        audio_ready(&process.file)?;
        writeln!(
            std::io::stdout(),
            "{} {} {} bytes {} ms",
            voice.detail,
            rate.label(),
            fs::metadata(&process.file)?.len(),
            process.since.elapsed().as_millis()
        )?;
        fs::remove_file(&process.file)?;
    }
    Ok(())
}
