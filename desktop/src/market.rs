//! The marketplace: extensions, skills, MCP servers and actions, each with
//! what it does before it is added.
use crate::{
    Action, Panel, Studio,
    controls::{BODY, CAPTION, CODE, Icon, LABEL, TITLE, button, primary, scroll, spinning},
    extend::does_row,
    fallback::chain::{segment, segments},
    settings::{Page, rows::outline},
};
use omarchycode::market::{Offer, Ready, Shop};
use rune::{El, TextStyle, Tx, col, el, row, text, text_input};
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_millis(350);
const LONG: usize = 60_000;

#[derive(Clone)]
pub enum Input {
    Shop(Shop),
    Look(Box<Offer>),
    Back,
    File(usize),
    Add,
    Link(String),
}

#[derive(Default)]
pub struct State {
    shop: Shop,
    find: rune::TextEdit,
    /// The shop and words on show, and when they were typed.
    asked: Option<(Shop, String)>,
    wait: Option<(String, Instant)>,
    reading: bool,
    offers: Vec<Offer>,
    error: Option<String>,
    /// What is looked at, once it was fetched.
    offer: Option<Offer>,
    ready: Option<Ready>,
    file: Option<usize>,
    adding: bool,
}

impl State {
    pub fn sample(offers: Vec<Offer>) -> Self {
        Self {
            offers,
            asked: Some((Shop::Extensions, String::new())),
            ..Self::default()
        }
    }
}

fn act(input: Input) -> Action {
    Action::Market(input)
}

fn symbol(shop: Shop) -> Icon {
    match shop {
        Shop::Extensions => Icon::Puzzle,
        Shop::Skills => Icon::Sparkle,
        Shop::Servers => Icon::Server,
        Shop::Actions => Icon::Actions,
    }
}

