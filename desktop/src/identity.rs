use crate::{Studio, controls::Icon, theme::Colors};
use rune::{El, icon};
use std::path::Path;

#[path = "../../assets/marks.rs"]
mod marks;

impl Studio {
    pub fn provider_mark(&self, name: &str, size: f32) -> El {
        let command = self
            .data
            .profiles
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| Path::new(&p.command).file_name()?.to_str());
        let c = self.data.colors;
        let command = match command.unwrap_or(name) {
            "tasto" | "omarchycode" | "pbraincode" if name == "ChatGPT" => "codex",
            "bs" | "brainshell" | "pbrainshell" => return Icon::Terminal.draw(size, c.text),
            other => other,
        };
        marks::logo(command, c.dark()).map_or_else(
            || monogram(name, size, c),
            |symbol| icon(symbol, size).color(c.text),
        )
    }
}

pub fn monogram(name: &str, size: f32, c: Colors) -> El {
    marks::monogram(name, size, c.dark())
}

/// The color a project's name has everywhere.
pub fn tone(name: &str, c: Colors) -> rune::Color {
    marks::readable(marks::hue(name), c.dark())
}
