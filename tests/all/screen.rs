use crate::fakes::FakeMachine;
use crate::terminal::*;
use opentui::style::{Attributes, Color};
use opentui::theme::Theme;
use std::time::Duration;

mod main_screen {
    use super::*;

    #[test]
    fn shows_the_five_blocks_in_80x24() {
        let laptop = fake_laptop();
        let frame = Terminal::show(&laptop).see("QBCN32WW is out");
        assert_shows(
            &frame,
            &[
                "IdeaPad Slim 3 15ARP10",
                "1 Performance",
                "Profile    Balanced",
                "CPU        ━━━━──── 47 °C",
                "2 Health",
                "Battery    OK, 101 %",
                "3 Battery",
                "Charge     ━━━━━━━━ 97 %",
                "State      Full",
                "4 Fan",
                "5 Firmware",
                "Installed  QBCN29WW",
                "q quits",
            ],
        );
    }

    #[test]
    fn follows_the_fan_speed() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        last_stream(&laptop).emit("2100");
        terminal.see("Speed      ━━━━──── 2100 rpm");
    }

    #[test]
    fn keeps_the_other_blocks_when_the_machine_offers_little() {
        let machine = FakeMachine::default();
        let terminal = Terminal::show(&machine);
        let frame = terminal.see("TuneD is not running");
        assert!(!frame.contains("automatic"), "{frame}");
        assert_shows(&frame, &["5 Firmware"]);
        assert!(!terminal.see("could not check").contains("up to date"));
    }

    #[test]
    fn shows_the_reason_when_the_fan_helper_is_refused() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        last_stream(&laptop).finish(127, "Not authorized\n");
        assert_shows(&terminal.see("Not authorized"), &["4 Fan"]);
    }

    #[test]
    fn stops_the_fan_helper_when_it_closes() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.until(|| laptop.commands.streams().len() == 1);
        drop(terminal);
        assert!(last_stream(&laptop).is_closed());
    }

    #[test]
    fn quits_with_q() {
        let terminal = Terminal::show(&fake_laptop());
        assert!(!terminal.0.app().is_quitting());
        terminal.press(&["q"]);
        assert!(terminal.0.app().is_quitting());
    }

    #[test]
    fn fits_the_fan_block_with_its_choices_and_note_in_80x24() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4"]);
        let frame = terminal.see("Lenovo's own table sets the speed.");
        assert_shows(
            &frame,
            &[
                "╭─ Fan",
                "Hold speed",
                "When hot",
                "Care",
                "Clean the dust for 1 minute",
                "q quits",
            ],
        );
        assert!(frame.contains("╰"), "{frame}");
    }

    #[test]
    fn draws_the_selected_block_with_a_heavy_border_and_no_marker_in_its_title() {
        let terminal = Terminal::show(&fake_laptop());
        let frame = terminal.see("1 Performance");
        assert_shows(&frame, &["┏━ 1 Performance", "╭─ 2 Health", "╭─ 3 Battery"]);
        assert!(!frame.contains('›'), "{frame}");
    }
}

mod open_block {
    use super::*;

