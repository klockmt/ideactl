use ideactl::hardware::fan::{FanControl, FanMode, HeatResponse, HeatState};
use ideactl::state::AppState;
use ideactl::ui::fan_detail::speed_pick;
use ideactl::ui::hints::{Context, Hint, hints_for, wrap_hints};
use ideactl::ui::lines::LABEL_WIDTH;
use ideactl::ui::model::{Action, Choice, Group, plain, runs};
use ideactl::ui::rows::rows_of;

fn choice(label: &str, active: Option<bool>) -> Choice {
    runs(label, active, "", |_| Ok(String::new()))
}

fn control(mode: FanMode, target: u32) -> FanControl {
    FanControl {
        mode,
        target,
        minimum: 1000,
        maximum: 4700,
        curve: Vec::new(),
        board_celsius: None,
        heat_response: HeatResponse::Fan,
        heat_state: HeatState::Normal,
    }
}

fn laptop_with(control: FanControl) -> AppState {
    AppState {
        fan_control: Some(control),
        ..AppState::default()
    }
}

fn keys(hints: &[Hint]) -> Vec<&'static str> {
    hints.iter().map(|hint| hint.key).collect()
}

fn two_groups() -> Vec<Group> {
    vec![
        Group {
            name: "Mode",
            choices: vec![
                choice("Lenovo automatic", Some(true)),
                choice("My automatic", Some(false)),
            ],
        },
        Group {
            name: "Care",
            choices: vec![plain("Clean the dust", "", Action::Clean)],
        },
    ]
}

mod rows {
    use super::*;

    #[test]
    fn names_each_group_on_its_first_row_and_leaves_one_gap_between_groups() {
        let rows = rows_of(&two_groups(), 0);
        let names: Vec<&str> = rows.iter().map(|row| row.name.trim()).collect();
        assert_eq!(names, ["Mode", "", "", "Care"]);
        let choices: Vec<Option<usize>> = rows.iter().map(|row| row.choice).collect();
        assert_eq!(choices, [Some(0), Some(1), None, Some(2)]);
        let choice_rows = rows.iter().filter(|row| row.choice.is_some());
        assert!(choice_rows.clone().all(|row| row.name.len() == LABEL_WIDTH));
    }

    #[test]
    fn marks_the_choice_in_use_and_highlights_only_the_cursor() {
        let rows = rows_of(&two_groups(), 1);
        assert_eq!(rows[0].text, "  ● Lenovo automatic");
        assert_eq!(rows[1].text, "› ○ My automatic");
        let highlighted: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.highlighted)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(highlighted, [1]);
    }

    #[test]
    fn a_plain_action_has_no_mark_so_its_label_lines_up_with_the_others() {
        let rows = rows_of(&two_groups(), 0);
        assert_eq!(rows[3].text, "    Clean the dust");
    }
}

mod hints {
    use super::*;

    #[test]
    fn the_overview_names_the_keys_that_open_blocks() {
        let hints = hints_for(Context::Overview);
        assert_eq!(keys(&hints), ["↑↓←→", "Enter", "1-5", "q"]);
    }

    #[test]
    fn a_block_without_choices_only_goes_back_and_quits() {
        let hints = hints_for(Context::Block {
            choices: false,
            speed_row: false,
        });
        assert_eq!(keys(&hints), ["Esc", "q"]);
    }

    #[test]
    fn the_speed_row_adds_the_keys_that_move_the_speed() {
        let hints = hints_for(Context::Block {
            choices: true,
            speed_row: true,
        });
        assert_eq!(keys(&hints), ["←→", "↑↓", "Enter", "Esc", "q"]);
    }

    #[test]
    fn the_question_names_its_two_answers() {
        let hints = hints_for(Context::Question);
        let meanings: Vec<&str> = hints.iter().map(|hint| hint.meaning).collect();
        assert_eq!(meanings, ["starts", "cancels", "quits"]);
    }

