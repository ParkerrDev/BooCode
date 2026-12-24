//! Describes buttons, menus, lists and bars for the system to draw, and draws
//! the same choices where there is no such system.
use super::{Icon, Room, Style};
use crate::{
    State,
    aside::Look,
    native::{Act, Deed, Native},
};
use rune::{Color, El, PopupItem, PopupMenu, Shape, ShapeGradient, Tx, canvas_with, col, el, row};
use serde_json::{Map, Value, json};
use std::rc::Rc;

/// The system's navigation bar.
pub const BAR: f32 = 54.;
/// Room around a control for glass that swells and casts a shadow.
const BLEED: f32 = 12.;

/// The system's symbol for one of our icons.
pub const fn symbol(icon: Icon) -> &'static str {
    match icon {
        Icon::Add => "plus",
        Icon::Archive => "archivebox",
        Icon::ArrowUp => "arrow.up",
        Icon::Bell => "envelope.badge",
        Icon::Bookmark => "bookmark",
        Icon::Branch | Icon::Git => "arrow.triangle.branch",
        Icon::Chat => "bubble.left",
        Icon::Chats => "bubble.left.and.bubble.right",
        Icon::Check => "checkmark",
        Icon::Clock => "clock",
        Icon::Devices => "desktopcomputer",
        Icon::Edit => "pencil",
        Icon::Expand => "arrow.up.left.and.arrow.down.right",
        Icon::Folder => "folder",
        Icon::Gauge => "gauge.with.dots.needle.67percent",
        Icon::Left => "chevron.backward",
        Icon::Link => "link",
        Icon::More => "ellipsis",
        Icon::New => "square.and.pencil",
        Icon::Pause => "pause.fill",
        Icon::People => "person.2",
        Icon::Play => "play.fill",
        Icon::Pull => "arrow.triangle.pull",
        Icon::Queue => "text.append",
        Icon::Refresh => "arrow.clockwise",
        Icon::Restore => "arrow.down.right.and.arrow.up.left",
        Icon::Scan => "qrcode.viewfinder",
        Icon::Search => "magnifyingglass",
        Icon::Settings => "gearshape",
        Icon::Settle => "checkmark.circle",
        Icon::Shield => "checkmark.shield",
        Icon::Star => "star",
        Icon::Stop => "stop.fill",
        Icon::Tasks => "checklist",
        Icon::Trash => "trash",
        Icon::UndoEdit => "arrow.uturn.backward",
        Icon::Usage => "chart.bar",
        Icon::X => "xmark",
        _ => "circle",
    }
}

fn hex(color: Color) -> String {
    color.hex().chars().skip(1).take(6).collect()
}

/// A button, a choice in a menu, or a row of a list.
#[derive(Default)]
pub struct Item {
    pub key: String,
    pub label: String,
    icon: Option<Icon>,
    facts: Map<String, Value>,
    deed: Option<Deed>,
    /// Opens these instead of doing something.
    menu: Vec<Group>,
    /// Choices beside each other in one row.
    choices: Vec<Self>,
    swipe: Option<Box<Self>>,
    /// What is drawn before and after it, where the icon is not enough.
    lead: Option<El>,
    tail: Option<El>,
}

/// Choices that belong together.
#[derive(Default)]
pub struct Group {
    title: String,
    note: String,
    items: Vec<Item>,
}

impl Group {
    pub fn of(items: impl IntoIterator<Item = Item>) -> Self {
        Self::named("", items)
    }

    pub fn named(title: impl Into<String>, items: impl IntoIterator<Item = Item>) -> Self {
        Self {
            title: title.into(),
            note: String::new(),
            items: items.into_iter().collect(),
        }
    }

    pub fn title(mut self, title: &str) -> Self {
        self.title = title.into();
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    pub fn json(&self) -> Value {
        json!({"title": self.title, "note": self.note, "items": all(&self.items)})
    }
}

fn all(items: &[Item]) -> Vec<Value> {
    items.iter().map(Item::json).collect()
}

impl Item {
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> Self {
        Self::still(key, label).hears(move |s, _, tx| act(s, tx))
    }

    /// Something to read, not to press.
    pub fn still(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    /// What it says matters: the text of a field.
    pub fn hears(mut self, act: impl Fn(&mut State, &str, &mut Tx) + 'static) -> Self {
        let act: Act = Rc::new(act);
        self.deed = Some(Deed {
            act,
            always: false,
            quiet: false,
        });
        self
    }

    /// It works while the phone waits for an answer.
    pub fn always(mut self) -> Self {
        if let Some(deed) = &mut self.deed {
            deed.always = true;
        }
        self
    }

    /// It leaves the keyboard open.
    pub fn quiet(mut self) -> Self {
        if let Some(deed) = &mut self.deed {
            deed.quiet = true;
        }
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self.with("symbol", symbol(icon))
    }

    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.facts.insert(name.into(), value.into());
        self
    }