    #[test]
    fn switches_the_profile_with_the_arrows_and_enter() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("Profile    Balanced");
        terminal.press(&["enter"]);
        assert_shows(&terminal.see("Kernel-comp"), &["› ● Balanced"]);
        terminal.press(&["down"]);
        terminal.see("› ○ Gaming-mode");
        terminal.press(&["enter"]);
        terminal.see("Profile set to Gaming-mode");
        assert!(
            laptop
                .commands
                .calls()
                .iter()
                .any(|call| call.ends_with("s Gaming-mode"))
        );
    }

    #[test]
    fn starts_on_the_current_choice_even_if_it_is_read_later() {
        let terminal = Terminal::show(&fake_laptop());
        terminal.press(&["enter"]);
        terminal.see("› ● Balanced");
    }

    #[test]
    fn the_open_battery_shows_its_mode_as_the_choice_only() {
        let terminal = Terminal::show(&fake_laptop());
        terminal.see("Mode       Fast");
        terminal.press(&["3"]);
        let frame = terminal.see("› ● Fast");
        assert!(!frame.contains("Mode       Fast"), "{frame}");
    }

    #[test]
    fn sets_the_charge_mode_with_the_mouse() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Fast");
        terminal.press(&["3"]);
        let frame = terminal.see("○ Long Life");
        let row = frame
            .lines()
            .position(|text| text.contains("○ Long Life"))
            .unwrap();
        terminal.0.click(8, u16::try_from(row).unwrap());
        terminal.see("Charge mode set to Long Life");
    }

    #[test]
    fn opens_a_block_with_the_mouse() {
        let terminal = Terminal::show(&fake_laptop());
        let frame = terminal.see("Mode       Fast");
        let row = frame
            .lines()
            .position(|text| text.contains("Mode       Fast"))
            .unwrap();
        terminal.0.click(45, u16::try_from(row).unwrap());
        terminal.see("› ● Fast");
    }

    #[test]
    fn the_firmware_note_fits_one_row_at_80_columns() {
        let terminal = Terminal::show(&fake_laptop());
        terminal.see("QBCN32WW is out");
        terminal.press(&["5"]);
        let frame = terminal.see("Lenovo gives only a Windows installer.");
        let row = frame
            .lines()
            .find(|line| line.contains("Lenovo gives"))
            .unwrap();
        assert!(row.contains("BIOS settings."), "{frame}");
    }

    #[test]
    fn shows_what_the_newer_bios_changes_and_opens_lenovos_page() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("QBCN32WW is out");
        terminal.press(&["5"]);
        terminal.see("Disable Genesys Cardreader D3Cold.");
        terminal.press(&["enter"]);
        terminal.see("Opened https://support.lenovo.com");
        assert!(
            laptop
                .commands
                .calls()
                .iter()
                .any(|call| call.ends_with("/ds573329"))
        );
    }

    #[test]
    fn shows_the_reason_of_a_failed_change() {
        let laptop = fake_laptop();
        laptop.commands.fail("switch_profile", "Access denied");
        let terminal = Terminal::show(&laptop);
        terminal.see("Profile    Balanced");
        terminal.press(&["enter"]);
        terminal.see("› ● Balanced");
        terminal.press(&["enter"]);
        terminal.see("Access denied");
    }

    #[test]
    fn changes_nothing_under_dry_run() {
        let laptop = FakeMachine {
            dry_run: true,
            ..fake_laptop()
        };
        let terminal = Terminal::show(&laptop);
        terminal.see("DRY_RUN: nothing will be changed");
        terminal.see("Profile    Balanced");
        terminal.press(&["enter"]);
        terminal.see("› ● Balanced");
        terminal.press(&["enter"]);
        terminal.see("DRY_RUN: would run busctl");
        assert!(!laptop.commands.called("switch_profile"));
    }

    #[test]
    fn highlights_the_chosen_row_across_the_whole_block() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4"]);
        let frame = terminal.see("› ● Lenovo automatic");
        let chosen = row_of(&frame, "› ● Lenovo automatic");
        let other = row_of(&frame, "○ My automatic");
        let capture = terminal.0.render();
        let theme = Theme::terminal();
        let blank = capture.cell(60, chosen).unwrap();
        assert_eq!(blank.bg, theme.accent);
        let text_column = column_in(&frame, chosen, "Lenovo");
        let letter = capture.cell(text_column, chosen).unwrap();
        assert_eq!(letter.fg, Color::BLACK);
        assert_eq!(capture.cell(60, other).unwrap().bg, Color::TRANSPARENT);
    }

    #[test]
    fn shows_the_name_of_each_group_in_bold() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4"]);
        let frame = terminal.see("When hot");
        let row = row_of(&frame, "When hot");
        let column = column_in(&frame, row, "When hot");
        let capture = terminal.0.render();
        let attributes = capture.cell(column, row).unwrap().attributes;
        assert!(attributes.contains(Attributes::BOLD));
    }

    #[test]
    fn shows_the_note_of_the_highlighted_choice_only() {
        let laptop = laptop_with_module("automatic", "0", "normal");
        let terminal = Terminal::show(&laptop);
        terminal.see("Mode       Lenovo automatic");
        terminal.press(&["4"]);
        assert_shows(
            &terminal.see("› ● Lenovo automatic"),
            &["Lenovo's own table sets the speed."],
        );
        terminal.press(&["down"]);
        let frame = terminal.see("› ○ My automatic");
        assert_shows(&frame, &["Your table sets the speed and stops"]);
        assert!(!frame.contains("Lenovo's own table"), "{frame}");
    }

    #[test]
    fn keeps_the_keys_below_a_message_and_drops_the_message_on_the_next_key() {
        let laptop = fake_laptop();
        let terminal = Terminal::show(&laptop);
        terminal.see("Profile    Balanced");
        terminal.press(&["enter", "down", "enter"]);
        let frame = terminal.see("Profile set to Gaming-mode");
        assert_shows(&frame, &["Enter chooses", "q quits"]);
        terminal.press(&["up"]);
        assert!(!terminal.0.text().contains("Profile set to"));
        assert_shows(&terminal.0.text(), &["Enter chooses"]);
    }
}

mod narrow_terminal {
    use super::*;

    #[test]
    fn puts_the_blocks_in_one_column_and_scrolls_to_the_selected_one() {
        let terminal = Terminal::show_in(&fake_laptop(), 50, 14);
        let frame = terminal.see("Profile    Balanced");
        assert!(!frame.contains("5 Firmware"), "{frame}");
        terminal.press(&["tab"; 4]);
        terminal.see("5 Firmware");
    }

    #[test]
    fn comes_back_to_the_selected_block() {
        let terminal = Terminal::show_in(&fake_laptop(), 50, 14);
        terminal.see("Profile    Balanced");
        terminal.press(&["tab"; 4]);
        terminal.see("5 Firmware");
        terminal.press(&["enter"]);
        terminal.see("Open Lenovo's page");
        terminal.press(&["escape"]);
        terminal.see("5 Firmware");
    }

    #[test]
    fn keeps_what_the_user_scrolled_to_while_the_values_change() {
        let laptop = fake_laptop();
        let terminal = Terminal::show_in(&laptop, 50, 14);
        terminal.see("Profile    Balanced");
        terminal.press(&["pagedown"; 4]);
        terminal.see("5 Firmware");
        laptop
            .files
            .put("/sys/class/hwmon/hwmon5/temp1_input", "61000\n");
        std::thread::sleep(Duration::from_millis(1200));
        terminal.see("5 Firmware");
    }
}
