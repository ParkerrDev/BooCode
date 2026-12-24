//! Preferences that stay on this device, in `preferences.json` beside the workspace.
//! The synced `Interface` keeps its shape, so an older paired computer can still read it.
use super::Colors;
use crate::{Action, Studio};
use rune::{El, Transition, Tx};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};

const FILE: &str = "preferences.json";
const LIMIT: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hours {
    #[default]
    System,
    Twelve,
    TwentyFour,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Projects {
    #[default]
    Oldest,
    Newest,
    Recent,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Calls {
    #[default]
    All,
    Failed,
    None,
    Zen,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Leave {
    #[default]
    Direct,
    Twice,
}

/// Every value here changes what the app does. Defaults are T3 Code's, except
/// where that would start something on its own.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent switch in Settings"
)]
pub struct Prefs {
    pub notify: bool,
    pub notify_needed: bool,
    pub notify_models: bool,
    pub notify_resets: bool,
    pub projects: Projects,
    pub leave: Leave,
    pub hours: Hours,
    pub contrast: u16,
    pub glass: u16,
    /// How round corners are, in percent of the theme's own.
    pub corners: u16,
    /// The corner of a thread's row in the sidebar, in points.
    pub row_corner: u16,
    pub wide: bool,
    pub effort_bars: bool,
    pub panel_ms: u16,
    /// The whole window's size in percent, as a browser's page zoom.
    pub zoom: u16,
    pub interface_size: u16,
    pub interface_font: Option<String>,
    pub prompt_size: u16,
    pub prompt_font: Option<String>,
    pub code_size: u16,
    pub code_font: Option<String>,
    pub wrap: bool,
    pub send_multiline: bool,
    pub open_at_last: bool,
    pub calls: Calls,
    pub hide_whitespace: bool,
    pub check_updates: bool,
    pub keep_awake: bool,
    /// Where pairing codes point, instead of this computer's `.local` name.
    pub address: Option<String>,
    pub fallback: Option<String>,
}

/// How long a panel takes to open, in milliseconds.
pub const PANEL_MS: u16 = 200;
const FADE_MS: u16 = 125;
/// T3 Code's sidebar rows.
pub const ROW_CORNER: u16 = 6;

impl Default for Prefs {
    fn default() -> Self {
        Self {
            notify: false,
            notify_needed: false,
            notify_models: true,
            notify_resets: true,
            projects: Projects::Oldest,
            leave: Leave::Direct,
            hours: Hours::System,
            contrast: 100,
            glass: 80,
            corners: 100,
            row_corner: ROW_CORNER,
            wide: false,
            effort_bars: false,
            panel_ms: PANEL_MS,
            zoom: 95,
            interface_size: 16,
            interface_font: None,
            prompt_size: 14,
            prompt_font: None,
            code_size: 13,
            code_font: None,
            wrap: true,
            send_multiline: false,
            open_at_last: false,
            calls: Calls::All,
            hide_whitespace: true,
            check_updates: true,
            keep_awake: false,
            address: None,
            fallback: None,
        }
    }
}

/// A range setting: its limits and how far one step goes.
#[derive(Clone, Copy)]
pub struct Range {
    pub low: u16,
    pub high: u16,
    pub step: u16,
}

pub const CONTRAST: Range = Range {
    low: 50,
    high: 200,
    step: 5,
};
pub const GLASS: Range = Range {
    low: 40,
    high: 100,
    step: 5,
};
pub const CORNERS: Range = Range {
    low: 0,
    high: 200,
    step: 10,
};
pub const ROW_CORNERS: Range = Range {
    low: 0,
    high: 16,
    step: 1,
};
pub const PANELS: Range = Range {
    low: 0,
    high: 400,
    step: 25,
};
pub const ZOOM: Range = Range {
    low: 50,
    high: 200,
    step: 5,
};
pub const TEXT: Range = Range {
    low: 12,
    high: 20,
    step: 1,
};
pub const CODE_TEXT: Range = Range {
    low: 10,
    high: 18,
    step: 1,
};

impl Range {
    /// The closest value a slider can stop at.
    pub fn fit(self, value: u16) -> u16 {
        let step = self.step.max(1);
        let from = value.clamp(self.low, self.high).saturating_sub(self.low);
        let half = step / 2;
        let steps = from.saturating_add(half).checked_div(step).unwrap_or(0);
        self.low
            .saturating_add(steps.saturating_mul(step))
            .min(self.high)
    }
}

impl Prefs {
    fn bounded(mut self) -> Self {
        self.contrast = CONTRAST.fit(self.contrast);
        self.glass = GLASS.fit(self.glass);
        self.corners = CORNERS.fit(self.corners);
        self.row_corner = ROW_CORNERS.fit(self.row_corner);
        self.panel_ms = PANELS.fit(self.panel_ms);
        self.zoom = ZOOM.fit(self.zoom);
        self.interface_size = TEXT.fit(self.interface_size);
        self.prompt_size = TEXT.fit(self.prompt_size);
        self.code_size = CODE_TEXT.fit(self.code_size);
        for font in [
            &mut self.interface_font,
            &mut self.prompt_font,
            &mut self.code_font,
        ] {
            if font.as_ref().is_some_and(|f| !named(f)) {
                *font = None;
            }
        }
        self
    }

    /// How much larger than the stock 16 points the interface is set.
    pub fn enlarged(&self) -> f32 {
        f32::from(self.interface_size) / 16.
    }

    /// How large the window draws its points: the interface's size at the chosen zoom.
    pub fn scale(&self) -> f32 {
        self.enlarged() * f32::from(self.zoom) / 100.
    }

    pub fn apply(&self, c: &mut Colors) {
        let amount = (f32::from(self.contrast) - 100.) / 200.;
        let target = if amount < 0. { c.background } else { c.text };
        let amount = amount.abs();
        c.line = c.line.mix(target, amount);
        c.muted = c.muted.mix(target, amount);
        c.curve = f32::from(self.corners) / 100.;
        if self.glass != 80 {
            c.glass = c.surface.alpha(f32::from(self.glass) / 100.);
        }
    }
}

/// A family name that can go into a font list without changing its meaning.
fn named(font: &str) -> bool {
    !font.is_empty()
        && font.len() <= 128
        && !font.contains([',', '"', '\'', '\\'])
        && !font.chars().any(char::is_control)
}

/// The preferences and what is needed to keep the file and windows in step.
#[derive(Default)]
pub struct Options {
    pub now: Prefs,
    path: Option<PathBuf>,
    seen: Option<std::time::SystemTime>,
    /// The preferences as they were when a slider was picked up.
    before: Option<Box<Prefs>>,
    /// What the slider in hand points at.
    trying: Option<Box<Prefs>>,
    /// The open select, by its key.
    pub open: Option<&'static str>,
    /// Fonts installed here, read once from the system.
    pub fonts: Vec<String>,
}

fn read(path: &Path) -> anyhow::Result<Option<Prefs>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut raw = String::new();
    file.take(LIMIT).read_to_string(&mut raw)?;
    Ok(Some(serde_json::from_str::<Prefs>(&raw)?.bounded()))
}