    pub fn color(self, name: &str, color: Color) -> Self {
        self.with(name, hex(color))
    }

    /// True of it now, such as "ticked" or "danger".
    pub fn when(self, name: &str, on: bool) -> Self {
        if on { self.with(name, true) } else { self }
    }

    /// Words on the button itself, not only for `VoiceOver`.
    pub fn titled(self) -> Self {
        let title = self.label.clone();
        self.with("title", title)
    }

    pub fn menu(mut self, menu: Vec<Group>) -> Self {
        self.menu = menu;
        self
    }

    pub fn choices(mut self, choices: Vec<Self>) -> Self {
        self.choices = choices;
        self
    }

    pub fn swipe(mut self, item: Self) -> Self {
        self.swipe = Some(Box::new(item));
        self
    }

    pub fn lead(mut self, el: El) -> Self {
        self.lead = Some(el);
        self
    }

    pub fn tail(mut self, el: El) -> Self {
        self.tail = Some(el);
        self
    }

    fn is(&self, name: &str) -> bool {
        self.facts.get(name).and_then(Value::as_bool) == Some(true)
    }

    pub fn json(&self) -> Value {
        let mut facts = self.facts.clone();
        facts.insert("key".into(), self.key.clone().into());
        facts.insert("label".into(), self.label.clone().into());
        if !self.menu.is_empty() {
            let menu: Vec<Value> = self.menu.iter().map(Group::json).collect();
            facts.insert("menu".into(), menu.into());
        }
        if !self.choices.is_empty() {
            facts.insert("items".into(), all(&self.choices).into());
        }
        if let Some(swipe) = &self.swipe {
            facts.insert("swipe".into(), swipe.json());
        }
        facts.into()
    }

    fn teach(&self, native: &Native) {
        if let Some(deed) = &self.deed {
            native.learn(&self.key, deed.clone());
        }
        self.menu.iter().for_each(|g| g.teach(native));
        self.choices.iter().for_each(|i| i.teach(native));
        if let Some(swipe) = &self.swipe {
            swipe.teach(native);
        }
    }

    /// Finds a choice in a menu and does it.
    fn run(&self, key: &str, s: &mut State, tx: &mut Tx) {
        if self.key == key
            && let Some(deed) = self.deed.as_ref().filter(|d| d.always || !s.busy)
        {
            (deed.act)(s, "", tx);
        }
        self.menu.iter().for_each(|g| g.run(key, s, tx));
    }

    fn popup(&self) -> PopupItem {
        let item = PopupItem::new(&self.key, &self.label)
            .checked(self.is("ticked"))
            .destructive(self.is("danger"));
        match self.icon {
            Some(icon) => item.symbol(symbol(icon)),
            None => item,
        }
    }
}

impl Group {
    fn teach(&self, native: &Native) {
        self.items.iter().for_each(|i| i.teach(native));
    }

    pub fn run(&self, key: &str, s: &mut State, tx: &mut Tx) {
        self.items.iter().for_each(|i| i.run(key, s, tx));
    }

    fn add_to(&self, mut menu: PopupMenu) -> PopupMenu {
        for item in &self.items {
            menu = if item.menu.is_empty() {
                menu.item(item.popup())
            } else {
                menu.submenu(&item.label, popup(&item.menu))
            };
        }
        menu
    }
}

/// The menu of a long press, which Rune shows with the system's own.
pub fn popup(groups: &[Group]) -> PopupMenu {
    let mut menu = PopupMenu::new();
    for (at, group) in groups.iter().enumerate() {
        if at > 0 {
            menu = menu.separator();
        }
        menu = group.add_to(menu);
    }
    menu
}

/// The buttons and words of a page's bar.
#[derive(Default)]
pub struct Bar {
    pub title: String,
    /// The words under the title, and how many letters of them have a colour.
    pub under: Option<(String, usize, Color)>,
    pub menu: Vec<Group>,
    pub leading: Vec<Item>,
    /// Stands in the middle instead of a title.
    pub middle: Option<Item>,
    pub trailing: Vec<Item>,
    pub search: Option<Item>,
}

impl Style<'_> {
    /// Tell the system which page comes next and how it should look.
    pub fn dress(&self, s: &State, page: &'static str) {
        if let Some(native) = self.native {
            let style = match s.aside.look {
                Look::System => 0,
                Look::Light => 1,
                Look::Dark => 2,
            };
            let tint = u32::from_str_radix(&hex(self.blue), 16).unwrap_or_default();
            native.begin(page, (style, tint));
        }
    }

