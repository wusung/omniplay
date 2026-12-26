//! Right-click menus (REQ-UX-073, design: `docs/design/UX-CONTEXT-MENU-BROWSE.md`).
//!
//! One menu at a time, opened by a right click on a place of the screen, or by the menu key or
//! Shift+F10 on the focused element. The menu takes all keys and text while it is open; a left or
//! right press outside it closes it and does not go to the page; a change of the window size
//! closes it too. Items only call existing functions of the screen: the screen gets the picked
//! item code back with its own target `T`.
//!
//! Calls of one frame (the screen does them in this order):
//! 1. `raw_input_except` in `raw_input_hook` (presses outside, window focus, wheel).
//! 2. `keys` (and the window size) after the script keys went in, before the page takes keys.
//! 3. The page: `open` on a right click (`Response::secondary_clicked`) on a place.
//! 4. `take_key_open`: when true, `open` at the top left of the focused element.
//! 5. `draw`: the menu, and the item clicked.
//!
//! `NFVIEW_UI_LAYOUT=1` (`Host::log`): `[ui] context open|pick|close` and
//! `[ui] layout context` lines; no title or id.

use crate::theme::context_menu::{BG, FOCUS, FOCUS_W, FONT_ITEM, FRAME_LINE, HOVER_BG, ITEM_H, MIN_W, PAD, PAD_X, RADIUS, RADIUS_ITEM, STROKE, TEXT};
use eframe::egui::{self, Align2, Event, FontId, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

/// One menu item: its code (for the log and the screen) and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub code: &'static str,
    pub label: String,
}

impl Item {
    pub fn new(code: &'static str, label: impl Into<String>) -> Self {
        Item { code, label: label.into() }
    }
}

/// Why a menu closed (`[ui] context close reason=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Pick,
    Esc,
    Outside,
    Focus,
    /// The window got another size, in any way (edges, maximize, snap, fullscreen).
    Resize,
}

impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Reason::Pick => "pick",
            Reason::Esc => "esc",
            Reason::Outside => "outside",
            Reason::Focus => "focus",
            Reason::Resize => "resize",
        }
    }
}

/// The menu rectangle of `size` opened at `anchor` in `screen`: to the right and down; to the
/// left when the right side does not fit, up when the bottom does not fit; then pushed into
/// `screen` (all four sides inside when the menu is not larger than it).
pub fn place(anchor: Pos2, size: Vec2, screen: Rect) -> Rect {
    let x = if anchor.x + size.x <= screen.right() { anchor.x } else { anchor.x - size.x };
    let y = if anchor.y + size.y <= screen.bottom() { anchor.y } else { anchor.y - size.y };
    let x = x.min(screen.right() - size.x).max(screen.left());
    let y = y.min(screen.bottom() - size.y).max(screen.top());
    Rect::from_min_size(Pos2::new(x, y), size)
}

/// Item lines that fit in a menu `h` high.
fn fits(h: f32) -> usize {
    (((h - 2.0 * PAD) / ITEM_H).floor() as usize).max(1)
}

/// The open menu.
struct Menu<T> {
    at: &'static str,
    items: Vec<Item>,
    rect: Rect,
    /// The window size when the menu opened.
    window: Vec2,
    /// The item with the keyboard focus.
    focus: Option<usize>,
    /// First item in view (REQ-UX-054).
    top: usize,
    target: T,
}

impl<T> Menu<T> {
    fn vis(&self) -> usize {
        fits(self.rect.height()).min(self.items.len())
    }

    /// Keep the focused item in view.
    fn follow(&mut self) {
        let vis = self.vis();
        if let Some(f) = self.focus {
            if f < self.top {
                self.top = f;
            } else if f >= self.top + vis {
                self.top = f + 1 - vis;
            }
        }
    }

    fn step(&mut self, down: bool) {
        let last = self.items.len().saturating_sub(1);
        self.focus = Some(match (self.focus, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(f), true) => (f + 1).min(last),
            (Some(f), false) => f.saturating_sub(1),
        });
        self.follow();
    }

    fn scroll(&mut self, lines: i32) {
        let max = self.items.len() - self.vis();
        self.top = (self.top as i32 + lines).clamp(0, max as i32) as usize;
    }
}