impl Studio {
    pub fn market_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Shop(shop) => {
                self.market.shop = shop;
                self.market.offers.clear();
                self.market.error = None;
                self.leave_offer();
            }
            Input::Back => self.leave_offer(),
            Input::File(at) => {
                let open = self.market.file == Some(at);
                self.market.file = (!open).then_some(at);
            }
            Input::Link(url) => {
                if tx.open_url_redacted(&url).is_err() {
                    self.note = Some("Could not open the link in your browser.".into());
                }
            }
            Input::Look(offer) => self.look_at_offer(*offer),
            Input::Add => self.add_offer(),
        }
    }

    fn leave_offer(&mut self) {
        self.market.offer = None;
        self.market.ready = None;
        self.market.file = None;
    }

    /// Goes from one offer back to the list. True when one was open.
    pub fn back_out_of_market(&mut self) -> bool {
        let open = self.panel == Some(Panel::Market) && self.market.offer.is_some();
        if open {
            self.leave_offer();
        }
        open
    }

    pub fn open_market(&mut self) {
        self.leave_offer();
        // What was added or removed since shows right away.
        self.market.asked = None;
    }

    fn look_at_offer(&mut self, offer: Offer) {
        self.leave_offer();
        self.market.offer = Some(offer.clone());
        self.market.error = None;
        self.ask(
            move |store| {
                let ready = store.look_at(&offer);
                Ok((offer, ready))
            },
            |s, answer, _| {
                let Some((offer, ready)) = s.got(answer) else {
                    return;
                };
                if s.market.offer.as_ref() != Some(&offer) {
                    return;
                }
                match ready {
                    Ok(ready) => s.market.ready = Some(ready),
                    Err(error) => s.market.error = Some(error.to_string()),
                }
            },
        );
    }

    fn add_offer(&mut self) {
        let Some(ready) = self.market.ready.take() else {
            return;
        };
        self.market.adding = true;
        self.ask(
            move |store| {
                let added = store.add_offer(&ready);
                Ok((ready, added))
            },
            |s, answer, tx| {
                s.market.adding = false;
                let Some((ready, added)) = s.got(answer) else {
                    return;
                };
                let (shop, name) = (ready.offer.shop, ready.offer.name.clone());
                match added {
                    Ok(()) => s.offer_added(shop, &name, tx),
                    Err(error) => {
                        s.market.error = Some(error.to_string());
                        s.market.ready = Some(ready);
                    }
                }
            },
        );
    }

    fn offer_added(&mut self, shop: Shop, name: &str, tx: &mut Tx) {
        self.leave_offer();
        self.market.asked = None;
        self.read_extensions();
        match shop {
            // It is off until the person turns it on, which is right there.
            Shop::Extensions | Shop::Servers => {
                self.show(Panel::Settings, tx);
                self.set_section(Page::Extensions);
                self.note = Some(format!("Added {name}. Turn it on here."));
            }
            _ => self.note = Some(format!("Added {name}.")),
        }
    }

    /// Reads the shop once the person stops typing.
    pub fn poll_market(&mut self, tx: &mut Tx) {
        if self.panel != Some(Panel::Market) || self.worker.is_none() {
            return;
        }
        if self.market.reading || self.market.adding {
            tx.wake_after(crate::controls::SPIN);
        }
        let words = self.market.find.text.trim().to_owned();
        let want = (self.market.shop, words.clone());
        if self.market.asked.as_ref() == Some(&want) {
            return;
        }
        let now = Instant::now();
        let first = self.market.asked.as_ref().is_none_or(|a| a.0 != want.0);
        match &self.market.wait {
            _ if first => (),
            Some((typed, at)) if *typed == words => {
                if *at > now {
                    return tx.wake_after(at.saturating_duration_since(now));
                }
            }
            _ => {
                let then = now.checked_add(PAUSE).unwrap_or(now);
                self.market.wait = Some((words, then));
                return tx.wake_after(PAUSE);
            }
        }
        self.market.asked = Some(want.clone());
        self.market.reading = true;
        self.ask(
            move |store| {
                let found = store.market(want.0, &want.1);
                Ok((want, found))
            },
            |s, answer, _| {
                let Some((want, found)) = s.got(answer) else {
                    return;
                };
                if s.market.asked.as_ref() != Some(&want) {
                    return;
                }
                s.market.reading = false;
                match found {
                    Ok(offers) => {
                        s.market.offers = offers;
                        s.market.error = None;
                    }
                    Err(error) => {
                        s.market.offers.clear();
                        s.market.error = Some(error.to_string());
                    }
                }
            },
        );
    }

    pub fn market_page(&self) -> El {
        let c = self.data.colors;
        if let Some(offer) = &self.market.offer {
            return self.offer_page(offer);
        }
        let mut tabs = segments("market-shops", c);
        for shop in Shop::ALL {
            tabs = tabs.child(segment(
                format!("shop-{shop:?}").to_ascii_lowercase(),
                shop.title(),
                shop == self.market.shop,
                c,
                act(Input::Shop(shop)),
            ));
        }
        let find = text_input(&self.market.find, LABEL)
            .key("market-find")
            .single_line()
            .label("Search the marketplace")
            .placeholder("Search, or owner/repo", c.muted)
            .color(c.text)
            .grow(1.)
            .on_edit(|s: &mut Self| &mut s.market.find);
        let finder = row()
            .w_full()
            .h(36.)
            .px(10.)
            .gap(8.)
            .center_y()
            .radius(c.round(8.))
            .border(
                1.,
                if self.market.find.focused {
                    c.signal
                } else {
                    c.line
                },
            )
            .child(Icon::Search.draw(14., c.muted))
            .child(find)
            .children(self.market.reading.then(|| spinning(14., c.muted)));
        col()
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .child(row().w_full().child(tabs))
            .child(finder)
            .child(self.offer_list())
    }

    fn offer_list(&self) -> El {
        let c = self.data.colors;
        let mut list = scroll("market-list").gap(8.);
        if let Some(error) = &self.market.error {
            list = list.child(text(error.clone()).font(LABEL).color(c.error).wrap());
        } else if self.market.offers.is_empty() && !self.market.reading {
            list = list.child(text("Nothing found.").font(LABEL).color(c.muted).px(4.));
        }
        for pair in self.market.offers.chunks(2) {
            let mut line = row().w_full().gap(8.);
            for offer in pair {
                line = line.child(self.offer_card(offer));
            }
            if pair.len() == 1 {
                line = line.child(el().grow(1.).w(0.).padding(12.));
            }
            list = list.child(line);
        }
        let topic = self.market.shop.topic();
        list.child(
            text(format!("Share yours: a GitHub repo with the topic {topic}"))
                .font(CAPTION)
                .color(c.muted)
                .px(4.)
                .py(8.)
                .selectable(true),
        )
    }

    fn offer_card(&self, offer: &Offer) -> El {
        let c = self.data.colors;
        let by = match offer.stars {
            Some(stars) => format!("{} · ★ {stars}", offer.by),
            None => offer.by.clone(),
        };
        button(
            format!("offer-{}", offer.id),
            offer.name.clone(),
            c,
            act(Input::Look(Box::new(offer.clone()))),
        )
        .grow(1.)
        .w(0.)
        .min_w(0.)
        .h(92.)
        .padding(12.)
        .gap(12.)
        .radius(c.round(12.))
        .border(1., c.line)
        .child(
            col()
                .w(34.)
                .h(34.)
                .center()
                .shrink_by(0.)
                .radius(c.soft(9.))
                .fill(c.text.alpha(0.07))
                .child(symbol(offer.shop).draw(17., c.text)),
        )
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .shrink()
                .gap(1.)
                .child(
                    row()
                        .gap(8.)
                        .center_y()
                        .child(
                            text(offer.name.clone())
                                .font(TITLE)
                                .color(c.text)
                                .truncate()
                                .grow(1.)
                                .min_w(0.)
                                .shrink(),
                        )
                        .children(offer.have.then(|| Icon::Check.draw(14., c.signal))),
                )
                .child(
                    text(offer.about.clone())
                        .font(CAPTION)
                        .color(c.muted)
                        .max_lines(2),
                )
                .child(text(by).font(CAPTION).color(c.muted.alpha(0.75)).truncate()),
        )
    }

    fn offer_page(&self, offer: &Offer) -> El {
        let c = self.data.colors;
        let state = &self.market;
        let head = row()
            .w_full()
            .gap(14.)
            .center_y()
            .child(symbol(offer.shop).draw(26., c.text))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .child(
                        text(offer.name.clone())
                            .font(TextStyle::new(18., 600.))
                            .color(c.text)
                            .truncate(),
                    )
                    .child(text(offer.by.clone()).font(CAPTION).color(c.muted)),
            )
            .children(
                offer
                    .link
                    .clone()
                    .map(|url| outline("offer-link", "Source", c, act(Input::Link(url)))),
            )
            .child(self.offer_button(offer));
        let back = button("offer-back", "All", c, act(Input::Back))
            .px(4.)
            .child(Icon::Back.draw(15., c.muted))
            .child(text(offer.shop.title()).font(LABEL).color(c.muted));
        let mut body = scroll("offer")
            .gap(14.)
            .child(text(offer.about.clone()).font(BODY).color(c.text).wrap());
        if let Some(error) = &state.error {
            body = body.child(text(error.clone()).font(LABEL).color(c.error).wrap());
        } else if let Some(ready) = &state.ready {
            body = body
                .children(self.offer_does(ready))
                .children(self.offer_files(ready));
        } else {
            body = body.child(spinning(16., c.muted));
        }
        col()
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .child(row().child(back))
            .child(head)
            .child(body)
    }

    fn offer_button(&self, offer: &Offer) -> El {
        let c = self.data.colors;
        if offer.have {
            return row()
                .h(32.)
                .gap(6.)
                .center_y()
                .child(Icon::Check.draw(15., c.signal))
                .child(text("Added").font(LABEL).color(c.muted));
        }
        if self.market.adding {
            return row().h(32.).center_y().child(spinning(16., c.muted));
        }
        primary("offer-add", "Add", c, act(Input::Add)).disabled(self.market.ready.is_none())
    }

    fn offer_does(&self, ready: &Ready) -> Option<El> {
        let c = self.data.colors;
        if ready.does.is_empty() {
            return None;
        }
        let rows = ready.does.iter().take(60);
        Some(
            self.framed("What it does")
                .children(rows.map(|(when, what)| does_row(c, when.clone(), what.clone()))),
        )
    }

    /// Exactly the files that are added, to read before that.
    fn offer_files(&self, ready: &Ready) -> Option<El> {
        let c = self.data.colors;
        if ready.files.is_empty() {
            return None;
        }
        let mut card = self.framed("Files");
        for (i, (name, body)) in ready.files.iter().enumerate().take(100) {
            let open = self.market.file == Some(i);
            card = card.child(
                button(format!("file-{i}"), name.clone(), c, act(Input::File(i)))
                    .w_full()
                    .px(4.)
                    .child(crate::controls::turning(open, 13., c.muted))
                    .child(text(name.clone()).font(CODE).color(c.text).truncate()),
            );
            if open {
                let end = body.floor_char_boundary(LONG);
                card = card.child(
                    text(body.get(..end).unwrap_or_default().to_owned())
                        .font(CODE)
                        .color(c.muted)
                        .wrap_anywhere()
                        .selectable(true)
                        .px(8.),
                );
            }
        }
        Some(card)
    }
}
