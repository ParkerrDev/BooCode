use crate::{Studio, controls::TITLE, theme::Colors};
use rune::{ChromeInsets, Cx, El, el, row, text};

pub const HEIGHT: f32 = 52.;

pub fn titlebar() -> rune::Titlebar {
    rune::Titlebar::new(HEIGHT)
        .traffic_lights(16., HEIGHT / 2. - 7.)
        .own_frame(cfg!(target_os = "linux"))
}

#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub leading: f32,
    pub trailing: f32,
    pub top: f32,
    pub custom: bool,
    windowed: bool,
}

impl Frame {
    pub fn read(cx: &Cx<Studio>) -> Self {
        let ChromeInsets {
            leading,
            trailing,
            height,
            top,
            ..
        } = cx.chrome_insets();
        let custom = height > 0. || cfg!(target_os = "macos");
        let windowed = custom && !cx.is_full_screen();
        Self {
            leading: if windowed { leading } else { 0. },
            trailing: if windowed { trailing } else { 0. },
            top,
            custom,
            windowed,
        }
    }

    pub fn band(self, band: El) -> El {
        if self.custom {
            band.window_drag()
        } else {
            band
        }
    }

    pub fn page_bar(self, c: Colors) -> El {
        let inset = self.leading.max(self.trailing);
        row()
            .key("page-bar")
            .h(HEIGHT)
            .px(inset)
            .center()
            .window_drag()
            .child(text("P3 Code").font(TITLE).color(c.muted))
    }

    pub fn finish(self, view: El, c: Colors) -> El {
        if !self.windowed {
            return view;
        }
        let edge = el()
            .key("window-edge")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .radius(12.)
            .border(1., c.text.alpha(0.16));
        view.child(edge)
    }
}
