# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow
[SemVer](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-28

First public release: a terminal panel for Lenovo IdeaPad laptops on Linux, written for the IdeaPad Slim 3
15ARP10 (83MM). Open it, look, change what you need, close it. Version 0.1.0 was
only used on the author's laptop.

### Added

- One screen with five blocks, by keyboard or mouse, in the terminal's own colors.
- Performance: TuneD profile, temperatures, clock, watts and power limits; switches the profile.
- Battery: charge, real capacity, cycles and the capacity on past days; sets the charge mode.
- Health: a verdict for the battery and each NVMe disk.
- Fan: speed, and a one-minute dust cleaning.
- Fan, with the optional `ideactl-fan-dkms` kernel module: hold a speed from 1000 to 4700 rpm, or use
  your own automatic mode, a table from temperature to speed that also stops the fan while the laptop
  is cool. You choose what happens from 85 °C on: raise the fan or slow the CPU.
- Firmware: newer BIOS releases and what they change, looked up once a day. It does not install them.
- `DRY_RUN=1` shows each change instead of making it.
- Arch Linux packages, built from a clone.

### How it was tested

- On one laptop, an IdeaPad Slim 3 15ARP10 with BIOS QBCN29WW, Arch Linux and kernel 7.4.0: profile and
  charge mode switches, dust cleaning, held speeds, the automatic mode, both answers to heat with every
  thread loaded for up to three minutes, and a suspend with the fan under control.
- `./check.sh`: 169 tests of the panel and the root helper, and 31 of the module's decisions.
- [docs/STATUS.md](https://github.com/klockmt/ideactl/blob/v0.2.0/docs/STATUS.md) has the evidence for
  each feature.

### Known issues

- No other laptop was tried. The kernel module loads only on this model with BIOS QBCN29WW, and stops
  loading after a BIOS update.
- Not tried on the laptop: a reboot or shutdown with the fan under control, and the full speed at
  100 °C, which was only simulated.
- While the module has the fan, a frozen kernel leaves it at its last speed until the reboot. Only the
  CPU's own slowdown protects it then.
- In light use the automatic mode may start and stop the fan every few minutes.
