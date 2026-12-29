use super::blocks::{Block, COLUMNS, summary_of};
use super::footer::Footer;
use super::hints::hints_for;
use super::model::Group;
use super::opened::{Opened, framed};
use super::panel::{Key, News, Panel};
use super::rows::{Row, rows_of};
use super::styled::{row_spans, spans};
use crate::state::AppState;
use crate::system::ports::Ports;
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::Arc;

/// Below this width the two columns would cut their text, so the blocks go one under the other.
const TWO_COLUMNS_WIDTH: u16 = 76;
const PAGE_ROWS: f64 = 5.0;

/// The terminal's own palette, so the panel follows its light or dark theme.
pub fn options() -> AppOptions {
    AppOptions {
        tab_focus: false,
        focus_on_click: false,
        copy_on_select: false,
        ..AppOptions::default().with_theme(Theme::terminal())
    }
}

/// Puts the panel on the app and starts it. It lives as long as the app.
pub fn show_panel(app: &App, ports: Ports) {
    let proxy = app.proxy();
    // The queue only refuses news when the app is ending, and then nobody would see them.
    let outbox = move |news| {
        let _ = proxy.send(Parcel(Cell::new(Some(news))));
    };
    let panel = Panel::start(ports, Arc::new(outbox));
    let screen = Rc::new(Screen::new(app, panel));
    screen.listen(app);
    screen.draw();
}

/// Handlers only borrow a message, and news are used up when they are applied.
struct Parcel(Cell<Option<News>>);

struct Screen {
    app: App,
    panel: RefCell<Panel>,
    model: Text,
    scroll: ScrollBox,
    overview: View,
    columns: Vec<View>,
    summaries: Vec<Summary>,
    opened: Opened,
    /// One per line of the choice list, kept between drawings.
    slots: RefCell<Vec<RowSlot>>,
    footer: Footer,
    /// What the last drawing showed: whether a block was open, and which one was selected.
    shown: Cell<Option<(bool, Block)>>,
    /// The overview is back but has no layout yet, so the selected block cannot be scrolled to.
    reveals_selected: Cell<bool>,
}

struct Summary {
    block: Block,
    frame: View,
    lines: Text,
}

/// One line of the choice list, with the choice it shows and the mouse press that chooses it.
struct RowSlot {
    view: View,
    text: Text,
    choice: Rc<Cell<Option<usize>>>,
}

impl Screen {
    fn new(app: &App, panel: Panel) -> Self {
        let screen = Self {
            app: app.clone(),
            panel: RefCell::new(panel),
            model: Text::new(app, ""),
            scroll: ScrollBox::new(app).grow(1.0),
            overview: View::new(app),
            columns: COLUMNS.iter().map(|_| View::new(app).column()).collect(),
            summaries: Block::ALL.map(|block| Summary::new(app, block)).into(),
            opened: Opened::new(app),
            slots: RefCell::default(),
            footer: Footer::new(app),
            shown: Cell::new(None),
            reveals_selected: Cell::new(false),
        };
        screen.place();
        screen
    }

    fn place(&self) {
        let app = &self.app;
        app.root()
            .child(&self.header())
            .child(&self.scroll)
            .child(&self.footer.view);
        self.place_columns();
        self.scroll.child(&self.overview).child(&self.opened.view);
    }

    /// The title and the model, and a row for the warning of a dry run.
    fn header(&self) -> View {
        let (app, theme) = (&self.app, self.app.theme());
        let title = View::new(app)
            .row()
            .gap(2)
            .child(&Text::new(app, "ideactl").fg(theme.accent).bold())
            .child(&self.model);
        let header = View::new(app)
            .column()
            .shrink(0.0)
            .padding_x(1)
            .child(&title);
        if self.panel.borrow().dry_run() {
            let warning = Text::new(app, "DRY_RUN: nothing will be changed").fg(theme.warning);
            header.add(&warning);
        }
        header
    }

