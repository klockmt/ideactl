# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.
"The laptop" is an IdeaPad Slim 3 15ARP10 (83MM), BIOS QBCN29WW, Arch Linux, kernel 7.4.0.

| Feature                                    | Since                    | Evidence                                                                                                         |
| ------------------------------------------ | ------------------------ | ---------------------------------------------------------------------------------------------------------------- |
| `./check.sh`                               | 2026-12-28               | 81 tests pass, 11 of them on the real fan helper with a fake file tree.                                          |
| Reading profile, sensors, watts and limits | 2026-12-28               | On the laptop in `Gaming-mode`: 54 W peak, 35 W sustained, 90 °C, the limits ryzen-klock sets for it.            |
| Reading battery and disk                   | 2026-12-28               | On the laptop: 50.74 of 50 Wh and 64 cycles, 20 % of disk wear, the same as `busctl` shows.                      |
| BIOS lookup                                | 2026-12-28               | From QBCN29WW it finds QBCN30WW and QBCN32WW on Lenovo's server and skips QBCN31WW, which does not exist.        |
| Packaged program in a terminal             | 2026-12-28               | Opened, moved through and closed in an 80x24 tmux with `DRY_RUN=1`; no process left behind.                      |
| Switching the profile                      | not verified on hardware | Unit tests and `DRY_RUN=1` only.                                                                                 |
| Setting the charge mode                    | not verified on hardware | Unit tests only.                                                                                                 |
| Fan speed                                  | 2026-12-28               | On the laptop with the installed package: 2100 rpm, no password asked, and the root helper ended with the panel. |
| Dust cleaning                              | not verified on hardware | Tests with a fake file tree only.                                                                                |
| Any other laptop                           | not verified             |                                                                                                                  |
