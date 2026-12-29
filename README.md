# ideactl

A terminal panel for Lenovo IdeaPad laptops on Linux, in the spirit of Lenovo Vantage. Open it,
look, change what you need, close it. Nothing stays running.

```
 ideactl  IdeaPad Slim 3 15ARP10
┏━ 1 Performance ━━━━━━━━━━━━━━━━━━━━━━┓╭─ 3 Battery ──────────────────────────╮
┃ Profile    Gaming-mode               ┃│ Charge     ━━━━━━━━ 96 %             │
┃ CPU        ━━━━━─── 64 °C, 4.7 GHz   ┃│ State      Full                      │
┃ Graphics   61 °C                     ┃│ Capacity   101 %, 50.7 of 50.0 Wh    │
┃ Power      13.2 W                    ┃│ Cycles     64                        │
┃ Limits     54 W peak, 35 W, 90 °C    ┃│ Mode       Fast                      │
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛╰──────────────────────────────────────╯
╭─ 2 Health ───────────────────────────╮╭─ 4 Fan ──────────────────────────────╮
│ Battery    OK, 101 %                 ││ Speed      ━━━───── 1800 rpm         │
│ Disk       OK, 20 % worn             ││ Mode       My automatic, 1800 rpm    │
╰──────────────────────────────────────╯╰──────────────────────────────────────╯
                                        ╭─ 5 Firmware ─────────────────────────╮
                                        │ Installed  QBCN29WW                  │
                                        │ Latest     QBCN32WW is out           │
                                        ╰──────────────────────────────────────╯
```

Tested only on the **IdeaPad Slim 3 15ARP10 (83MM)**. Other models show what their kernel offers.

| Block       | Shows                                           | Changes                                                    | Needs                                                                                                        |
| ----------- | ----------------------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Performance | Profile, temperatures, clock, watts, limits     | The TuneD profile                                          | [TuneD](https://tuned-project.org/); watts need `ryzen_smu` and a Ryzen 7 7735HS                             |
| Health      | A verdict for the battery and each NVMe disk    |                                                            | UPower, UDisks                                                                                               |
| Battery     | Charge, real capacity, cycles, past capacity    | The charge mode                                            | UPower 1.91 for the charge mode                                                                              |
| Fan         | Speed                                           | Your own automatic mode, a held speed, and a dust cleaning | The tested model; the speed control needs `ideactl-fan-dkms`. Elsewhere only the speed, if the kernel has it |
| Firmware    | Installed BIOS, newer ones and what they change | Nothing: opens Lenovo's page                               | Internet                                                                                                     |

With [tuned-next](https://github.com/klockmt/tuned-next) installed, Performance lists its four
profiles; without it, every TuneD profile. [ryzen-klock](https://github.com/klockmt/ryzen-77735hs-klock)
is optional: the panel shows the limits it applies and stays out of its way while it works.

## Install

Arch Linux, from a clone:

```sh
git clone https://github.com/klockmt/ideactl.git
cd ideactl/packaging
makepkg -s
sudo pacman -U ideactl-0.2.0-1-x86_64.pkg.tar.zst
```

The first build downloads the Rust packages and [OpenTUI](https://opentui.com)'s library, which draws
the screen. The installed program takes about 10 MB.

### Controlling the fan

The optional `ideactl-fan-dkms` package, built by the same `makepkg`, adds the kernel module. It needs
kernel 6.16 or newer, and its headers:

```sh
sudo pacman -U ideactl-fan-dkms-0.2.0-1-any.pkg.tar.zst
sudo modprobe ideapad_ec_fan   # or reboot: it loads by itself from then on
```

It loads only on the IdeaPad Slim 3 15ARP10 with BIOS QBCN29WW and controller firmware 1.26, the
versions it was written for. **After a BIOS update it stops loading** until that version is tested.

It talks to the embedded controller with commands read in [its firmware](docs/EC-FAN.md), not
documented by Lenovo. While the module has the fan the controller ignores the temperature, and the
module watches it instead. If the kernel itself freezes, nothing raises the fan until the reboot; the
CPU still protects itself by slowing down.

## Use

`ideactl` opens the panel. Arrows or the mouse select, Enter opens or applies, Esc goes back, `q`
quits. `1` to `5` open a block directly. The keys that work now are listed at the bottom; the line
above them says what the last change did, and it goes away with the next key. On the Fan block,
Left and Right pick a held speed and Enter holds it. `DRY_RUN=1 ideactl` shows the command behind
each change instead of running it.

## Good to know

- **My automatic** is a table you change in the panel: six speeds, each with the CPU and the board
  temperature that start it. Below the first one the fan stops. It comes back after a suspend and a
  reboot, until you choose something else. Lenovo's own automatic mostly follows the board and
  ignores the CPU. Both this and a held speed need the optional kernel module (see above).
- **A held speed** goes from 1000 to 4700 rpm and stays after you close the panel, until a suspend or
  a reboot.
- **Heat comes first in both.** You choose what happens from 85 °C on: raise the fan (the default), or
  keep it and slow the CPU cores. At 100 °C, or if the temperature or the fan cannot be read, the fan
  goes to full speed in any case.
- **Back on automatic, the fan slows down gently.** From 4700 rpm it takes more than a minute. The
  controller does that by itself.
- **Slowing the CPU does not slow the integrated graphics**, so in a game it may not be enough.
- **The speed shown** comes from the fan's own sensor and is right within about 100 rpm.
- **Dust cleaning** takes a minute, starts only with the CPU below 70 °C and stops at 85 °C. It
  needs the fan on Lenovo's automatic, which it goes back to at the end, also if you close the panel.
- **BIOS updates are not installed.** Lenovo publishes a Windows program only. An update may also
  reset settings you changed in the BIOS.
- **Capacity history** gets one line on each day you open the panel, in
  `~/.local/state/ideactl/battery.jsonl`.

## What runs as root

Only `/usr/lib/ideactl/ideactl-fan`, a short script that reads the fan speed, runs the cleaning and
passes your choices to the kernel module. Whoever is logged in at the laptop can run it without a
password, as with TuneD and UPower; anyone else needs an administrator's password. Without the module
it loads the kernel's `ec_sys`, read-only, to read the speed.

## What goes over the network

At most once a day, requests to `download.lenovo.com` for the release notes of your BIOS version and
the next ones. Nothing about you or the laptop is sent besides that version in the address.

## Develop

`./check.sh` runs the formatter, the linter, every test and shellcheck. The module's reaction to heat is
tested as a normal program. It needs Rust and a C compiler, but no root, no network after the first
run, and no Lenovo laptop. `scripts/fetch-opentui && cargo run` opens the panel from the source.

## License

GPL-3.0-or-later; the kernel module in `module/` is GPL-2.0-or-later. Not affiliated with Lenovo.