    fn place_columns(&self) {
        for (column, blocks) in self.columns.iter().zip(COLUMNS) {
            for summary in self
                .summaries
                .iter()
                .filter(|summary| blocks.contains(&summary.block))
            {
                column.add(&summary.frame);
            }
            self.overview.add(column);
        }
    }

    fn listen(self: &Rc<Self>, app: &App) {
        for summary in &self.summaries {
            let block = summary.block;
            self.on_press(&summary.frame, move |panel| panel.open(block));
        }
        self.listen_app(app);
    }

    fn listen_app(self: &Rc<Self>, app: &App) {
        self.listen_input(app);
        let screen = Rc::clone(self);
        app.on_resize(move |_, _, _| screen.draw());
        let screen = Rc::clone(self);
        app.on_layout_changed(move |cx, _, _| {
            if screen.reveals_selected.take() {
                // Deferred: until this frame ends, the scroll range is still the one of the closed
                // block.
                let screen = Rc::clone(&screen);
                cx.app().defer(move |_| screen.scroll_to_selected());
            }
        });
    }

    fn listen_input(self: &Rc<Self>, app: &App) {
        let screen = Rc::clone(self);
        app.on_key(move |cx, key| screen.key(cx, key));
        let screen = Rc::clone(self);
        app.on_message(move |_, Parcel(news)| {
            if let Some(news) = news.take() {
                screen.change(|panel| panel.receive(news));
            }
        });
    }

    fn on_press(self: &Rc<Self>, target: &impl Widget, action: impl Fn(&mut Panel) + 'static) {
        let screen = Rc::downgrade(self);
        target.on_mouse(move |_, event| {
            let pressed = event.kind == MouseEventKind::Down(MouseButton::Left);
            if let (true, Some(screen)) = (pressed, screen.upgrade()) {
                screen.change(&action);
            }
        });
    }

    fn key(self: &Rc<Self>, cx: &mut Cx<'_>, event: &KeyEvent) {
        let key = match event.code {
            KeyCode::PageUp => return drop(self.scroll.scroll_by(0.0, -PAGE_ROWS)),
            KeyCode::PageDown => return drop(self.scroll.scroll_by(0.0, PAGE_ROWS)),
            KeyCode::Up => Key::Up,
            KeyCode::Down => Key::Down,
            KeyCode::Left => Key::Left,
            KeyCode::Right => Key::Right,
            KeyCode::Tab => Key::Tab,
            KeyCode::Enter => Key::Enter,
            KeyCode::Escape => Key::Escape,
            KeyCode::Char(character) => Key::Char(character),
            _ => return,
        };
        let answer = self.panel.borrow_mut().press(key);
        self.draw();
        if answer == ControlFlow::Break(()) {
            cx.quit();
        }
    }

    fn change(self: &Rc<Self>, action: impl FnOnce(&mut Panel)) {
        action(&mut self.panel.borrow_mut());
        self.draw();
    }

    fn draw(self: &Rc<Self>) {
        let panel = self.panel.borrow();
        self.model.set_text(
            panel
                .state
                .machine
                .as_ref()
                .map_or("", |machine| &machine.model),
        );
        self.overview.visible(!panel.opened);
        self.opened.view.visible(panel.opened);
        if panel.opened {
            self.draw_opened(&panel);
        } else {
            self.draw_overview(&panel);
        }
        self.footer
            .draw(panel.message.as_ref(), &hints_for(panel.context()));
        self.follow_selection((panel.opened, panel.selected));
    }

    fn draw_overview(&self, panel: &Panel) {
        self.set_column_layout();
        let theme = self.app.theme();
        for summary in &self.summaries {
            let selected = summary.block == panel.selected;
            summary.draw(selected, &panel.state, theme);
        }
    }

    fn set_column_layout(&self) {
        let wide = self.app.size().0 >= TWO_COLUMNS_WIDTH;
        self.overview.direction(if wide {
            FlexDirection::Row
        } else {
            FlexDirection::Column
        });
        for column in &self.columns {
            column.width(Length::percent(if wide { 50.0 } else { 100.0 }));
        }
    }

