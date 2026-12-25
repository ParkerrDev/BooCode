//! The first page: scan a code once, or wait for the computer from last time.
use super::{Room, Style, apple::Item, logo};
use crate::{Invite, State, net::Gateway};
use rune::{
    Align, Color, El, LineCap, Shape, ShapeGradient as Gradient, canvas, col, el, row, text,
};

const SKY: f32 = 230.;

/// Points of an ellipse around the mark, turned a little.
fn orbit(center: f32, (rx, ry): (f32, f32), turn: f32) -> Vec<[f32; 2]> {
    let (sin, cos) = turn.sin_cos();
    (0..=96_u8)
        .map(|step| {
            let (y, x) = (f32::from(step) * std::f32::consts::TAU / 96.).sin_cos();
            let (x, y) = (x * rx, y * ry);
            [
                x.mul_add(cos, -(y * sin)) + center,
                x.mul_add(sin, y * cos) + 92.,
            ]
        })
        .collect()
}

/// The planet's edge: a wide arc from side to side.
fn horizon(center: f32) -> Vec<[f32; 2]> {
    (0..=60_u8)
        .map(|step| {
            let off = f32::from(step) / 30. - 1.;
            [off.mul_add(center, center), off.mul_add(off * 62., 142.)]
        })
        .collect()
}

/// Small stars around the mark: where from its middle, and how big.
const STARS: [(f32, f32, f32); 11] = [
    (-111., 60., 3.2),
    (61., 62., 3.6),
    (123., 54., 2.),
    (-73., 108., 2.2),
    (-45., 140., 3.),
    (89., 122., 2.6),
    (105., 152., 1.8),
    (-131., 128., 1.),
    (31., 40., 1.),
    (139., 96., 1.),
    (-39., 46., 1.),
];

impl Style<'_> {
    /// The mark over a blue horizon, with orbits and a few stars.
    fn sky(&self, width: f32) -> El {
        let blue = if self.dark {
            Color::srgb(0x005b_8bff)
        } else {
            self.blue
        };
        let center = width / 2.;
        let edge = horizon(center);
        let mut ground = edge.clone();
        ground.extend([[width, SKY], [0., SKY]]);
        let glow = Gradient::linear(
            [center, 142.],
            [center, 206.],
            [
                (0., blue.alpha(0.42)),
                (0.5, blue.alpha(0.12)),
                (1., blue.alpha(0.)),
            ],
        );
        let faint = blue.alpha(0.22);
        let mut sky = Shape::new()
            .fill_gradient(ground, glow)
            .stroke(orbit(center, (168., 44.), 0.16), 0.8, faint)
            .stroke(orbit(center, (150., 40.), -0.2), 0.8, faint)
            .stroke(orbit(center, (118., 34.), -0.34), 1.2, blue.alpha(0.7));
        // The planet's edge fades out to both sides.
        for pair in edge.windows(2) {
            let [a, b] = pair else { continue };
            let off = (f32::midpoint(a[0], b[0]) - center) / center;
            let light = off.mul_add(-off, 1.).clamp(0., 1.);
            sky = sky
                .line(*a, *b, 5., LineCap::Butt, blue.alpha(light * 0.16))
                .line(*a, *b, 2., LineCap::Butt, blue.alpha(light));
        }
        for (x, y, r) in STARS {
            sky = sky.rounded_rect([center + x - r, y - r, r * 2., r * 2.], r, blue);
        }
        el().w(width)
            .h(SKY)
            .child(canvas(sky).w(width).h(SKY))
            .child(logo::brand(92., None).pin(Some(center - 46.), Some(40.), None, None))
    }

    pub fn welcome(&self, s: &State, room: Room) -> El {
        let (title, line) = Self::greeting(s);
        let title = text(title)
            .font(self.font(30., 700.))
            .color(self.text)
            .align(Align::Center)
            .wrap();
        let line = text(line)
            .font(self.font(16., 400.))
            .color(self.muted)
            .max_w(270.)
            .align(Align::Center)
            .wrap();
        let mut page = col()
            .w_full()
            .h_full()
            .pt(room.top)
            .pb(room.bottom + 12.)
            .items_center()
            .child(el().grow(1.))
            .child(self.sky(room.width))
            .child(title.pt(26.))
            .child(line.pt(10.))
            .child(el().h(28.));
        if !s.error.is_empty() {
            page = page.child(col().w_full().px(20.).pb(14.).child(self.trouble(&s.error)));
        }
        page.child(self.choices(s)).child(el().grow(1.4))
    }

    fn greeting(s: &State) -> (String, String) {
        match (&s.invitation, &s.gateway) {
            (Some(Invite::Home(home)), _) => (
                format!("Connect to {}?", home.name),
                "This phone will open its threads and run agents there.".into(),
            ),
            (Some(Invite::Once(link)), _) => (
                "Connect once?".into(),
                format!("{} access through {}", link.scope.name(), link.local),
            ),
            (None, _) if s.aside.joining.is_some() => {
                let name = s.aside.joining.as_deref().unwrap_or_default();
                (format!("Connecting to {name}"), String::new())
            }
            (None, Some(Gateway::Fleet(fleet))) => match fleet.members.as_slice() {
                [one] if s.busy => (format!("Connecting to {}", one.home.name), String::new()),
                _ if s.busy => ("Connecting".into(), String::new()),
                [one] => (
                    format!("{} is not answering", one.home.name),
                    "Is it on? Away from home, both need Tailscale.".into(),
                ),
                _ => (
                    "Your computers are not answering".into(),
                    "Is one on? Away from home, all need Tailscale.".into(),
                ),
            },
            (None, Some(_)) => ("Could not connect".into(), "Check the computer.".into()),
            (None, None) if s.busy => ("BooCode".into(), "Opening…".into()),
            (None, None) => (
                "Welcome to BooCode".into(),
                "Open BooCode on your computer, choose Connect a phone, and scan the code.".into(),
            ),
        }
    }

    fn choices(&self, s: &State) -> El {
        let mut list = col().w_full().px(20.).gap(14.).items_center();
        if s.busy {
            return list.child(self.pulse(10., self.blue)).h(114.);
        }
        let quiet = |key: &str, name: &str, action: fn(&mut State, &mut rune::Tx)| {
            if self.native.is_some() {
                let item = Item::new(key, name, action).titled().with("style", "plain");
                return self.single(&format!("wide/{key}"), 44., item);
            }
            let words = self.words(name, 15., 400.).color(self.muted);
            let line = el().w_full().h(1.).fill(self.muted.alpha(0.6));
            self.press(key, name, action)
                .px(12.)
                .py(8.)
                .child(col().child(words).child(line))
        };
        if s.invitation.is_some() {
            return list
                .child(self.wide("pair", "Connect", true, |s, _| s.connect()))
                .child(quiet("cancel-pair", "Cancel", |s, _| s.invitation = None));
        }
        if s.paired() {
            let forget = if s.fleet().is_some_and(|f| f.members.len() > 1) {
                "Forget all computers"
            } else {
                "Forget this computer"
            };
            return list
                .child(self.wide("retry-workspace", "Try again", true, |s, _| s.connect()))
                .child(
                    row()
                        .gap(14.)
                        .child(quiet("scan-qr", "Scan a code", State::open_camera))
                        .child(quiet("disconnect", forget, |s, _| s.disconnect())),
                );
        }
        list = list.child(self.wide("scan-qr", "Scan code", true, State::open_camera));
        list.child(quiet("paste-code", "Paste a code instead", |_, tx| {
            State::paste_code(tx);
        }))
    }
}