/// Replace a small private file in one step.
pub fn replace(path: &Path, body: &[u8]) -> anyhow::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(body)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

fn changed(path: &Path) -> Option<std::time::SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}

impl Options {
    /// Read the file. `old` carries the choices an earlier version kept per window.
    pub fn load(&mut self, folder: &Path, old: Prefs) -> anyhow::Result<()> {
        let path = folder.join(FILE);
        self.seen = changed(&path);
        self.path = Some(path.clone());
        self.now = read(&path)?.unwrap_or(old);
        // The speed panels used to have by default, before they moved.
        if self.now.panel_ms == FADE_MS {
            self.now.panel_ms = PANEL_MS;
        }
        Ok(())
    }

    /// Take a change another window saved. Says whether anything differs.
    fn reload(&mut self) -> bool {
        let Some(path) = self.path.clone().filter(|_| self.before.is_none()) else {
            return false;
        };
        let seen = changed(&path);
        if seen == self.seen {
            return false;
        }
        self.seen = seen;
        match read(&path) {
            Ok(Some(next)) if next != self.now => {
                self.now = next;
                true
            }
            _ => false,
        }
    }

    /// What the controls show: a slider in hand is ahead of the window.
    pub fn shown(&self) -> &Prefs {
        self.trying.as_deref().unwrap_or(&self.now)
    }