/// The right-click menu of one screen; `T` is the screen's own target (which card, which
/// episode).
pub struct Host<T> {
    /// `NFVIEW_UI_LAYOUT=1`: print the `[ui] context` lines.
    pub log: bool,
    menu: Option<Menu<T>>,
    /// A primary press outside closed the menu: its release does not go to the page either.
    swallow_release: bool,
    /// The same for a secondary press, outside or inside the menu.
    swallow_right: bool,
    /// The menu key or Shift+F10 was pressed (`take_key_open`).
    key_open: bool,
    /// Wheel lines over the menu not yet used.
    wheel: f32,
    /// The last pointer position seen by `raw_input_except`.
    pointer: Option<Pos2>,
}

impl<T> Default for Host<T> {
    fn default() -> Self {
        Host { log: false, menu: None, swallow_release: false, swallow_right: false, key_open: false, wheel: 0.0, pointer: None }
    }
}

impl<T> Host<T> {
    pub fn new(log: bool) -> Self {
        Host { log, ..Default::default() }
    }

    pub fn is_open(&self) -> bool {
        self.menu.is_some()
    }

    /// The menu rectangle (None: no menu).
    pub fn rect(&self) -> Option<Rect> {
        self.menu.as_ref().map(|m| m.rect)
    }

    /// The raw input of the frame (before egui sees it). With a menu open: a primary or
    /// secondary press outside closes it (`outside`) and the press and its release are dropped,
    /// so the press opens no new menu; a secondary press inside is dropped with its release; the
    /// wheel scrolls the menu under the pointer and goes nowhere else; the window losing focus
    /// closes it (`focus`). `keeps`: a place outside the menu that gets its press all the same
    /// (the window buttons, REQ-UX-073); the menu closes there too.
    pub fn raw_input_except(&mut self, events: &mut Vec<Event>, keeps: impl Fn(Pos2) -> bool) {
        let mut close = None;
        events.retain(|e| match e {
            Event::PointerMoved(p) => {
                self.pointer = Some(*p);
                true
            }
            Event::PointerButton { pos, button: button @ (PointerButton::Primary | PointerButton::Secondary), pressed: true, .. } => {
                let secondary = *button == PointerButton::Secondary;
                // The first press outside closes the menu: the later ones find none.
                let rect = self.menu.as_ref().filter(|_| close.is_none()).map(|m| m.rect);
                let drop = match rect {
                    None => false,
                    Some(r) if r.contains(*pos) => secondary,
                    Some(_) => {
                        close = Some(Reason::Outside);
                        !keeps(*pos)
                    }
                };
                // Also clears a release that never came.
                *(if secondary { &mut self.swallow_right } else { &mut self.swallow_release }) = drop;
                !drop
            }
            Event::PointerButton { button: PointerButton::Primary, pressed: false, .. } if self.swallow_release => {
                self.swallow_release = false;
                false
            }
            Event::PointerButton { button: PointerButton::Secondary, pressed: false, .. } if self.swallow_right => {
                self.swallow_right = false;
                false
            }
            Event::MouseWheel { delta, unit, .. } if self.menu.is_some() => {
                let lines = match unit {
                    egui::MouseWheelUnit::Line => delta.y,
                    egui::MouseWheelUnit::Point => delta.y / ITEM_H,
                    egui::MouseWheelUnit::Page => delta.y * 3.0,
                };
                if self.menu.as_ref().zip(self.pointer).is_some_and(|(m, p)| m.rect.contains(p)) {
                    self.wheel += lines;
                }
                false
            }
            Event::WindowFocused(false) if self.menu.is_some() => {
                close.get_or_insert(Reason::Focus);
                true
            }
            _ => true,
        });
        if let Some(m) = self.menu.as_mut() {
            let n = self.wheel.trunc() as i32;
            self.wheel -= n as f32;
            // Wheel down (negative y): the later items.
            m.scroll(-n);
        }
        if let Some(r) = close {
            self.close(r);
        }
    }

