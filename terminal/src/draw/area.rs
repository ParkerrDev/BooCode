//! Rectangles of cells, and how text in them looks.

/// Columns of a conversation at most.
const WIDEST: u16 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl Area {
    pub fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> u16 {
        self.x.saturating_add(self.w)
    }

    pub fn bottom(self) -> u16 {
        self.y.saturating_add(self.h)
    }

    pub fn holds(self, x: u16, y: u16) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// The same area without a margin on every side.
    pub fn inside(self, x: u16, y: u16) -> Self {
        Self {
            x: self.x.saturating_add(x),
            y: self.y.saturating_add(y),
            w: self.w.saturating_sub(x.saturating_mul(2)),
            h: self.h.saturating_sub(y.saturating_mul(2)),
        }
    }

    /// The column of a pane that its words and its box share, in the middle of
    /// a wide one. Longer lines are hard to read.
    pub fn column(self) -> Self {
        let side = if self.w >= 60 {
            2
        } else {
            u16::from(self.w >= 30)
        };
        let inner = self.inside(side, 0);
        let w = inner.w.min(WIDEST);
        Self {
            x: inner.x.saturating_add(inner.w.saturating_sub(w) / 2),
            w,
            ..inner
        }
    }

    /// One line of it, counted from the top.
    pub fn line(self, at: u16) -> Self {
        Self {
            y: self.y.saturating_add(at),
            h: u16::from(at < self.h),
            ..self
        }
    }

    /// The first `w` columns and the rest.
    pub fn left(self, w: u16) -> (Self, Self) {
        let w = w.min(self.w);
        let rest = Self {
            x: self.x.saturating_add(w),
            w: self.w.saturating_sub(w),
            ..self
        };
        (Self { w, ..self }, rest)
    }

    /// The first `h` lines and the rest.
    pub fn top(self, h: u16) -> (Self, Self) {
        let h = h.min(self.h);
        let rest = Self {
            y: self.y.saturating_add(h),
            h: self.h.saturating_sub(h),
            ..self
        };
        (Self { h, ..self }, rest)
    }
}

/// How text looks. The ground stays what it was when there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub color: u32,
    pub ground: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
}

impl Ink {
    pub fn new(color: u32) -> Self {
        Self {
            color,
            ground: None,
            bold: false,
            italic: false,
            under: false,
        }
    }

    pub fn on(mut self, ground: u32) -> Self {
        self.ground = Some(ground);
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn under(mut self) -> Self {
        self.under = true;
        self
    }
}
