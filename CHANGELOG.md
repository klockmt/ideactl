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
- The screen is easier to read and use: an open block shows its values first and then its choices in
  named groups, the chosen row stands out across the whole width, and only the highlighted choice
  explains itself. Charge, CPU temperature and fan speed have a small meter.
- The keys that work are always listed at the bottom, and messages have their own line above them.
- Fan: the speeds to hold are one row, changed with Left and Right, so the block fits in 80x24. The
  table of your automatic mode marks the level in use.
- Fan: the question before the dust cleaning is asked inside the block, which also says what the
  cleaning needs.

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