    /// The keys of the frame (`ctx.input` events, script keys included). With a menu open all
    /// key and text events are taken: up and down move the keyboard focus, Enter picks the
    /// focused item, Esc closes. A window size other than at `open` closes the menu (`resize`)
    /// before any of them. Without a menu and with `can_open`: the menu key and
    /// Shift+F10 are taken for `take_key_open`. Returns the picked item.
    pub fn keys(&mut self, ctx: &egui::Context, can_open: bool) -> Option<(T, &'static str)> {
        if self.menu.is_none() {
            if can_open {
                let hit = ctx.input_mut(|i| {
                    let mut hit = false;
                    i.events.retain(|e| match e {
                        Event::Key { key, pressed, modifiers, .. } if opens(*key, *modifiers) => {
                            hit |= *pressed;
                            false
                        }
                        _ => true,
                    });
                    hit
                });
                self.key_open |= hit;
            }
            return None;
        }
        let keys = ctx.input_mut(|i| {
            let mut keys = Vec::new();
            i.events.retain(|e| match e {
                Event::Key { key, pressed, .. } => {
                    if *pressed {
                        keys.push(*key);
                    }
                    false
                }
                Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_) => false,
                _ => true,
            });
            keys
        });
        if self.menu.as_ref().is_some_and(|m| m.window != ctx.content_rect().size()) {
            self.close(Reason::Resize);
        }
        for k in keys {
            let m = self.menu.as_mut()?;
            match k {
                Key::ArrowDown => m.step(true),
                Key::ArrowUp => m.step(false),
                Key::Enter => {
                    if let Some(f) = m.focus {
                        return self.pick(f);
                    }
                }
                Key::Escape => self.close(Reason::Esc),
                _ => {}
            }
        }
        None
    }

    /// The menu key or Shift+F10 was pressed since the last call (and no menu was open).
    pub fn take_key_open(&mut self) -> bool {
        std::mem::take(&mut self.key_open)
    }

    /// Open a menu of `items` for `target` at `anchor` (the pointer, or the top left of the
    /// focused element with `via_key`) in `screen`. An open menu closes first.
    /// With `via_key` the first item has the keyboard focus.
    #[allow(clippy::too_many_arguments)]
    pub fn open(&mut self, ctx: &egui::Context, at: &'static str, items: Vec<Item>, anchor: Pos2, screen: Rect, via_key: bool, target: T) {
        if items.is_empty() {
            return;
        }
        if self.menu.is_some() {
            self.close(Reason::Outside);
        }
        let text_w = items.iter().map(|it| ctx.fonts_mut(|f| f.layout_no_wrap(it.label.clone(), FontId::proportional(FONT_ITEM), TEXT).size().x)).fold(0.0, f32::max);
        let w = (text_w + 2.0 * PAD_X).max(MIN_W) + 2.0 * PAD;
        let h = items.len() as f32 * ITEM_H + 2.0 * PAD;
        let size = Vec2::new(w.min(screen.width()), h.min(screen.height()));
        let rect = place(anchor, size, screen);
        if self.log {
            let codes: Vec<&str> = items.iter().map(|it| it.code).collect();
            eprintln!("[ui] context open at={at} items={}", codes.join(","));
            eprintln!(
                "[ui] layout context menu={:.0},{:.0},{:.0},{:.0} anchor={:.0},{:.0} window={:.0},{:.0} via={}",
                rect.left(),
                rect.top(),
                rect.width(),
                rect.height(),
                anchor.x,
                anchor.y,
                screen.width(),
                screen.height(),
                if via_key { "key" } else { "mouse" }
            );
        }
        self.menu = Some(Menu { at, items, rect, window: ctx.content_rect().size(), focus: via_key.then_some(0), top: 0, target });
        self.wheel = 0.0;
        ctx.request_repaint();
    }

    /// Close the menu (no menu: nothing).
    pub fn close(&mut self, reason: Reason) {
        if self.menu.take().is_some() && self.log {
            eprintln!("[ui] context close reason={}", reason.name());
        }
    }

    fn pick(&mut self, i: usize) -> Option<(T, &'static str)> {
        let m = self.menu.take()?;
        let code = m.items.get(i)?.code;
        if self.log {
            eprintln!("[ui] context pick={code}");
            eprintln!("[ui] context close reason={}", Reason::Pick.name());
        }
        Some((m.target, code))
    }

    /// Draw the open menu on its own layer above the page. Returns the item clicked (the menu
    /// is closed then).
    pub fn draw(&mut self, ctx: &egui::Context) -> Option<(T, &'static str)> {
        let m = self.menu.as_ref()?;
        let rect = m.rect;
        let mut clicked = None;
        egui::Area::new(egui::Id::unique("context-menu")).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(rect);
            // The padding takes the pointer (so the page under it gets no click), but is not a
            // click target (normal pointer, REQ-UX-065).
            ui.interact(rect, egui::Id::unique(("context-menu", m.at)), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(rect, RADIUS, BG);
            p.rect_stroke(rect, RADIUS, Stroke::new(STROKE, FRAME_LINE), StrokeKind::Inside);
            let w = rect.width() - 2.0 * PAD;
            for (k, i) in (m.top..m.items.len()).take(m.vis()).enumerate() {
                let ir = Rect::from_min_size(Pos2::new(rect.left() + PAD, rect.top() + PAD + k as f32 * ITEM_H), Vec2::new(w, ITEM_H));
                let resp = ui.interact(ir, egui::Id::unique(("context-menu-item", i)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(ir, RADIUS_ITEM, HOVER_BG);
                }
                if m.focus == Some(i) {
                    p.rect_stroke(ir, RADIUS_ITEM, Stroke::new(FOCUS_W, FOCUS), StrokeKind::Inside);
                }
                p.text(Pos2::new(ir.left() + PAD_X, ir.center().y), Align2::LEFT_CENTER, &m.items[i].label, FontId::proportional(FONT_ITEM), TEXT);
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });
        self.pick(clicked?)
    }
}

