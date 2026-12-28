# ideactl

A terminal panel for Lenovo IdeaPad laptops on Linux, in the spirit of Lenovo Vantage. Open it,
look, change what you need, close it. Nothing stays running.

```
╭─ 1 Performance ──────────────────────╮╭─ 3 Battery ──────────────────────────╮
│ Profile   Balanced                   ││ Charge    97 %, full                 │
│ CPU       47 °C, 3.2 GHz             ││ Capacity  101 %, 50.7 of 50.0 Wh     │
│ Graphics  46 °C                      ││ Cycles    64                         │
│ Power     7.4 W                      ││ Mode      Fast                       │
│ Limits    33 W peak, 33 W, 90 °C     │╰──────────────────────────────────────╯
╰──────────────────────────────────────╯╭─ 4 Fan ──────────────────────────────╮
╭─ 2 Health ───────────────────────────╮│ Speed     2100 rpm                   │
│ Battery   OK, 101 %                  ││ Mode      automatic                  │
│ Disk      OK, 20 % worn              │╰──────────────────────────────────────╯
╰──────────────────────────────────────╯╭─ 5 Firmware ─────────────────────────╮
                                        │ Installed QBCN29WW                   │
                                        │ Latest    QBCN32WW is out            │
                                        ╰──────────────────────────────────────╯
```

Tested only on the **IdeaPad Slim 3 15ARP10 (83MM)**. Other models show what their kernel offers.

| Block       | Shows                                           | Changes                      | Needs                                                                             |
| ----------- | ----------------------------------------------- | ---------------------------- | --------------------------------------------------------------------------------- |
| Performance | Profile, temperatures, clock, watts, limits     | The TuneD profile            | [TuneD](https://tuned-project.org/); watts need `ryzen_smu` and a Ryzen 7 7735HS  |
| Health      | A verdict for the battery and each NVMe disk    |                              | UPower, UDisks                                                                    |
| Battery     | Charge, real capacity, cycles, past capacity    | The charge mode              | UPower 1.91 for the charge mode                                                   |
| Fan         | Speed                                           | Runs a dust cleaning         | This package, on the tested model; elsewhere only the speed, if the kernel has it |
| Firmware    | Installed BIOS, newer ones and what they change | Nothing: opens Lenovo's page | Internet                                                                          |

With [tuned-next](https://github.com/klockmt/tuned-next) installed, Performance lists its four
profiles; without it, every TuneD profile. [ryzen-klock](https://github.com/klockmt/ryzen-77735hs-klock)
is optional: the panel shows the limits it applies and stays out of its way while it works.

## Install

Arch Linux, from a clone:

```sh
git clone https://github.com/klockmt/ideactl.git
cd ideactl/packaging
makepkg -si
```

The program is a single file of about 150 MB, because it carries its runtime (Bun) inside.

## Use

`ideactl` opens the panel. Arrows or the mouse select, Enter opens or applies, Esc goes back, `q`
quits. `DRY_RUN=1 ideactl` shows the command behind each change instead of running it.

## Good to know

- **No fan speed selector yet.** The tested model accepts a speed through its embedded controller, but
  then stops reacting to the temperature. Doing it safely takes a kernel module that watches it, planned
  for 0.2.0 as an optional package.
- **Dust cleaning** takes a minute, starts only with the CPU below 70 °C and stops at 85 °C. The fan
  goes back to automatic at the end, also if you close the panel.
- **BIOS updates are not installed.** Lenovo publishes a Windows program only. An update may also
  reset settings you changed in the BIOS.
- **Capacity history** gets one line on each day you open the panel, in
  `~/.local/state/ideactl/battery.jsonl`.

## What runs as root

Only `/usr/lib/ideactl/ideactl-fan`, a short script that reads the fan speed or runs the cleaning.
Whoever is logged in at the laptop can run it without a password, as with TuneD and UPower; anyone
else needs an administrator's password. It loads the kernel's `ec_sys` module, read-only.

## What goes over the network

At most once a day, requests to `download.lenovo.com` for the release notes of your BIOS version and
the next ones. Nothing about you or the laptop is sent besides that version in the address.

## Develop

`./check.sh` runs the type check, the formatter, every test and shellcheck. It needs Bun, but no
root, no network after the first install, and no Lenovo laptop. `bun start` runs the panel from the
source.

## License

GPL-3.0-or-later. Not affiliated with Lenovo.