    /// Follows a slider. The window keeps its size until the slider is let
    /// go of, because resizing would move the slider under the pointer.
    fn follow(&mut self, next: Prefs) {
        let next = next.bounded();
        let before = self
            .before
            .get_or_insert_with(|| Box::new(self.now.clone()));
        self.now = Prefs {
            zoom: before.zoom,
            interface_size: before.interface_size,
            ..next.clone()
        };
        self.trying = Some(Box::new(next));
    }

    /// Puts things back when a drag was called off.
    fn put_back(&mut self) {
        self.trying = None;
        if let Some(before) = self.before.take() {
            self.now = *before;
        }
    }

    fn save(&mut self, next: Prefs) -> anyhow::Result<()> {
        let next = next.bounded();
        if let Some(path) = &self.path {
            replace(path, &serde_json::to_vec_pretty(&next)?)?;
            self.seen = changed(path);
        }
        self.now = next;
        Ok(())
    }
}

#[derive(Clone)]
pub enum Input {
    Set(Box<Prefs>),
    /// Show a slider's value while it is dragged, without saving it.
    Try(Box<Prefs>),
    /// The drag was called off.
    Rest,
    Open(Option<&'static str>),
    /// Show the folder this workspace is kept in.
    Reveal,
}

/// An action that saves `change` applied to the current preferences.
pub fn set(now: &Prefs, change: impl FnOnce(&mut Prefs)) -> Action {
    let mut next = now.clone();
    change(&mut next);
    Action::Option(Input::Set(Box::new(next)))
}

impl Studio {
    pub fn load_options(&mut self) {
        let old = self.display.look.previous();
        let Some(folder) = self.store.as_ref().map(|s| s.directory().to_owned()) else {
            return;
        };
        if let Err(error) = self.options.load(&folder, old) {
            self.note = Some(format!("Could not read preferences. {error}"));
        }
        if let Err(error) = self.keys.load(&folder) {
            self.note = Some(format!("Could not read keybindings.json. {error}"));
        }
        self.recolor();
    }