/// The menu key, or Shift+F10 (no other modifier).
fn opens(key: Key, m: Modifiers) -> bool {
    key == Key::Menu || (key == Key::F10 && m.shift && !m.ctrl && !m.alt && !m.command)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { min: Pos2::new(0.0, 0.0), max: Pos2::new(1280.0, 720.0) };
    const SIZE: Vec2 = Vec2::new(188.0, 116.0);

    /// Room to the right and down: the top left at the anchor.
    #[test]
    fn place_down_right() {
        let r = place(Pos2::new(100.0, 200.0), SIZE, SCREEN);
        assert_eq!(r.min, Pos2::new(100.0, 200.0));
        assert_eq!(r.size(), SIZE);
    }

    /// No room at the right: to the left (its right side at the anchor). No room at the bottom:
    /// up (its bottom at the anchor). Both near the corner.
    #[test]
    fn place_flips() {
        let r = place(Pos2::new(1200.0, 200.0), SIZE, SCREEN);
        assert_eq!((r.right(), r.top()), (1200.0, 200.0));
        let r = place(Pos2::new(100.0, 700.0), SIZE, SCREEN);
        assert_eq!((r.left(), r.bottom()), (100.0, 700.0));
        let r = place(Pos2::new(1275.0, 715.0), SIZE, SCREEN);
        assert_eq!((r.right(), r.bottom()), (1275.0, 715.0));
        assert!(SCREEN.contains_rect(r));
    }

    /// Flipped and still out (a narrow window): pushed inside, all four sides in the window.
    #[test]
    fn place_inside_small_screen() {
        let small = Rect::from_min_size(Pos2::ZERO, Vec2::new(250.0, 150.0));
        for a in [Pos2::new(10.0, 10.0), Pos2::new(120.0, 60.0), Pos2::new(249.0, 149.0), Pos2::new(0.0, 149.0)] {
            let r = place(a, SIZE, small);
            assert!(small.contains_rect(r), "{a:?} {r:?}");
        }
    }

    fn menu(n: usize, h: f32) -> Menu<()> {
        let items = (0..n).map(|_| Item::new("x", "x")).collect();
        Menu { at: "card", items, rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(188.0, h)), window: SCREEN.size(), focus: None, top: 0, target: () }
    }

    /// Keys move the focus and stop at the ends; the focus stays in view (REQ-UX-054).
    #[test]
    fn focus_steps_and_follows() {
        let mut m = menu(3, 116.0);
        m.step(true);
        assert_eq!(m.focus, Some(0));
        m.step(true);
        m.step(true);
        m.step(true);
        assert_eq!(m.focus, Some(2));
        m.step(false);
        assert_eq!(m.focus, Some(1));
        assert_eq!(m.vis(), 3);
        let mut m = menu(10, 2.0 * PAD + 3.0 * ITEM_H);
        assert_eq!(m.vis(), 3);
        for _ in 0..10 {
            m.step(true);
        }
        assert_eq!((m.focus, m.top), (Some(9), 7));
        m.scroll(-100);
        assert_eq!(m.top, 0);
        m.scroll(100);
        assert_eq!(m.top, 7);
    }

    fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
    }

    impl Host<u8> {
        /// With no place that keeps its press.
        fn raw_input(&mut self, events: &mut Vec<Event>) {
            self.raw_input_except(events, |_| false);
        }
    }

    fn host() -> Host<u8> {
        let menu = Menu { at: "card", items: vec![Item::new("play", "播放")], rect: Rect::from_min_size(Pos2::new(100.0, 100.0), SIZE), window: SCREEN.size(), focus: None, top: 0, target: 7 };
        Host { menu: Some(menu), ..Default::default() }
    }

    /// A primary press outside closes the menu; the press and its release go nowhere. Inside,
    /// they stay (the item click).
    #[test]
    fn primary_outside_dropped() {
        let mut h = host();
        let mut ev = vec![press(Pos2::new(150.0, 150.0), PointerButton::Primary, true)];
        h.raw_input(&mut ev);
        assert_eq!(ev.len(), 1);
        assert!(h.is_open());
        let mut ev = vec![press(Pos2::new(10.0, 10.0), PointerButton::Primary, true)];
        h.raw_input(&mut ev);
        assert!(ev.is_empty());
        assert!(!h.is_open());
        let mut ev = vec![press(Pos2::new(10.0, 10.0), PointerButton::Primary, false)];
        h.raw_input(&mut ev);
        assert!(ev.is_empty());
        let mut ev = vec![press(Pos2::new(10.0, 10.0), PointerButton::Primary, true)];
        h.raw_input(&mut ev);
        assert_eq!(ev.len(), 1, "no menu: input untouched");
    }

    /// A secondary press outside closes the menu and goes nowhere, nor does its release; the next
    /// one goes to the page. One inside goes nowhere and the menu stays. The window losing focus
    /// closes the menu.
    #[test]
    fn secondary_and_focus() {
        let click = |p| vec![press(p, PointerButton::Secondary, true), press(p, PointerButton::Secondary, false)];
        let (inside, outside) = (Pos2::new(150.0, 150.0), Pos2::new(10.0, 10.0));
        let mut h = host();
        let mut ev = click(inside);
        h.raw_input(&mut ev);
        assert!(ev.is_empty() && h.is_open());
        let mut ev = [click(outside), click(outside)].concat();
        h.raw_input(&mut ev);
        assert_eq!(ev, click(outside), "only the second click");
        assert!(!h.is_open());
        let mut h = host();
        h.raw_input(&mut vec![Event::WindowFocused(false)]);
        assert!(!h.is_open());
    }

    /// The release of a dropped press never came: the next click is whole.
    #[test]
    fn lost_release() {
        for b in [PointerButton::Primary, PointerButton::Secondary] {
            let mut h = host();
            let at = Pos2::new(10.0, 10.0);
            let mut ev = vec![press(at, b, true)];
            h.raw_input(&mut ev);
            assert!(ev.is_empty());
            let mut ev = vec![press(at, b, true), press(at, b, false)];
            h.raw_input(&mut ev);
            assert_eq!(ev.len(), 2, "{b:?}");
        }
    }

    /// A page that opens the menu on a right click, with a window button in its top right corner.
    struct Page {
        ctx: egui::Context,
        host: Host<u8>,
        window: Rect,
        picks: u32,
        /// Keys that the menu did not take.
        page_keys: usize,
        t: f64,
        clicks: u32,
        opens: u32,
        closes: u32,
    }

    const BUTTON: Rect = Rect { min: Pos2::new(1200.0, 0.0), max: Pos2::new(1280.0, 40.0) };

    impl Default for Page {
        fn default() -> Self {
            Page { ctx: Default::default(), host: Default::default(), window: SCREEN, picks: 0, page_keys: 0, t: 0.0, clicks: 0, opens: 0, closes: 0 }
        }
    }

    impl Page {
        fn frame(&mut self, mut events: Vec<Event>) {
            self.t += 0.05;
            self.host.raw_input_except(&mut events, |p| BUTTON.contains(p));
            let raw = egui::RawInput { screen_rect: Some(self.window), time: Some(self.t), events, ..Default::default() };
            let Page { ctx, host, window, picks, page_keys, clicks, opens, closes, .. } = self;
            let window = *window;
            let mut out = ctx.run_ui(raw, |ui| {
                *picks += u32::from(host.keys(ui.ctx(), true).is_some());
                *page_keys += ui.input(|i| i.events.iter().filter(|e| matches!(e, Event::Key { .. })).count());
                let page = ui.interact(window, egui::Id::unique("page"), Sense::click());
                *clicks += u32::from(page.clicked());
                *closes += u32::from(ui.interact(BUTTON, egui::Id::unique("close"), Sense::click()).clicked());
                if page.secondary_clicked() {
                    *opens += 1;
                    let at = page.interact_pointer_pos().unwrap();
                    host.open(ui.ctx(), "card", vec![Item::new("play", "播放")], at, window, false, 7);
                }
                host.draw(ui.ctx());
            });
            out.textures_delta.clear();
        }

        /// A click, 1 event in a frame. Gives (page clicks, menus opened, button clicks).
        fn click(&mut self, at: Pos2, button: PointerButton) -> (u32, u32, u32) {
            (self.clicks, self.opens, self.closes) = (0, 0, 0);
            for e in [Event::PointerMoved(at), press(at, button, true), press(at, button, false)] {
                self.frame(vec![e]);
            }
            (self.clicks, self.opens, self.closes)
        }
    }

    /// REQ-UX-073: a click outside the open menu, left or right, only closes it. The window
    /// button works at the first click. With no menu open, all of them do what they did.
    #[test]
    fn click_outside_only_closes() {
        use PointerButton::{Primary, Secondary};
        let (card, other) = (Pos2::new(100.0, 100.0), Pos2::new(700.0, 500.0));
        let mut p = Page::default();
        p.frame(Vec::new());
        for (at, button, open, closed) in [(other, Primary, (0, 0, 0), (1, 0, 0)), (other, Secondary, (0, 0, 0), (0, 1, 0)), (BUTTON.center(), Primary, (0, 0, 1), (0, 0, 1))] {
            assert_eq!(p.click(card, Secondary), (0, 1, 0));
            assert!(p.host.is_open());
            assert_eq!(p.click(at, button), open, "{at} {button:?}");
            assert!(!p.host.is_open(), "{at} {button:?}");
            assert_eq!(p.click(at, button), closed, "no menu: {at} {button:?}");
            p.host.close(Reason::Esc);
        }
    }

    /// REQ-UX-073 (5c): the menu stays while the window keeps its size, and closes in the first
    /// frame with another size, larger or smaller. The keys of that frame pick nothing and do not
    /// go to the page. A menu opened after it stays.
    #[test]
    fn resize_closes() {
        let card = Pos2::new(100.0, 100.0);
        let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let mut p = Page::default();
        p.frame(Vec::new());
        for size in [Vec2::new(1600.0, 900.0), Vec2::new(1280.0, 720.0), Vec2::new(1280.0, 700.0)] {
            assert_eq!(p.click(card, PointerButton::Secondary), (0, 1, 0));
            for _ in 0..5 {
                p.frame(Vec::new());
            }
            p.frame(vec![key(Key::ArrowDown)]);
            assert!(p.host.is_open(), "same size");
            p.window = Rect::from_min_size(Pos2::ZERO, size);
            p.frame(vec![key(Key::Enter)]);
            assert!(!p.host.is_open(), "{size}");
            assert_eq!((p.picks, p.page_keys), (0, 0), "{size}");
        }
        assert_eq!(Reason::Resize.name(), "resize");
    }

    /// The menu key and Shift+F10 open; F10 alone and Ctrl+Shift+F10 do not.
    #[test]
    fn open_keys() {
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        assert!(opens(Key::Menu, Modifiers::NONE));
        assert!(opens(Key::F10, shift));
        assert!(!opens(Key::F10, Modifiers::NONE));
        assert!(!opens(Key::F10, Modifiers { ctrl: true, ..shift }));
        assert!(!opens(Key::Enter, shift));
    }
}
