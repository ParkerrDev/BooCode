use super::Rate;
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

#[derive(Clone, Debug)]
pub(super) enum Source {
    Apple(Option<String>),
    Espeak(PathBuf),
    Piper(PathBuf, PathBuf),
    #[cfg(test)]
    Test(PathBuf),
}

#[derive(Clone, Debug)]
pub(crate) struct Voice {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) detail: String,
    pub(super) source: Source,
}

impl Voice {
    pub(super) fn prepare(&self, rate: Rate, output: &Path) -> Command {
        match &self.source {
            Source::Apple(voice) => {
                let mut cmd = Command::new("/usr/bin/say");
                if let Some(name) = voice {
                    cmd.arg("-v").arg(name);
                }
                cmd.arg("-r")
                    .arg(rate.words())
                    .arg("-o")
                    .arg(output)
                    .args(["-f", "-"]);
                cmd
            }
            Source::Espeak(exe) => {
                let mut cmd = Command::new(exe);
                cmd.arg("-s")
                    .arg(rate.words())
                    .arg("-w")
                    .arg(output)
                    .arg("--stdin");
                cmd
            }
            Source::Piper(python, model) => {
                let mut cmd = Command::new(python);
                cmd.args(["-I", "-m", "piper", "-m"])
                    .arg(model)
                    .arg("--length-scale")
                    .arg(rate.length())
                    .arg("-f")
                    .arg(output);
                cmd
            }
            #[cfg(test)]
            Source::Test(path) => {
                let mut cmd = Command::new(path);
                cmd.arg("prepare").arg(output);
                cmd
            }
        }
    }

    pub(super) fn path(&self, folder: &Path, part: usize) -> PathBuf {
        let format = if matches!(self.source, Source::Apple(_)) {
            "aiff"
        } else {
            "wav"
        };
        folder.join(format!("{part}.{format}"))
    }

    pub(super) fn player(&self, audio: &Path) -> Result<Command> {
        #[cfg(test)]
        if let Source::Test(exe) = &self.source {
            let mut cmd = Command::new(exe);
            cmd.arg("play").arg(audio);
            return Ok(cmd);
        }
        let player = if matches!(self.source, Source::Apple(_)) || cfg!(target_os = "macos") {
            "/usr/bin/afplay"
        } else if Path::new("/usr/bin/pw-play").is_file() {
            "/usr/bin/pw-play"
        } else {
            "/usr/bin/aplay"
        };
        ensure!(
            Path::new(player).is_file(),
            "Install PipeWire or ALSA playback tools"
        );
        let mut cmd = Command::new(player);
        cmd.arg(audio);
        Ok(cmd)
    }
}

fn apple_voices(list: &mut Vec<Voice>) -> Result<()> {
    list.push(Voice {
        id: "mac.system".into(),
        label: "System voice".into(),
        detail: "macOS".into(),
        source: Source::Apple(None),
    });
    let file = tempfile::tempfile()?;
    let mut child = Command::new("/usr/bin/say")
        .args(["-v", "?"])
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(Stdio::null())
        .spawn()?;
    for _ in 0..200 {
        if let Some(exit) = child.try_wait()? {
            ensure!(exit.success(), "Could not list system voices");

            let mut reader = file;
            reader.rewind()?;
            let mut text = String::new();
            reader.take(512 * 1024).read_to_string(&mut text)?;
            parse_apple(list, &text);
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    child.wait()?;
    anyhow::bail!("The system voice list timed out")
}

fn parse_apple(list: &mut Vec<Voice>, text: &str) {
    let mut choices = Vec::new();
    for line in text.lines().take(512) {
        let Some((cols, _)) = line.split_once('#') else {
            continue;
        };
        let Some((name, language)) = cols.trim().rsplit_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || name.len() > 160 || name.starts_with('-') {
            continue;
        }
        choices.push(Voice {
            id: format!("mac.{name}.{language}"),
            label: name.into(),
            detail: language.replace('_', "-"),
            source: Source::Apple(Some(name.into())),
        });
    }
    choices.sort_by_cached_key(|v| v.label.to_lowercase());
    list.extend(choices);
}

fn piper_label(stem: &str) -> String {
    let mut words = stem.splitn(2, '-');
    let _ = words.next();
    let Some(rest) = words.next() else {
        return stem.to_owned();
    };
    let (speaker, quality) = rest.rsplit_once('-').unwrap_or((rest, ""));
    let Some(initial) = speaker.chars().next() else {
        return stem.to_owned();
    };
    let suffix = speaker
        .get(initial.len_utf8()..)
        .unwrap_or_default()
        .replace('_', " ");
    let name = format!("{}{suffix}", initial.to_uppercase());
    if quality.is_empty() || quality == "medium" {
        name
    } else {
        format!("{name} ({quality})")
    }
}

fn piper(list: &mut Vec<Voice>, base: &Path, name: &str) {
    let python = base.join("venv/bin/python");
    if !python.is_file() {
        return;
    }
    let Ok(files) = fs::read_dir(base.join("voices")) else {
        return;
    };
    for entry in files.take(128).flatten() {
        let model = entry.path();
        if !model.is_file()
            || model.extension().is_none_or(|s| s != "onnx")
            || !model.with_extension("onnx.json").is_file()
        {
            continue;
        }
        let Some(stem) = model
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() <= 160 && !s.contains(char::is_control))
        else {
            continue;
        };
        list.push(Voice {
            id: format!("piper.{name}.{stem}"),
            label: piper_label(stem),
            detail: format!(
                "Piper · {} · {name}",
                stem.split('-').next().unwrap_or_default().replace('_', "-")
            ),
            source: Source::Piper(python.clone(), model),
        });
    }
}

pub(super) fn discover() -> Result<Vec<Voice>> {
    let mut list = Vec::new();
    if cfg!(target_os = "macos") {
        apple_voices(&mut list)?;
    }
    let home = std::env::var_os("HOME").context("No home folder")?;
    let data = PathBuf::from(home).join(".local/share");
    piper(&mut list, &data.join("omarchycode/speech"), "P3 Code");
    piper(&mut list, &data.join("openair-home"), "OpenAir");
    for executable in ["/usr/bin/espeak-ng", "/usr/bin/espeak"] {
        if Path::new(executable).is_file() {
            list.push(Voice {
                id: "espeak".into(),
                label: "System voice".into(),
                detail: "eSpeak".into(),
                source: Source::Espeak(executable.into()),
            });
            break;
        }
    }
    Ok(list)
}
