//! What reaches the terminal, for odd characters and small steps.
use super::{
    Area, Canvas, Ink, columns,
    paint::{Depth, difference, near},
};

fn canvas(w: u16) -> Canvas {
    Canvas::new(w, 1, 0x00ff_ffff, 0)
}

fn sent(new: &Canvas, old: Option<&Canvas>, depth: Depth) -> String {
    let bytes = difference(new, old, depth).unwrap_or_default();
    String::from_utf8(bytes).unwrap_or_default()
}

#[test]
fn joined_characters_stay_whole() {
    let mut c = canvas(12);
    let words = "e\u{301}👩‍💻🇯🇵日a";
    let end = c.put(c.area, words, Ink::new(1));
    assert_eq!(end, 8);
    assert_eq!(columns(words), 8);
    assert_eq!(c.text(), words);
}

#[test]
fn wide_characters_stop_at_an_edge() {
    let mut c = canvas(5);
    c.put(c.area, "日本語", Ink::new(1));
    assert_eq!(c.text(), "日本…");
    let mut c = canvas(4);
    c.put(c.area, "日本語", Ink::new(1));
    assert_eq!(c.text(), "日…");
    let mut c = canvas(3);
    c.put(Area::new(2, 0, 2, 1), "日", Ink::new(1));
    assert_eq!(c.text(), "");
}

#[test]
fn half_a_wide_character_goes_with_the_other() {
    for x in [1, 2] {
        let mut c = canvas(6);
        c.put(c.area, "a日b", Ink::new(1));
        c.put(Area::new(x, 0, 1, 1), "x", Ink::new(1));
        let expected = if x == 1 { "ax b" } else { "a xb" };
        assert_eq!(c.text(), expected);
        let mut c = canvas(6);
        c.put(c.area, "a日b", Ink::new(1));
        c.fill(Area::new(x, 0, 1, 1), 5);
        assert_eq!(c.text(), "a  b");
    }
}

#[test]
fn nothing_is_sent_for_the_same_frame() {
    let mut a = canvas(20);
    a.put(a.area, "hello 日本 👩‍💻", Ink::new(1));
    assert_eq!(sent(&a.clone(), Some(&a), Depth::Full), "");
}

#[test]
fn only_what_changed_is_sent() {
    let mut a = canvas(20);
    a.put(a.area, "hello", Ink::new(1));
    let mut b = canvas(20);
    b.put(b.area, "hallo", Ink::new(1));
    let out = sent(&b, Some(&a), Depth::Full);
    assert!(out.starts_with("\x1b[?2026h\x1b[?25l\x1b[1;2H"), "{out:?}");
    assert!(out.contains("ma\x1b[0m"), "{out:?}");
    assert!(!out.contains("llo"), "{out:?}");
}

#[test]
fn colors_follow_the_terminal() {
    assert_eq!(Depth::of("", "truecolor", "xterm"), Depth::Full);
    assert_eq!(Depth::of("", "", "xterm-256color"), Depth::Few);
    assert_eq!(Depth::of("1", "truecolor", "xterm"), Depth::None);
    assert_eq!(
        (near(0), near(0x00ff_ffff), near(0x0080_8080)),
        (16, 231, 244)
    );
    let mut c = canvas(2);
    c.put(c.area, "a", Ink::new(0x00ff_0000).bold());
    assert!(sent(&c, None, Depth::Full).contains("[0;1;38;2;255;0;0ma"));
    assert!(sent(&c, None, Depth::Few).contains("[0;1;38;5;196ma"));
    assert!(sent(&c, None, Depth::None).contains("[0;1ma"));
}

#[test]
fn a_raised_row_shows_with_few_colors() {
    let mut c = Canvas::new(2, 1, 0x00ff_ffff, 0x001a_1b26);
    c.put(c.area, "a", Ink::new(1).on(0x001c_1d28));
    let out = sent(&c, None, Depth::Few);
    let grounds = out.matches("48;5;").count();
    assert_eq!(grounds, 1, "{out:?}");
}

/// The terminal keeps its own background, clear or with a picture.
#[test]
fn the_page_leaves_the_ground_to_the_terminal() {
    let mut c = Canvas::new(8, 2, 0x00ff_ffff, 0x001a_1b26);
    c.put(c.area, "words", Ink::new(1));
    c.fill(Area::new(0, 1, 8, 1), 0x001a_1b26);
    for depth in [Depth::Full, Depth::Few] {
        let out = sent(&c, None, depth);
        assert!(!out.contains(";48;"), "{out:?}");
    }
    c.fill(Area::new(0, 1, 2, 1), 0x0030_3040);
    assert!(sent(&c, None, Depth::Full).contains(";48;2;48;48;64m"));
}