    /// A control of this height, as wide as it is let.
    pub fn host(&self, name: &str, height: f32, spec: Value) -> El {
        let mut spec = spec;
        if let Some(facts) = spec.as_object_mut() {
            facts.insert("bleed".into(), BLEED.into());
        }
        let room = el().w_full().h(height);
        let Some(native) = self.native else {
            return room;
        };
        let edge = Some(-BLEED);
        room.child(native.place(name, &spec).pin(edge, edge, edge, edge))
    }

    pub fn teach(&self, items: &[Item]) {
        if let Some(native) = self.native {
            for item in items {
                item.teach(native);
            }
        }
    }

    pub fn teach_all(&self, groups: &[Group]) {
        if let Some(native) = self.native {
            for group in groups {
                group.teach(native);
            }
        }
    }

    pub fn nav(&self, name: &str, bar: &Bar) -> El {
        self.teach(&bar.leading);
        self.teach(&bar.trailing);
        self.teach(bar.search.as_slice());
        self.teach(bar.middle.as_slice());
        self.teach_all(&bar.menu);
        let mut spec = json!({
            "kind": "nav",
            "title": bar.title,
            "leading": all(&bar.leading),
            "trailing": all(&bar.trailing),
            "menu": bar.menu.iter().map(Group::json).collect::<Vec<_>>(),
        });
        if let Some(facts) = spec.as_object_mut() {
            if let Some((words, toned, tone)) = &bar.under {
                facts.insert("subtitle".into(), words.clone().into());
                facts.insert("toned".into(), (*toned).into());
                facts.insert("tone".into(), hex(*tone).into());
            }
            if let Some(search) = &bar.search {
                facts.insert("search".into(), search.json());
            }
            if let Some(middle) = &bar.middle {
                facts.insert("middle".into(), middle.json());
            }
        }
        self.host(name, BAR, spec)
    }

    /// Several buttons in one control: "segments", "pills" or "bar".
    pub fn together(&self, (kind, name): (&str, &str), height: f32, items: &[Item]) -> El {
        self.teach(items);
        // Filters run from one edge of the screen to the other.
        let side = if name == "home/filters" { 16 } else { 0 };
        let spec = json!({"kind": kind, "side": side, "items": all(items)});
        self.host(name, height, spec)
    }

    /// The buttons a page ends with. They do not move with what scrolls.
    pub fn buttons(&self, name: &str, items: Vec<Item>) -> El {
        if self.native.is_some() {
            let items: Vec<Item> = items
                .into_iter()
                .map(|item| {
                    let style = if item.is("main") {
                        "prominent"
                    } else {
                        "glass"
                    };
                    item.titled().with("style", style)
                })
                .collect();
            return self.together(("pills", name), 44., &items);
        }
        let drawn = items.into_iter().filter_map(|item| {
            let (main, off) = (item.is("main"), item.is("off"));
            let deed = item.deed?;
            let button = self.button_tx(item.key, &item.label, main, move |s, tx| {
                (deed.act)(s, "", tx);
            });
            Some(button.disabled(off).opacity(if off { 0.45 } else { 1. }))
        });
        row().w_full().gap(8.).flex_wrap().children(drawn)
    }

    /// The one thing a page is for, at its end.
    pub fn last(&self, item: Item) -> El {
        if self.native.is_some() {
            let name = format!("wide/{}", item.key);
            let item = item.titled().when("wide", true).with("style", "prominent");
            return self.single(&name, 50., item);
        }
        let off = item.is("off");
        let act = item.deed.map(|deed| deed.act);
        self.button_tx(item.key, &item.label, true, move |s, tx| {
            if let Some(act) = &act {
                act(s, "", tx);
            }
        })
        .w_full()
        .disabled(off)
        .opacity(if off { 0.45 } else { 1. })
    }

    /// The system's search field, on a page.
    pub fn search(&self, name: &str, field: &Item) -> El {
        let spec = json!({"kind": "search", "field": field.json()});
        self.teach(std::slice::from_ref(field));
        self.host(name, 44., spec)
    }

    /// A field with this text. `name` is what gives it the keyboard.
    pub fn typed(&self, field: Item, name: &str, text: &str) -> Item {
        let (seen, focus) = self.native.map_or((0, 0), |native| {
            (native.seen(&field.key), native.focus(&field.key, name))
        });
        field
            .always()
            .quiet()
            .with("name", name)
            .with("text", text)
            .with("seen", seen)
            .with("focus", focus)
    }

    /// One button.
    pub fn single(&self, name: &str, height: f32, item: Item) -> El {
        let spec = json!({"kind": "button", "item": item.json()});
        self.teach(&[item]);
        self.host(name, height, spec)
    }