    #[test]
    fn a_running_cleaning_says_how_to_stop_it() {
        let hints = hints_for(Context::Cleaning);
        assert!(hints.iter().any(|hint| hint.meaning == "stops cleaning"));
        assert!(!hints.iter().any(|hint| hint.key == "Enter"));
    }

    #[test]
    fn the_editor_lists_its_own_keys() {
        let hints = hints_for(Context::Editor);
        assert_eq!(keys(&hints), ["↑↓", "Tab", "←→", "Enter", "Esc", "q"]);
    }

    #[test]
    fn the_editor_keys_fit_one_footer_row_at_80_columns() {
        // The footer keeps two columns on each side free of keys: 80 minus that is 78.
        let lines = wrap_hints(&hints_for(Context::Editor), 78);
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn a_narrow_footer_breaks_between_hints_and_never_inside_one() {
        let hints = [
            hint("Esc", "cancels"),
            hint("q", "quits"),
            hint("Enter", "saves and uses it"),
        ];
        let lines = wrap_hints(&hints, 20);
        let shown: Vec<Vec<&str>> = lines.iter().map(|line| keys(line)).collect();
        assert_eq!(shown, [vec!["Esc"], vec!["q"], vec!["Enter"]]);
    }

    #[test]
    fn a_footer_packs_as_many_hints_as_fit_on_a_line() {
        let hints = [
            hint("Esc", "cancels"),
            hint("q", "quits"),
            hint("Enter", "saves and uses it"),
        ];
        let lines = wrap_hints(&hints, 30);
        let shown: Vec<Vec<&str>> = lines.iter().map(|line| keys(line)).collect();
        assert_eq!(shown, [vec!["Esc", "q"], vec!["Enter"]]);
    }

    #[test]
    fn no_hints_means_no_footer_lines() {
        assert!(wrap_hints(&[], 10).is_empty());
    }

    fn hint(key: &'static str, meaning: &'static str) -> Hint {
        Hint { key, meaning }
    }
}

mod speed {
    use super::*;

    #[test]
    fn there_is_no_speed_row_without_the_kernel_module() {
        assert!(speed_pick(&AppState::default(), None).is_none());
    }

    #[test]
    fn the_row_starts_on_the_middle_speed_when_none_is_held() {
        let pick = speed_pick(&laptop_with(control(FanMode::Automatic, 0)), None).unwrap();
        assert_eq!(
            pick.speeds,
            [1000, 1200, 1800, 2200, 2500, 3000, 3500, 4000, 4500, 4700]
        );
        assert_eq!(pick.speeds[pick.index], 3000);
    }

    #[test]
    fn the_row_starts_on_the_held_speed() {
        let state = laptop_with(control(FanMode::Held, 2200));
        let pick = speed_pick(&state, None).unwrap();
        assert_eq!(pick.speeds[pick.index], 2200);
    }

    #[test]
    fn the_speeds_stay_inside_the_range_of_the_module() {
        let narrow = FanControl {
            minimum: 2000,
            maximum: 4000,
            ..control(FanMode::Automatic, 0)
        };
        let pick = speed_pick(&laptop_with(narrow), None).unwrap();
        assert_eq!(pick.speeds, [2200, 2500, 3000, 3500, 4000]);
        assert_eq!(pick.speeds[pick.index], 3000);
    }

    #[test]
    fn a_picked_speed_past_the_last_one_stops_at_the_last() {
        let state = laptop_with(control(FanMode::Automatic, 0));
        let pick = speed_pick(&state, Some(99)).unwrap();
        assert_eq!(pick.index, pick.speeds.len() - 1);
    }

    #[test]
    fn a_held_choice_carries_its_speed_as_its_action() {
        let state = laptop_with(control(FanMode::Automatic, 0));
        let detail =
            ideactl::ui::details::detail_of(ideactl::ui::blocks::Block::Fan, &state, Some(0));
        let hold = detail
            .choices()
            .into_iter()
            .find(|choice| choice.label == "← 1000 rpm →")
            .expect("a hold row");
        assert!(matches!(hold.action, Action::Hold(1000)));
    }
}