    pub fn option_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Set(next) => {
                self.options.open = None;
                self.options.put_back();
                let fonts = |p: &Prefs| {
                    (
                        p.interface_font.clone(),
                        p.prompt_font.clone(),
                        p.code_font.clone(),
                    )
                };
                let before = fonts(&self.options.now);
                if let Err(error) = self.options.save(*next) {
                    self.note = Some(format!("Could not save preferences. {error}"));
                }
                self.recolor();
                if before != fonts(&self.options.now) {
                    self.dressed.clear();
                    self.dress(tx);
                }
            }
            Input::Try(next) => {
                self.options.follow(*next);
                self.recolor();
            }
            Input::Rest => {
                self.options.put_back();
                self.recolor();
            }
            Input::Reveal => {
                let folder = self.store.as_ref().map(|s| s.directory().to_owned());
                if let Some(folder) = folder
                    && let Err(error) = tx.open_path(&folder)
                {
                    self.note = Some(format!("Could not open {}. {error}", folder.display()));
                }
            }
            Input::Open(menu) => {
                self.options.open = menu;
                if menu.is_some_and(|m| m.ends_with("-font")) {
                    self.options.read_fonts();
                }
            }
        }
    }

    /// Another window of this workspace may have changed a preference.
    pub fn reread_options(&mut self) {
        if self.options.reload() {
            self.dressed.clear();
        }
    }

    pub fn recolor(&mut self) {
        self.data.colors = Colors::current(&self.data.settings.theme);
        self.options.now.apply(&mut self.data.colors);
        self.extend.dress(&mut self.data.colors);
        crate::clock::choose(self.options.now.hours);
    }

    pub fn animate_panel(&self, panel: El) -> El {
        self.paced(panel, Transition::opacity())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omarchycode::mcp::{Kind, PREFS};

    /// Agents change these by name in the same file, so both lists are one.
    #[test]
    fn agents_know_every_preference_with_its_default_and_range() -> anyhow::Result<()> {
        let mine = serde_json::to_value(Prefs::default())?;
        let mine = mine.as_object().ok_or_else(|| anyhow::anyhow!("no map"))?;
        let theirs = PREFS.iter().filter(|p| p.name != "theme");
        let mut seen = 0_usize;
        for pref in theirs {
            let value: serde_json::Value = serde_json::from_str(pref.default)?;
            assert_eq!(mine.get(pref.name), Some(&value), "{}", pref.name);
            seen = seen.saturating_add(1);
            if let Kind::Choice(all) = pref.kind {
                for word in all {
                    let mut other = mine.clone();
                    other.insert(pref.name.into(), (*word).into());
                    serde_json::from_value::<Prefs>(other.into())?;
                }
            }
        }
        assert_eq!(seen, mine.len());
        for (name, range) in [
            ("contrast", CONTRAST),
            ("glass", GLASS),
            ("corners", CORNERS),
            ("row_corner", ROW_CORNERS),
            ("panel_ms", PANELS),
            ("zoom", ZOOM),
            ("interface_size", TEXT),
            ("prompt_size", TEXT),
            ("code_size", CODE_TEXT),
        ] {
            let kind = PREFS.iter().find(|p| p.name == name).map(|p| p.kind);
            let Some(Kind::Range(low, high, step)) = kind else {
                anyhow::bail!("{name} is not a range");
            };
            let mine = (range.low, range.high, range.step);
            assert_eq!((low, high, step), mine, "{name}");
        }
        Ok(())
    }

    #[test]
    fn saved_preferences_return_and_unknown_fields_and_bad_values_are_harmless()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut first = Options::default();
        first.load(dir.path(), Prefs::default())?;
        first.save(Prefs {
            contrast: 143,
            code_font: Some("Bad, \"font".into()),
            wrap: false,
            ..Prefs::default()
        })?;
        let mut second = Options::default();
        second.load(dir.path(), Prefs::default())?;
        assert_eq!(second.now.contrast, 145);
        assert_eq!(second.now.code_font, None);
        assert!(!second.now.wrap && second.now.check_updates);
        std::fs::write(
            dir.path().join(FILE),
            r#"{"later":1,"glass":9000,"calls":"zen","zoom":3}"#,
        )?;
        second.load(dir.path(), Prefs::default())?;
        assert_eq!((second.now.glass, second.now.calls), (100, Calls::Zen));
        assert_eq!((second.now.zoom, second.now.interface_size), (50, 16));
        Ok(())
    }

    #[test]
    fn zoom_scales_everything_and_the_interface_size_only_the_interface() {
        let base = Prefs::default();
        assert!((base.scale() - 0.95).abs() < 1e-6 && (base.enlarged() - 1.).abs() < 1e-6);
        let large = Prefs {
            zoom: 100,
            interface_size: 20,
            ..Prefs::default()
        };
        assert!((large.scale() - 1.25).abs() < 1e-6);
        assert!((large.enlarged() - large.scale()).abs() < 1e-6);
    }

    #[test]
    fn a_damaged_file_is_reported_and_left_alone() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join(FILE), "{")?;
        let mut options = Options::default();
        assert!(options.load(dir.path(), Prefs::default()).is_err());
        assert_eq!(std::fs::read(dir.path().join(FILE))?, b"{");
        Ok(())
    }

    #[test]
    fn contrast_moves_lines_toward_the_text_or_the_canvas() {
        let base = Colors::current("dark");
        let look = |contrast| {
            let mut c = base;
            Prefs {
                contrast,
                ..Prefs::default()
            }
            .apply(&mut c);
            c.line.luminance()
        };
        assert!(look(50) < look(100) && look(100) < look(200));
        assert!((look(100) - base.line.luminance()).abs() < f32::EPSILON);
    }
}
