use super::{Input, Rate};
use crate::{
    Action, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, named, small, tool},
    settings::switch,
};
use rune::{El, col, el, row, text};

fn act(input: Input) -> Action {
    Action::Speech(input)
}

impl Studio {
    pub fn speech_button(&self, n: u8, message: &omarchycode::Message) -> El {
        let id = message.id;
        let active = self.speech.current.as_ref().filter(|p| {
            p.origin
                .is_some_and(|o| o.message == id && o.version == message.version)
        });
        let (label, icon) = match active {
            None => ("Read aloud", Icon::Speaker),
            Some(p) if p.paused => ("Resume reading", Icon::Play),
            Some(p) if p.loading => ("Cancel reading", Icon::X),
            Some(_) => ("Stop reading", Icon::Stop),
        };
        tool(
            format!("listen-{id}"),
            label,
            icon,
            self.data.colors,
            act(Input::Reply(n, id, message.version)),
        )
    }

    pub fn with_player(&self, card: El, compact: bool) -> El {
        let Some(p) = &self.speech.current else {
            return card;
        };
        let c = self.data.colors;
        let (label, icon) = if p.paused {
            ("Resume reading", Icon::Play)
        } else {
            ("Pause reading", Icon::Pause)
        };
        let state = if p.paused {
            "Paused"
        } else if p.loading {
            "Preparing voice…"
        } else if p.origin.is_none() {
            "Voice preview"
        } else {
            "Reading aloud"
        };

        let mut bar = row()
            .key("read-aloud")
            .role("toolbar")
            .label("Read aloud")
            .w_full()
            .min_w(0.)
            .center_y()
            .gap(2.)
            .h(36.)
            .child(small("read-pause", label, icon, c, act(Input::Pause)));
        if !compact {
            bar = bar.child(
                text(state)
                    .font(LABEL)
                    .color(c.text)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        }
        if p.origin.is_some() {
            bar = bar.child(small(
                "read-jump",
                "Return to passage",
                Icon::Up,
                c,
                act(Input::Jump),
            ));
        }
        bar = bar.child(el().grow(1.));
        self.player_actions(card, bar, p)
    }
    fn player_actions(&self, card: El, mut bar: El, p: &super::Playback) -> El {
        let c = self.data.colors;
        let rate = self.speech.prefs.rate;
        if p.parts.len() > 1 {
            bar = bar
                .child(
                    small(
                        "read-back",
                        "Previous passage",
                        Icon::Back,
                        c,
                        act(Input::Move(false)),
                    )
                    .disabled(p.at == 0),
                )
                .child(
                    text(format!("{} / {}", p.at.saturating_add(1), p.parts.len()))
                        .font(CAPTION)
                        .color(c.muted)
                        .truncate()
                        .min_w(0.)
                        .shrink(),
                )
                .child(
                    small(
                        "read-forward",
                        "Next passage",
                        Icon::Forward,
                        c,
                        act(Input::Move(true)),
                    )
                    .disabled(p.at.saturating_add(1) >= p.parts.len()),
                );
        }
        card.child(
            bar.child(
                button(
                    "read-speed",
                    "Change reading speed",
                    c,
                    act(Input::Speed(rate.next())),
                )
                .help("Change reading speed")
                .w(62.)
                .center()
                .child(text(rate.label()).font(LABEL).color(c.text)),
            )
            .child(small(
                "read-stop",
                "Stop reading",
                Icon::Stop,
                c,
                act(Input::Stop),
            )),
        )
        .child(el().key("read-divider").w_full().h(1.).fill(c.line))
    }

    pub fn voice_settings(&self, mut body: El) -> El {
        let state = &self.speech;
        let prefs = &state.prefs;
        let c = self.data.colors;
        let mut top = row()
            .w_full()
            .center_y()
            .gap(6.)
            .child(text("Read aloud").font(TITLE).color(c.text).grow(1.))
            .child(
                small(
                    "voice-reload",
                    "Refresh voices",
                    Icon::Refresh,
                    c,
                    act(Input::Reload),
                )
                .disabled(state.discovery),
            );
        if state.voice().is_some() {
            top = top.child(named(
                "voice-sample",
                "Preview",
                Icon::Play,
                c,
                act(Input::Sample),
            ));
        }
        body = body.child(top).child(
            text("Listen to replies on this device. Select text in a reply to start there.")
                .color(c.muted)
                .font(LABEL)
                .wrap(),
        );
        if state.current.is_some() {
            body = self.with_player(body, false);
        }
        if let Some(error) = &state.error {
            body = body.child(text(error.clone()).font(LABEL).color(c.error).wrap());
        }
        body = body
            .child(self.voice_rates())
            .child(self.voice_toggle(
                "voice-code",
                "Skip code blocks",
                !prefs.include_code,
                Input::ToggleCode,
            ))
            .child(self.voice_toggle(
                "voice-background",
                "Keep reading when switching threads",
                !prefs.pause_away,
                Input::Background,
            ))
            .child(text("Voice").font(TITLE).color(c.text).pt(12.))
            .child(self.voice_choice(None, "Off", "Hide reading controls", !state.enabled()));
        self.voice_list(body)
    }

    fn voice_list(&self, mut body: El) -> El {
        let state = &self.speech;
        let prefs = &state.prefs;
        let c = self.data.colors;
        if state.discovery {
            body = body.child(text("Finding local voices…").font(LABEL).color(c.muted));
        } else if state.voices.is_empty() {
            let message = if cfg!(target_os = "macos") {
                "No voices found. Check Spoken Content in macOS and refresh."
            } else {
                "No voices found. Install eSpeak NG or a local Piper voice and refresh."
            };
            body = body.child(text(message).font(LABEL).color(c.muted).wrap());
        } else if state.enabled() && state.voice().is_none() {
            body = body.child(
                text("Saved voice unavailable. Pick a voice on this device.")
                    .font(LABEL)
                    .color(c.error)
                    .wrap(),
            );
        }
        for (n, voice) in state.voices.iter().enumerate().take(770) {
            body = body.child(self.voice_choice(
                Some(n),
                &voice.label,
                &voice.detail,
                prefs.voice.as_ref() == Some(&voice.id),
            ));
        }
        body
    }

    fn voice_rates(&self) -> El {
        let c = self.data.colors;
        let mut options = row()
            .flex_wrap()
            .center_y()
            .gap(5.)
            .child(text("Reading speed").font(LABEL).color(c.text).grow(1.));
        for rate in Rate::ALL {
            let on = rate == self.speech.prefs.rate;
            options = options.child(
                button(
                    format!("voice-rate-{}", rate.percent()),
                    rate.label(),
                    c,
                    act(Input::Speed(rate)),
                )
                .fill(if on { c.text.alpha(0.13) } else { c.rail })
                .child(
                    text(rate.label())
                        .font(LABEL)
                        .color(if on { c.text } else { c.muted }),
                ),
            );
        }
        options
    }

    fn voice_toggle(&self, key: &str, label: &str, on: bool, toggle: Input) -> El {
        let c = self.data.colors;
        button(
            key,
            format!("{label}, {}", if on { "on" } else { "off" }),
            c,
            act(toggle),
        )
        .w_full()
        .h(48.)
        .px(14.)
        .fill(c.rail)
        .child(
            text(label)
                .font(LABEL)
                .color(c.text)
                .min_w(0.)
                .shrink()
                .grow(1.)
                .wrap(),
        )
        .child(switch(c, on))
    }

    fn voice_choice(&self, n: Option<usize>, label: &str, detail: &str, on: bool) -> El {
        let c = self.data.colors;
        let key = n.map_or_else(|| "voice-off".to_owned(), |i| format!("voice-{i}"));
        let mut option = button(key, format!("{label}, {detail}"), c, act(Input::Voice(n)))
            .w_full()
            .px(14.)
            .h(60.)
            .gap(12.)
            .radius(c.soft(10.))
            .fill(if on { c.text.alpha(0.08) } else { c.rail })
            .child(
                if n.is_none() {
                    Icon::Mute
                } else {
                    Icon::Speaker
                }
                .draw(18., c.muted),
            )
            .child(
                col()
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .gap(3.)
                    .child(text(label).font(TITLE).color(c.text).truncate())
                    .child(text(detail).font(CAPTION).color(c.muted).truncate()),
            );
        if on {
            option = option.child(Icon::Check.draw(18., c.accent));
        }
        option
    }
}