#[test]
fn links_are_closed_and_checked() {
    let mut c = canvas(6);
    c.put(c.area, "here", Ink::new(1));
    c.link(Area::new(0, 0, 4, 1), "https://example.com/a");
    let out = sent(&c, None, Depth::Full);
    assert!(
        out.contains("\x1b]8;;https://example.com/a\x1b\\") && out.contains("here\x1b]8;;\x1b\\"),
        "{out:?}"
    );
    let mut c = canvas(6);
    c.put(c.area, "here", Ink::new(1));
    c.link(c.area, "https://example.com/\x1b]0;x");
    c.link(c.area, "file:///etc/passwd");
    assert!(!sent(&c, None, Depth::Full).contains("]8;"));
}

#[test]
fn text_cannot_command_the_terminal() {
    let mut c = canvas(20);
    c.put(c.area, "a\x1b[2J\u{202e}b\r\n", Ink::new(1));
    assert_eq!(c.text(), "a[2Jb");
}

/// A terminal that knows wide characters and does not join any.
struct Terminal {
    cells: Vec<Vec<char>>,
    at: (usize, usize),
}

impl Terminal {
    fn set(&mut self, x: usize, c: char) {
        if let Some(cell) = self.cells.get_mut(self.at.1).and_then(|r| r.get_mut(x)) {
            *cell = c;
        }
    }

    fn get(&self, x: usize) -> char {
        let row = self.cells.get(self.at.1);
        row.and_then(|r| r.get(x)).copied().unwrap_or(' ')
    }

    fn print(&mut self, c: char) {
        let wide = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        let x = self.at.0;
        for x in x..x.saturating_add(wide) {
            // Half of a wide character takes the other half with it.
            if self.get(x) == '\0' {
                self.set(x.saturating_sub(1), ' ');
            }
            if self.get(x.saturating_add(1)) == '\0' {
                self.set(x.saturating_add(1), ' ');
            }
            self.set(x, if x == self.at.0 { c } else { '\0' });
        }
        self.at.0 = x.saturating_add(wide);
    }

    fn read(&mut self, text: &str) {
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let size = if rest.starts_with("\x1b]") {
                rest.find("\x1b\\")
                    .map_or(rest.len(), |at| at.saturating_add(2))
            } else if let Some(code) = rest.strip_prefix("\x1b[") {
                let end = code.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(0);
                if let Some((y, x)) = code.get(..end).and_then(|c| c.split_once(';'))
                    && code.get(end..).is_some_and(|c| c.starts_with('H'))
                {
                    let at = |n: &str| n.parse::<usize>().unwrap_or(1).saturating_sub(1);
                    self.at = (at(x), at(y));
                }
                end.saturating_add(3)
            } else {
                self.print(c);
                c.len_utf8()
            };
            rest = rest.get(size..).unwrap_or_default();
        }
    }
}

#[test]
fn many_small_steps_leave_the_same_screen_as_one_large_one() {
    const PARTS: [&str; 8] = ["a", "日", " ", "👩‍💻", "e\u{301}", "語x", "🇯🇵", "long words"];
    let (w, h) = (23_u16, 5_u16);
    let mut seed = 7_u32;
    let mut next = |most: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % most
    };
    let mut terminal = Terminal {
        cells: vec![vec![' '; usize::from(w)]; usize::from(h)],
        at: (0, 0),
    };
    let mut canvas = Canvas::new(w, h, 1, 2);
    let mut before: Option<Canvas> = None;
    for round in 0..3000 {
        for _ in 0..next(4) {
            let x = u16::try_from(next(u32::from(w))).unwrap_or(0);
            let y = u16::try_from(next(u32::from(h))).unwrap_or(0);
            let area = Area::new(x, y, w.saturating_sub(x), 1);
            let words = PARTS.get(usize::try_from(next(8)).unwrap_or(0));
            if next(5) == 0 {
                canvas.fill(Area { w: 3, ..area }, 9);
            } else {
                canvas.put(area, words.unwrap_or(&""), Ink::new(3));
            }
        }
        terminal.read(&sent(&canvas, before.as_ref(), Depth::Full));
        for (row, shown) in canvas.rows().zip(&terminal.cells) {
            for (x, cell) in row.iter().enumerate().filter(|(_, c)| c.whole.is_none()) {
                let after = x.checked_sub(1).and_then(|x| row.get(x));
                // What a terminal makes of a joined character is its own.
                if after.is_none_or(|c| c.whole.is_none()) {
                    assert_eq!(
                        shown.get(x),
                        Some(&cell.symbol),
                        "round {round}, column {x}"
                    );
                }
            }
        }
        before = Some(canvas.clone());
    }
}
