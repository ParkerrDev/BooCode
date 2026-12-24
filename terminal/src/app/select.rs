//! Text chosen with the mouse, inside the part where the button went down.
use crate::draw::{Area, Canvas, Look};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The part it stays in.
    pub room: Area,
    pub from: (u16, u16),
    pub to: (u16, u16),
}

impl Selection {
    pub fn new(room: Area, from: (u16, u16)) -> Self {
        Self {
            room,
            from,
            to: from,
        }
    }

    pub fn drag(&mut self, (x, y): (u16, u16)) {
        let clamp = |at: u16, from: u16, end: u16| at.clamp(from, end.saturating_sub(1).max(from));
        self.to = (
            clamp(x, self.room.x, self.room.right()),
            clamp(y, self.room.y, self.room.bottom()),
        );
    }

    /// The chosen part of each line.
    fn lines(&self) -> impl Iterator<Item = Area> {
        let order = |(x, y): (u16, u16)| (y, x);
        let (from, to) = if order(self.from) <= order(self.to) {
            (self.from, self.to)
        } else {
            (self.to, self.from)
        };
        let room = self.room;
        (from.1..=to.1).map(move |y| {
            let left = if y == from.1 { from.0 } else { room.x };
            let right = if y == to.1 {
                to.0.saturating_add(1)
            } else {
                room.right()
            };
            Area::new(left, y, right.saturating_sub(left), 1)
        })
    }

    pub fn draw(&self, canvas: &mut Canvas, look: &Look) {
        for line in self.lines() {
            canvas.tint(line, look.line);
        }
    }

    /// The words under it, without the room at the end of a line.
    pub fn text(&self, canvas: &Canvas) -> String {
        let mut out: Vec<String> = Vec::new();
        for area in self.lines() {
            let mut line = String::new();
            let row = canvas.rows().nth(usize::from(area.y)).unwrap_or_default();
            let cells = row.iter().skip(usize::from(area.x));
            for cell in cells.take(usize::from(area.w)) {
                cell.words(&mut line);
            }
            out.push(line.trim_end().to_owned());
        }
        // The same margin on every line is not part of the words.
        let margin = out
            .iter()
            .skip(1)
            .filter(|l| !l.is_empty())
            .map(|l| l.len().saturating_sub(l.trim_start_matches(' ').len()))
            .min()
            .unwrap_or_default();
        for line in out.iter_mut().skip(1) {
            line.drain(..margin.min(line.len()));
        }
        out.join("\n").trim_matches('\n').trim_start().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Ink;

    #[test]
    fn dragged_text_stays_in_its_part_and_loses_the_margin() {
        let mut canvas = Canvas::new(30, 4, 0xff_ffff, 0);
        let room = Area::new(10, 0, 20, 4);
        for (at, words) in ["first line", "second 日本", "third"]
            .into_iter()
            .enumerate()
        {
            let line = room.line(u16::try_from(at).unwrap_or_default());
            canvas.put(line.left(2).1, words, Ink::new(1));
            canvas.put(Area::new(0, line.y, 9, 1), "list", Ink::new(1));
        }
        let mut chosen = Selection::new(room, (18, 0));
        chosen.drag((0, 9));
        assert_eq!(chosen.to, (10, 3));
        chosen.drag((16, 2));
        assert_eq!(chosen.text(&canvas), "line\nsecond 日本\nthird");
        // The other way round it is the same.
        let mut back = Selection::new(room, (16, 2));
        back.drag((18, 0));
        assert_eq!(back.text(&canvas), chosen.text(&canvas));
    }
}
