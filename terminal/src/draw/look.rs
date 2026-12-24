//! Colors from the person's theme. Parts name a meaning, never a number.
use omarchycode::Palette;

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub ground: u32,
    pub rail: u32,
    /// Under a selected row or a message of the person.
    pub raised: u32,
    pub line: u32,
    pub text: u32,
    pub muted: u32,
    pub faint: u32,
    pub accent: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub code: u32,
}

/// One color over another; `share` is out of 100.
fn mix(over: u32, under: u32, share: u32) -> u32 {
    let rest = 100_u32.saturating_sub(share);
    let mut out = [0; 4];
    let pairs = over.to_be_bytes().into_iter().zip(under.to_be_bytes());
    for (part, (top, low)) in out.iter_mut().zip(pairs).skip(1) {
        let sum = u32::from(top)
            .saturating_mul(share)
            .saturating_add(u32::from(low).saturating_mul(rest));
        *part = u8::try_from(sum / 100).unwrap_or(u8::MAX);
    }
    u32::from_be_bytes(out)
}

fn light(color: u32) -> bool {
    let [_, r, g, b] = color.to_be_bytes();
    u32::from(r)
        .saturating_add(u32::from(g))
        .saturating_add(u32::from(b))
        > 384
}

impl Look {
    pub fn new(p: Palette) -> Self {
        let pick = |night, day| if light(p.background) { day } else { night };
        Self {
            ground: p.background,
            rail: p.rail,
            raised: mix(p.text, p.background, 9),
            line: mix(p.text, p.background, 22),
            text: p.text,
            muted: p.muted,
            faint: mix(p.muted, p.background, 60),
            accent: p.accent,
            good: pick(0x009e_ce6a, 0x0000_8a5a),
            warn: pick(0x00e0_af68, 0x00bb_4d00),
            bad: p.error,
            code: pick(0x007d_cfff, 0x0000_7197),
        }
    }
}

impl Look {
    /// The color a project keeps everywhere, the same as in the desktop app.
    pub fn hue(&self, name: &str) -> u32 {
        let hash = name
            .bytes()
            .take(128)
            .fold(0_u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
        let ink = match hash % 9 {
            0 => 0x0056_c8ab,
            1 => 0x00a7_95f7,
            2 => 0x0070_b2fb,
            3 => 0x00f0_ac75,
            4 => 0x00e4_8bad,
            5 => 0x0088_c576,
            6 => 0x00e2_c55c,
            7 => 0x00ee_7f74,
            _ => 0x004f_c3dc,
        };
        // The desktop mixes in linear light, which comes to this.
        if light(self.ground) {
            mix(ink, 0, 60)
        } else {
            ink
        }
    }

    /// How full something is: only what is nearly used up warns.
    pub fn level(&self, used: f32) -> u32 {
        if used >= 0.95 {
            self.bad
        } else if used >= 0.8 {
            self.warn
        } else {
            self.good
        }
    }

    /// This color, closer to the ground.
    pub fn soft(&self, color: u32, share: u32) -> u32 {
        mix(color, self.ground, share.min(100))
    }
}

/// The small mark of something that runs.
pub fn spinner(beat: usize) -> &'static str {
    const FRAMES: [&str; 8] = ["⠋", "⠙", "⠸", "⠴", "⠦", "⠇", "⠏", "⠛"];
    let at = beat.checked_rem(FRAMES.len()).unwrap_or_default();
    FRAMES.get(at).copied().unwrap_or("⠋")
}
