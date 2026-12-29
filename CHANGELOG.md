# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow
[SemVer](https://semver.org/).

## [Unreleased]

Next version: 0.2.0.

### Added

- Fan: hold a speed from 1000 to 4700 rpm on the IdeaPad Slim 3 15ARP10, with the optional
  `ideactl-fan-dkms` kernel module.
- Fan: your own automatic mode, a table from CPU and board temperature to speed that also stops the
  fan while it is cool. Change it in the panel; it comes back after a reboot.
- Fan: choose what happens from 85 °C on, raise the fan or slow the CPU.

### Changed

- The panel is written in Rust: the program takes 10 MB instead of 153, and about 9 MB of memory
  instead of 100.
- The screen is laid out again: each block's choices sit in one list under their group names, the
  chosen row is in the accent across its whole width, and the note of the highlighted choice shows
  under the list. Labels are muted; only values carry the color.
- Battery charge, CPU temperature and fan speed have a meter, drawn as thin rules, filled in the
  accent. The selected block has a heavy border.
- A cleaning question is asked inside the Fan block, and the keys that work are listed at the bottom.
  The arrows are drawn as glyphs, and the table's keys fit one row at 80 columns, so `Enter applies`
  replaces `Enter saves and uses it`.
- Fan: the hold speed is one row, `← 3000 rpm →`; Left and Right pick the speed and Enter holds it.
- Fan: the table editor lines its columns under their headers, brackets the value being changed, and
  marks the level the fan follows with `● in use`.
- Fan: the group of modes is named Follow. The table's title says change, like its button.
- Battery: the open block shows the charge mode once, as its choice.

### Fixed

- A block opened before its choices were read starts on the current one, not on the first.
- The laptop's name follows the terminal's text color, so a light background no longer hides it.

## [0.1.0] - not released yet

### Added

- Panel with five blocks on one screen, by keyboard or mouse, in the terminal's own colors.
- Performance: TuneD profile, temperatures, clock, watts and power limits; switches the profile.
- Battery: charge, real capacity, cycles and the capacity on past days; sets the charge mode.
- Health: a verdict for the battery and each NVMe disk.
- Fan: speed and a one-minute dust cleaning on the IdeaPad Slim 3 15ARP10.
- Firmware: newer BIOS releases and what they change, looked up once a day.
- `DRY_RUN=1` shows each change instead of making it.
- Arch Linux package.
