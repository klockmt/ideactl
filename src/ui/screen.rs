use super::blocks::{Block, COLUMNS, summary_of};
use super::details::Choice;
use super::lines::{Line, Tone, line};
use super::panel::{Key, News, Panel};
use crate::system::ports::Ports;
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::Arc;

/// Below this width the two columns would cut their text, so the blocks go one under the other.
const TWO_COLUMNS_WIDTH: u16 = 76;
const PAGE_ROWS: f64 = 5.0;

const OVERVIEW_HELP: &str = "arrows move   Enter opens   1-5 open directly   q quits";
const DETAIL_HELP: &str = "arrows move   Enter applies   Esc goes back   q quits";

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
    opened: View,
    choices: View,
    labels: RefCell<Vec<Text>>,
    lines: Text,
    footer: Text,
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

impl Screen {
    fn new(app: &App, panel: Panel) -> Self {
        let summaries = Block::ALL
            .map(|block| Summary::new(app, block))
            .into_iter()
            .collect();
        let screen = Self {
            app: app.clone(),
            panel: RefCell::new(panel),
            model: Text::new(app, ""),
            scroll: ScrollBox::new(app).grow(1.0),
            overview: View::new(app),
            columns: COLUMNS.iter().map(|_| View::new(app).column()).collect(),
            summaries,
            opened: framed(app).border_color(app.theme().accent).visible(false),
            // An empty row between the choices and the lines below.
            choices: View::new(app).column().padding_edge(Edge::Bottom, 1),
            labels: RefCell::default(),
            lines: Text::new(app, ""),
            footer: Text::new(app, ""),
            shown: Cell::new(None),
            reveals_selected: Cell::new(false),
        };
        screen.place();
        screen
    }

    fn place(&self) {
        let (app, theme) = (&self.app, self.app.theme());
        let header = View::new(app).row().shrink(0.0).padding_x(1).gap(2);
        header
            .child(&Text::new(app, "ideactl").fg(theme.accent))
            .child(&self.model);
        if self.panel.borrow().dry_run() {
            let warning = Text::new(app, "DRY_RUN: nothing will be changed").fg(theme.warning);
            header.add(&warning);
        }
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
        self.opened.child(&self.choices).child(&self.lines);
        self.scroll.child(&self.overview).child(&self.opened);
        let footer = View::new(app).shrink(0.0).padding_x(1).child(&self.footer);
        app.root().child(&header).child(&self.scroll).child(&footer);
    }

    fn listen(self: &Rc<Self>, app: &App) {
        for summary in &self.summaries {
            let block = summary.block;
            self.on_press(&summary.frame, move |panel| panel.open(block));
        }
        let screen = Rc::clone(self);
        app.on_key(move |cx, key| screen.key(cx, key));
        let screen = Rc::clone(self);
        app.on_message(move |_, Parcel(news)| {
            if let Some(news) = news.take() {
                screen.change(|panel| panel.receive(news));
            }
        });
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
        self.opened.visible(panel.opened);
        if panel.opened {
            self.draw_opened(&panel);
        } else {
            self.draw_overview(&panel);
        }
        let help = if panel.opened {
            DETAIL_HELP
        } else {
            OVERVIEW_HELP
        };
        let help = line(help, Tone::Muted);
        self.footer.set_text(spans(std::slice::from_ref(
            panel.message.as_ref().unwrap_or(&help),
        )));
        self.follow_selection((panel.opened, panel.selected));
    }

    fn draw_overview(&self, panel: &Panel) {
        let wide = self.app.size().0 >= TWO_COLUMNS_WIDTH;
        self.overview.direction(if wide {
            FlexDirection::Row
        } else {
            FlexDirection::Column
        });
        for column in &self.columns {
            column.width(Length::percent(if wide { 50.0 } else { 100.0 }));
        }
        let theme = self.app.theme();
        for Summary {
            block,
            frame,
            lines,
        } in &self.summaries
        {
            frame.border_color(if *block == panel.selected {
                theme.accent
            } else {
                theme.muted
            });
            lines.set_text(spans(&summary_of(*block, &panel.state)));
        }
    }

    fn draw_opened(self: &Rc<Self>, panel: &Panel) {
        let detail = panel.detail();
        self.opened.title(format!(" {} ", panel.selected.name()));
        self.match_labels(detail.choices.len());
        let cursor = panel.cursor_in(&detail.choices);
        for (index, (label, choice)) in self.labels.borrow().iter().zip(&detail.choices).enumerate()
        {
            let current = index == cursor;
            let theme = self.app.theme();
            label.set_text(choice_text(choice, current));
            label.fg(if current {
                theme.accent
            } else {
                theme.foreground
            });
        }
        self.choices.visible(!detail.choices.is_empty());
        self.lines.set_text(spans(&detail.lines));
    }

    /// Keeps one label per choice.
    fn match_labels(self: &Rc<Self>, count: usize) {
        let mut labels = self.labels.borrow_mut();
        while labels.len() > count {
            labels.pop().inspect(Widget::detach);
        }
        for index in labels.len()..count {
            let label = Text::new(&self.app, "");
            self.on_press(&label, move |panel| panel.choose(index));
            self.choices.add(&label);
            labels.push(label);
        }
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
        let title = format!(" {number} {} ", block.name());
        Self {
            block,
            frame: framed(app).title(title).child(&lines),
            lines,
        }
    }
}

fn framed(app: &App) -> View {
    View::new(app)
        .column()
        .border(BorderStyle::Rounded)
        .padding_x(1)
        .shrink(0.0)
}

fn choice_text(choice: &Choice, current: bool) -> String {
    let mark = match choice.active {
        None => "",
        Some(true) => "● ",
        Some(false) => "○ ",
    };
    format!("{} {mark}{}", if current { "›" } else { " " }, choice.label)
}

fn spans(lines: &[Line]) -> Vec<Span<'static>> {
    let theme = Theme::terminal();
    let color = |tone| match tone {
        Tone::Normal => theme.foreground,
        Tone::Muted => theme.muted,
        Tone::Good => theme.success,
        Tone::Attention => theme.warning,
    };
    let rows = lines
        .iter()
        .enumerate()
        .map(|(index, Line { text, tone })| {
            let separator = if index == 0 { "" } else { "\n" };
            Span::styled(format!("{separator}{text}"), Style::new().fg(color(*tone)))
        });
    rows.collect()
}
