use crate::fakes::FakeMachine;
use crate::terminal::*;
use ideactl::hardware::fan::FAN_HELPER;
use opentui::style::Color;
use opentui::theme::Theme;

mod cleaning {
    use super::*;

    fn open_fan(laptop: &FakeMachine) -> Terminal {
        let terminal = Terminal::show(laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        terminal.press(&["4"]);
        terminal.see("Clean the dust");
        terminal.press(&["enter"]);
        terminal.see("Clean the dust for 1 minute?");
        terminal
    }

    #[test]
    fn leaves_a_blank_row_between_the_readings_and_the_question() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4", "down", "down", "down", "down", "down", "down", "enter"]);
        let frame = terminal.see("Clean the dust for 1 minute?");
        let question = row_of(&frame, "Clean the dust for 1 minute?");
        let readings = row_of(&frame, "Board");
        assert_eq!(question, readings + 2, "{frame}");
        let blank = frame.lines().nth(readings as usize + 1).expect("a row");
        assert!(
            blank.trim_matches(|c| c == '│' || c == ' ').is_empty(),
            "{frame}"
        );
    }

    #[test]
    fn asks_first_and_esc_at_the_question_starts_nothing() {
        let laptop = fake_laptop();
        let terminal = open_fan(&laptop);
        terminal.press(&["escape"]);
        terminal.see("Esc goes back");
        assert_eq!(laptop.commands.streams().len(), 1);
    }

    #[test]
    fn counts_down_and_esc_cancels_it_without_leaving_the_block() {
        let laptop = fake_laptop();
        let terminal = open_fan(&laptop);
        terminal.press(&["enter"]);
        terminal.until(|| laptop.commands.streams().len() == 2);
        last_stream(&laptop).emit("59");
        terminal.see("Cleaning, 59 s left");
        terminal.press(&["escape"]);
        assert_eq!(last_stream(&laptop).sent(), ["cancel"]);
        last_stream(&laptop).finish(0, "");
        assert_shows(
            &terminal.see("Cleaning cancelled"),
            &["Mode       Automatic"],
        );
    }

    #[test]
    fn says_what_the_cleaning_needs_before_it_is_chosen() {
        let laptop = laptop_with_module("curve", "1800", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       My automatic");
        terminal.press(&["4", "down", "down", "down", "down", "down"]);
        terminal.see("›   Clean the dust");
        terminal.see("Needs Lenovo automatic and a CPU below 70 °C.");
    }

    #[test]
    fn asks_inside_the_block_and_drops_the_choices_until_answered() {
        let laptop = fake_laptop();
        let terminal = open_fan(&laptop);
        let frame = terminal.see("Clean the dust for 1 minute?");
        assert!(!frame.contains("Care"), "{frame}");
        assert_shows(&frame, &["The fan gets loud"]);
    }
}

mod fan_control {
    use super::*;

    #[test]
    fn names_the_choice_group_follow_so_the_reading_can_keep_its_mode() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4"]);
        let frame = terminal.see("› ● Lenovo automatic");
        let group = frame.lines().find(|line| line.contains("Follow")).unwrap();
        assert!(group.contains("● Lenovo automatic"), "{group}");
    }