    /// The system's grouped list, over the whole page and under its bars.
    pub fn list(&self, name: &str, (head, foot): (f32, f32), groups: &[Group]) -> El {
        self.teach_all(groups);
        let sections: Vec<Value> = groups.iter().map(Group::json).collect();
        let spec = json!({"kind": "list", "head": head, "foot": foot, "sections": sections});
        let list = self.native.map(|native| native.place(name, &spec));
        let whole = Some(0.);
        el().w_full()
            .h_full()
            .children(list.map(|l| l.pin(whole, whole, whole, whole)))
    }

    /// Bars float over a page that runs under them. The page fades out there,
    /// so what is on glass can be read.
    pub fn under(&self, room: Room, head: f32, page: El, bars: El) -> El {
        let all = Some(0.);
        let sky = self.screen;
        // The bar's own title and mark stand on no glass, so it is nearly solid there.
        let solid = ((room.top + 34.) / head.max(1.)).clamp(0., 1.);
        let fade = canvas_with(move |[w, h], _| {
            let shape = [[0., 0.], [w, 0.], [w, h], [0., h]];
            let stops = [(0., sky), (solid, sky.alpha(0.97)), (1., sky.alpha(0.))];
            Shape::new().fill_gradient(shape, ShapeGradient::linear([0., 0.], [0., h], stops))
        });
        el().w_full()
            .h_full()
            .child(page.pin(all, all, all, all))
            .child(fade.w_full().h(head).pin(all, all, all, None))
            .child(
                col()
                    .w_full()
                    .pt(room.top)
                    .child(bars)
                    .pin(all, all, all, None),
            )
    }

    /// The same choices drawn: rows in gray cards.
    pub fn drawn(&self, groups: Vec<Group>) -> El {
        let cards = groups
            .into_iter()
            .map(|g| self.group(g.items.into_iter().map(|item| self.drawn_row(item))));
        col().w_full().gap(12.).children(cards)
    }

    fn drawn_row(&self, item: Item) -> El {
        let color = if item.is("danger") {
            self.danger
        } else if item.is("link") {
            self.blue
        } else {
            self.text
        };
        let icon = item
            .lead
            .unwrap_or_else(|| item.icon.map_or_else(el, |icon| icon.draw(19., color)));
        let ticked = item.facts.get("ticked").and_then(Value::as_bool) == Some(true);
        let detail = item.facts.get("detail").and_then(Value::as_str);
        let detail = detail.map(|words| self.value(words));
        let end = item.tail.or_else(|| {
            (ticked || detail.is_some()).then(|| {
                row()
                    .gap(8.)
                    .center_y()
                    .children(detail)
                    .children(self.ticked(ticked))
            })
        });
        let line = super::sheets::Line {
            key: item.key,
            icon,
            name: &item.label,
            color,
            end,
        };
        if !item.menu.is_empty() {
            return self.drawn_choices(&item.label, line.icon, item.menu);
        }
        match item.deed {
            Some(deed) => self.line(line, move |s, tx| (deed.act)(s, "", tx)),
            None => self.setting_line(line.icon, line.name, line.end),
        }
    }

    /// A few choices as small buttons at the end of a row.
    fn drawn_choices(&self, name: &str, icon: El, menu: Vec<Group>) -> El {
        let mut line = row()
            .w_full()
            .min_h(48.)
            .px(16.)
            .gap(8.)
            .center_y()
            .child(icon)
            .child(self.words(name, 16., 400.).pl(5.).grow(1.));
        for item in menu.into_iter().flat_map(|g| g.items) {
            let Some(deed) = item.deed else { continue };
            line = line.child(
                self.button_tx(item.key, &item.label, false, move |s, tx| {
                    (deed.act)(s, "", tx);
                })
                .min_h(30.)
                .px(12.)
                .fill(self.track),
            );
        }
        line
    }
}

/// Rows for a list, where a menu has no place: its choices stand in the row's
/// stead.
pub fn flat(groups: Vec<Group>) -> Vec<Group> {
    let open = |item: Item| {
        if item.menu.is_empty() {
            return vec![item];
        }
        let name = item.label;
        let icon = item.icon;
        let inner = item.menu.into_iter().flat_map(|g| g.items);
        inner
            .map(|mut one| {
                one.label = format!("{name} {}", one.label);
                match icon {
                    Some(icon) => one.icon(icon),
                    None => one,
                }
            })
            .collect()
    };
    groups
        .into_iter()
        .map(|g| Group {
            items: g.items.into_iter().flat_map(open).collect(),
            ..g
        })
        .collect()
}
