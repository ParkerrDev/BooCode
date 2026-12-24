//! A thin line that shows how much of something is used.
use super::{Area, Canvas, Ink, Look};

/// Whole columns or percent of a share from 0 to 1. A little is never
/// nothing, and nearly all is never all.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is held between 0 and `of` first"
)]
fn part(used: f32, of: u16) -> u16 {
    if !used.is_finite() || used <= 0.0 || of == 0 {
        return 0;
    }
    if used >= 1.0 {
        return of;
    }
    let most = of.saturating_sub(1).max(1);
    let near = (used * f32::from(of)).round().clamp(0.0, f32::from(of)) as u16;
    near.clamp(1, most)
}

pub fn percent(used: f32) -> String {
    format!("{}%", part(used, 100))
}

/// An empty one is only a faint line.
pub fn bar(canvas: &mut Canvas, area: Area, used: f32, look: &Look) {
    let (full, rest) = area.line(0).left(part(used, area.w));
    let line = |area: Area| "━".repeat(usize::from(area.w));
    canvas.put(full, &line(full), Ink::new(look.level(used)));
    canvas.put(rest, &line(rest), Ink::new(look.line));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_honest_at_its_ends() {
        let shares = [0.0, 0.001, 0.41, 0.999, 1.0, 7.0, f32::NAN, -1.0];
        let shown: Vec<u16> = shares.iter().map(|s| part(*s, 100)).collect();
        assert_eq!(shown, [0, 1, 41, 99, 100, 100, 0, 0]);
    }
}
