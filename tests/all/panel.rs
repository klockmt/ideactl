use crate::fakes::FakeMachine;
use ideactl::hardware::fan::{FanControl, FanMode, HeatResponse, HeatState};
use ideactl::state::AppState;
use ideactl::ui::lines::Line;
use ideactl::ui::panel::{Key, News, Outbox, Panel};
use std::sync::Arc;

/// A panel on the fake machine whose state is set by the test, not by the monitor.
fn panel_with(laptop: &FakeMachine, state: AppState) -> Panel {
    let outbox: Outbox = Arc::new(|_: News| {});
    let mut panel = Panel::start(laptop.ports(), outbox);
    panel.state = state;
    panel
}

/// A fan the module controls in Lenovo's automatic mode, and a dust cleaning the helper can run.
fn fan_state() -> AppState {
    AppState {
        fan_control: Some(FanControl {
            mode: FanMode::Automatic,
            target: 0,
            minimum: 1000,
            maximum: 4700,
            curve: Vec::new(),
            board_celsius: None,
            heat_response: HeatResponse::Fan,
            heat_state: HeatState::Normal,
        }),
        can_clean: true,
        ..AppState::default()
    }
}

/// Sends a key and checks that the panel keeps running: `q` is the only key that stops it.
fn press(panel: &mut Panel, key: Key) {
    assert!(panel.press(key).is_continue(), "{key:?} stopped the panel");
}

mod cleaning {
    use super::*;

    #[test]
    fn enter_on_the_question_starts_the_cleaning_even_when_the_choices_changed() {
        let laptop = FakeMachine::default();
        let mut panel = panel_with(&laptop, fan_state());
        press(&mut panel, Key::Char('4'));
        for _ in 0..6 {
            press(&mut panel, Key::Down);
        }
        press(&mut panel, Key::Enter);
        assert!(!panel.detail().question.is_empty(), "the question is asked");
        panel.state.fan_control = None;
        press(&mut panel, Key::Enter);
        let message = panel.message.as_ref().map(Line::text);
        assert_eq!(message.as_deref(), Some("Cleaning. Esc stops it."));
    }
}