    fn draw_opened(self: &Rc<Self>, panel: &Panel) {
        let detail = panel.detail();
        let opened = &self.opened;
        opened.view.title(panel.title());
        opened.readings.set_text(spans(&detail.readings));
        let asking = !detail.question.is_empty();
        opened.question.set_text(spans(&detail.question));
        opened.question.visible(asking);
        let choices = detail.choices();
        let cursor = panel.cursor_in(&choices);
        let below = !asking && !detail.groups.is_empty();
        opened.readings.padding_edge(Edge::Bottom, u16::from(below));
        opened.rows.visible(below);
        self.draw_rows(&detail.groups, cursor);
        let note = choices.get(cursor).map_or("", |choice| choice.note);
        opened.note.set_text(note);
        opened.note_box.visible(!asking && !choices.is_empty());
        opened.after.set_text(spans(&detail.after));
        opened.after.visible(!detail.after.is_empty());
    }

    /// Keeps one row per line of the choice list, and fills them in.
    fn draw_rows(self: &Rc<Self>, groups: &[Group], cursor: usize) {
        let rows = rows_of(groups, cursor);
        self.match_slots(rows.len());
        let theme = self.app.theme();
        for (slot, row) in self.slots.borrow().iter().zip(&rows) {
            slot.show(row, theme);
        }
    }

    fn match_slots(self: &Rc<Self>, count: usize) {
        let mut slots = self.slots.borrow_mut();
        while slots.len() > count {
            slots.pop().inspect(|slot| slot.view.detach());
        }
        while slots.len() < count {
            let slot = self.new_slot();
            self.opened.rows.add(&slot.view);
            slots.push(slot);
        }
    }

    fn new_slot(self: &Rc<Self>) -> RowSlot {
        let text = Text::new(&self.app, "");
        let view = View::new(&self.app).row().child(&text);
        let choice = Rc::new(Cell::new(None));
        let target = Rc::clone(&choice);
        self.on_press(&view, move |panel| {
            if let Some(index) = target.get() {
                panel.choose(index);
            }
        });
        RowSlot { view, text, choice }
    }

    /// Scrolls only when the selection moved: the values redraw every second, and the user may have
    /// scrolled away meanwhile.
    fn follow_selection(&self, now: (bool, Block)) {
        let before = self.shown.replace(Some(now));
        if before == Some(now) {
            return;
        }
        match (before, now) {
            (_, (true, _)) => drop(self.scroll.scroll_to(0.0, 0.0)),
            (Some((true, _)), _) => self.reveals_selected.set(true),
            _ => self.scroll_to_selected(),
        }
    }

    fn scroll_to_selected(&self) {
        let selected = self.panel.borrow().selected;
        if let Some(summary) = self
            .summaries
            .iter()
            .find(|summary| summary.block == selected)
        {
            self.scroll.scroll_into_view(&summary.frame);
        }
    }
}

impl Summary {
    fn new(app: &App, block: Block) -> Self {
        let number = Block::ALL
            .iter()
            .position(|&known| known == block)
            .unwrap_or(0)
            + 1;
        let lines = Text::new(app, "");
        Self {
            block,
            frame: framed(app)
                .title(summary_title(number, block.name()))
                .child(&lines),
            lines,
        }
    }

    /// The selected block has a heavy border in the accent. Its shape changes, so it also shows
    /// without its color; nothing else moves.
    fn draw(&self, selected: bool, state: &AppState, theme: Theme) {
        let (border, color) = if selected {
            (BorderStyle::Heavy, theme.accent)
        } else {
            (BorderStyle::Rounded, theme.muted)
        };
        self.frame.border(border).border_color(color);
        self.lines.set_text(spans(&summary_of(self.block, state)));
    }
}

impl RowSlot {
    fn show(&self, row: &Row, theme: Theme) {
        self.choice.set(row.choice);
        let background = if row.highlighted {
            theme.accent
        } else {
            Color::TRANSPARENT
        };
        self.view.bg(background);
        self.text.set_text(row_spans(row, theme));
    }
}

/// The number and name of a block in its frame.
fn summary_title(number: usize, name: &str) -> String {
    format!(" {number} {name} ")
}