    #[test]
    fn offers_the_automatics_one_speed_row_and_the_two_answers_to_heat() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4"]);
        let frame = terminal.see("› ● Lenovo automatic");
        assert_shows(
            &frame,
            &[
                "○ My automatic",
                "Change my automatic",
                "Hold speed",
                "○ ← 3000 rpm →",
                "● Raise the fan",
                "○ Slow the CPU",
                "Clean the dust for 1 minute",
            ],
        );
        terminal.press(&["down"]);
        terminal.see("› ○ My automatic");
        terminal.press(&["enter"]);
        terminal.see("Fan on your automatic");
        terminal.press(&["down", "down"]);
        terminal.see("› ○ ← 3000 rpm →");
        terminal.press(&["left"; 5]);
        terminal.see("› ○ ← 1000 rpm →");
        terminal.press(&["enter"]);
        terminal.see("Fan held at 1000 rpm");
        let calls = laptop.commands.calls();
        assert!(calls.contains(&format!("pkexec {FAN_HELPER} curve")));
        assert!(calls.contains(&format!("pkexec {FAN_HELPER} target 1000")));
    }

    #[test]
    fn a_click_on_the_speed_row_holds_the_speed_it_shows() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4", "down", "down", "down", "left", "left"]);
        terminal.see("2200 rpm");
        terminal.press(&["up", "up", "up"]);
        terminal.see("› ● Lenovo automatic");
        let frame = terminal.see("2200 rpm");
        let row = frame
            .lines()
            .position(|line| line.contains("2200 rpm"))
            .unwrap();
        terminal.0.click(45, u16::try_from(row).unwrap());
        terminal.see("Fan held at 2200 rpm");
        assert!(
            laptop
                .commands
                .calls()
                .contains(&format!("pkexec {FAN_HELPER} target 2200"))
        );
    }

    #[test]
    fn changes_the_table_and_uses_it_or_leaves_it_alone() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Lenovo automatic");
        terminal.press(&["4"]);
        terminal.see("› ● Lenovo automatic");
        terminal.press(&["down", "down"]);
        terminal.see("›   Change my automatic");
        terminal.press(&["enter"]);
        terminal.see("[65 °C");
        terminal.press(&["left"]);
        terminal.see("[64 °C");
        terminal.press(&["escape"]);
        terminal.see("›   Change my automatic");
        assert!(!laptop.commands.called("curve"));
        terminal.press(&["enter"]);
        terminal.see("[65 °C");
        terminal.press(&["left"]);
        terminal.see("[64 °C");
        terminal.press(&["enter"]);
        terminal.see("Fan on your automatic");
        let table = TABLE.replace("1000:65", "1000:64");
        assert!(
            laptop
                .commands
                .calls()
                .contains(&format!("pkexec {FAN_HELPER} curve {table}"))
        );
    }

    #[test]
    fn shows_what_the_fan_is_doing_and_the_reaction_to_heat() {
        let held = laptop_with_module("held", "3500", "hot");
        let frame = Terminal::show(&held).see("Hot, raising the fan");
        assert_shows(&frame, &["Held at 3500 rpm"]);
        let stopped = laptop_with_module("curve", "0", "normal");
        Terminal::show(&stopped).see("My automatic, stopped");
    }

    #[test]
    fn reads_the_speed_from_the_module_without_the_root_helper() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        Terminal::show(&laptop).see("Speed      ━━━━──── 2100 rpm");
        assert!(laptop.commands.streams().is_empty());
    }

    #[test]
    fn marks_the_level_the_fan_is_on_now_in_the_table() {
        let laptop = laptop_with_module("curve", "1800", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("My automatic, 1800 rpm");
        terminal.press(&["4", "down", "enter"]);
        let frame = terminal.see("in use");
        let row = frame.lines().find(|line| line.contains("in use")).unwrap();
        assert!(row.contains("1800 rpm"), "{row}");
    }

    #[test]
    fn the_in_use_mark_shows_in_a_50_column_panel() {
        let laptop = laptop_with_module("curve", "1800", "normal");
        let terminal = Terminal::show_in(&laptop, 50, 24);
        terminal.see("My automatic, 1800 rpm");
        terminal.press(&["4", "down", "enter"]);
        terminal.see("Fan: change my automatic");
        let frame = terminal.see("in use");
        let row = frame.lines().find(|line| line.contains("in use")).unwrap();
        assert!(row.contains("● in use"), "{row}");
    }

    #[test]
    fn marks_the_level_the_table_asks_for_not_the_one_measured() {
        let laptop = laptop_with_module("curve", "2200", "normal");
        laptop.files.put(
            &format!("{MODULE}/curve"),
            "1000:65:46 2200:70:48 4700:84:56",
        );
        laptop.files.put(&format!("{MODULE}/fan1_input"), "1300\n");
        let terminal = Terminal::show(&laptop);
        terminal.see("My automatic, 2200 rpm");
        terminal.press(&["4", "down", "enter"]);
        let frame = terminal.see("in use");
        let row = frame.lines().find(|line| line.contains("in use")).unwrap();
        assert!(row.contains("2200 rpm"), "{row}");
    }

    #[test]
    fn marks_no_level_while_the_table_asks_for_no_speed() {
        let laptop = laptop_with_module("curve", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("My automatic, stopped");
        terminal.press(&["4", "down", "enter"]);
        terminal.see("Fan: change my automatic");
        assert!(!terminal.0.text().contains("in use"));
    }

    #[test]
    fn brackets_the_chosen_cell_and_highlights_it_in_the_accent() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4", "down", "down", "enter"]);
        let frame = terminal.see("[65 °C]");
        let row = row_of(&frame, "[65 °C]");
        let column = column_in(&frame, row, "[65 °C]");
        let capture = terminal.0.render();
        let cell = capture.cell(column, row).unwrap();
        assert_eq!(cell.bg, Theme::terminal().accent);
        assert_eq!(cell.fg, Color::BLACK);
    }

    #[test]
    fn opens_the_table_under_a_title_that_says_it_edits() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4", "down", "down", "enter"]);
        assert_shows(
            &terminal.see("Fan: change my automatic"),
            &["Enter applies", "↑↓ level"],
        );
    }
}
