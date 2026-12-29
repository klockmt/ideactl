# The fan control in the embedded controller

Firmware 1.26 of the IdeaPad Slim 3 15ARP10 (83MM), from BIOS QBCN29WW. Read in the disassembled
firmware, where the code address is the file offset, and in the DSDT. BIOS QBCN30WW changed this logic,
so none of it holds there without reading it again.

Labels: **READ** followed in the code, **INFERRED** likely but not proven, **MEASURED** on the laptop.
Only the tables of the profiles in use, the commands, the tachometer and the two loops were read a
second time; the rest comes from one reading. RAM addresses are the controller's; byte `n` of the
host's view is `0x100400+n`.

Measured on the laptop after this was written (2026-12-28):

- A fan that is really stopped reads 0, not 70, and both a held speed and the automatic control start
  it again.
- `0x59 0x77` gives full power, 4700 rpm, and `0x59 0x76` leaves it.
- 600 rpm showed one false 7000.
- In light use CPUS stays at 41-50 °C, so the automatic control was never seen to stop the fan.

## 0. Summary

1. The wanted speed comes from a level number. Each sensor keeps its own level with up/down thresholds; the highest
   wins. Inputs in the tables: **CPUS** (0x1004b1, board sensor), **CHIS** (0x1004b7, board sensor), and **CPUT** (0x1004b0, CPU
   die through SB-TSI) **only in some "hot" tables**: T2, T6, T9, T14, T18, T20, T22. No normal table uses CPUT, and
   neither do the hot tables of the default (FCMO 0) and FCMO 2 profiles (T1/T8, T3/T10): there the automatic fan
   never reacts to the CPU die temperature, whatever it is.
2. Level 0 is **0 rpm**: the automatic control does stop the fan when the board is cool.
3. Lowest nonzero speed: **2100 rpm** (model families other than 0x14) or 2200 rpm (family 0x14).
4. A held speed (bit 6 of 0x101fdd) skips the whole duty routine, including both full-speed triggers.
5. A tachometer count >= 7000 reads as FANS = 70, which both loops treat as "too fast": duty walks to 0.
6. `0x59 0x77` ends the hold and forces PWM maximum without looking at the tachometer.

## 1. Scheduling (READ, tick length INFERRED and confirmed by the CPUT fit)

Counter 0x1001a0 wraps at 60000 and then counts 0x1001a4 (0x5be2-0x5bfc), so the tick is 1 ms (one-minute wrap).
Flags are set at 0x5a70-0x5be0 and served at 0x1a10c-0x1a234.

| Period | Flag     | Function | Content                                                                                                   |
| ------ | -------- | -------- | --------------------------------------------------------------------------------------------------------- |
| 50 ms  | 0x1001b8 | 0x1081a  | held loop 0xdf86; levels 0xda9e; profile 0x15cb2; table load 0xd740                                       |
| 100 ms | 0x1001c4 | 0x1090c  | tachometer 0xe1b8; duty routine 0xde82 **only if 0x101fdd == 0 and 0x1004ab bit3 == 0** (0x1091a-0x10930) |
| 500 ms | 0x1001cc | 0x10a14  | board sensor state machine 0x1570c (I2C address 0x9a, one step per call)                                  |
| 1 s    | 0x1001d8 | 0x10dae  | CPU temperature read 0x15a04 (I2C address 0x98 = SB-TSI)                                                  |
| 1 s    | 0x1001dc | 0x10eb4  | hot flag 0x15ba2; hot+stopped shutdown 0x15b3e                                                            |

0x1081a skips levels/profile/tables when 0x10021e bit 6 or 0x1004ab bit 3 is set (0x10828-0x10838).

## 2. Inputs and smoothing

| Level slot | RAM copy           | Source                                | DSDT name | Used by                                |
| ---------- | ------------------ | ------------------------------------- | --------- | -------------------------------------- |
| A          | 0x101ffa           | 0x100c02 = 0x1004b0 (0x15b1c-0x15b30) | CPUT      | some hot tables (section 4)            |
| B          | 0x101ffb           | 0x1004b1 (0x159b4-0x159bc)            | CPUS      | all tables, and picks normal/hot table |
| C          | 0x101ffc           | 0x1004b7 (0x159a8-0x159c0)            | CHIS      | L0->L1 of some tables                  |
| D          | 0x101ffd           | 0x10040e (0x1599c-0x159c4)            | SBTS      | never (threshold 127)                  |
| E, F       | 0x101ffe, 0x101fff | -                                     | -         | disabled (0x101ff1 = 0x0f, 0x15ca4)    |

Names are READ from the DSDT; which physical spot CPUS/CHIS measure is not known.

**CPUT filter (READ 0x15a98-0x15b20, checked against MEASURED).** Once a second:
`out = floor((raw[t] + raw[t-1] + raw[t-2] + out[t-1] + ... + out[t-7]) / 10)`.
It is recursive: the group delay is about 10 s, and the truncation lets it settle up to about 3 C below the input.
Simulating it, with the CPU temperature interpolated to 1 s, reproduces `acpitz` in three measured runs with mean error 0.14 / 0.28 / 0.09 C and worst 1 C.
No filter was seen on the board sensors (0x15836-0x15844, 0x159a0-0x159c4).

## 3. Profile selection (READ, 0x15cb2)

`model` = 0x100315 & 0x1f (written by a host command, 0x73b8 / 0x871e), `FCMO` = 0x100420 (set by the ACPI DYTC code),
`quiet48` = 0x10048d bit 6 (trigger not identified), `hot` = 0x100c14 bit 6 (section 7).

| Condition                                      | model 0x14  | model 0x15               | other                    |
| ---------------------------------------------- | ----------- | ------------------------ | ------------------------ |
| quiet48                                        | 0x18        | 0x19                     | 0x1a                     |
| else hot                                       | 0x05        | 0x0d                     | 0x15                     |
| else FCMO 0 / 1                                | 0x00 / 0x01 | 0x08 / 0x09              | 0x10 / 0x11              |
| FCMO 2,3,4,6,7 (**overrides quiet48 and hot**) | = FCMO      | 0x0a,0x0b,0x0c,0x0e,0x0f | 0x12,0x13,0x14,0x16,0x17 |

FCMO 5 writes nothing. AC/battery is not read here; it only reaches the EC if the BIOS changes FCMO.
DSDT (around line 10380): FCMO 1 goes with SPMO 1, FCMO 2 with SPMO 2, FCMO 0 is the default. INFERRED with the usual
DYTC numbering of `ideapad-laptop`: performance = 1, low-power = 2, balanced = 0.

**Which model is this machine?** Not readable statically. INFERRED: not 0x14, because MEASURED 2100 rpm and
"3600-4000 under a compile" fit the T7/T9 pair and not family 0x14 (2200/2500, 3900/4200). For FCMO 0, 1, 2 the
families 0x15 and "other" use identical tables.

## 4. Tables

Headers: 0x1f630 + 16*profile = {hot_on, hot_off, nNormal, -, ptrNormal(u32), nHot, -,-,-, ptrHot(u32)}.
Profiles 0x00-0x17: hot_on 43, hot_off 39. Profiles 0x18-0x1a: 36 / 34. Profiles above 0x1a are not data.
Records are 17 bytes: `[index, speed, speed_fan2, up_ivl, dn_ivl, Aup,Adn, Bup,Bdn, Cup,Cdn, Dup,Ddn, Eup,Edn, Fup,Fdn]`
(copy code 0xd8f4-0xda70 into RAM 0x101f00 + 16*level; 0x1e2a8 is only a table of pointers to those RAM bytes).
Intervals are 3 (up) and 8 (down) in **every** record; speed_fan2 is 0 everywhere. Bytes re-checked for 0x1f730,
0x1f740 and 0x1f21c.

Notation: `rpm B42/38` = leave this level upwards when B > 42, fall from this level when B < 38; `-` = never.

```
T0  profiles: 00 normal, 01 normal, 02 normal, 03 normal, 04 normal, 06 normal, 07 normal   (first copy at 0x1e694)
   L0 0 B40/- C42/-  |  L1 2200 B42/38 C-/39  |  L2 2500 B-/40
T1  profiles: 00 hot   (first copy at 0x1e6c8)
   L0 0 B42/-  |  L1 2500 B44/40  |  L2 2600 B48/42  |  L3 2900 B50/44  |  L4 3200 B54/48  |  L5 3500 B-/50
T2  profiles: 01 hot, 06 hot   (first copy at 0x1e764)
   L0 0 A61/- B40/-  |  L1 2500 A61/58 B42/38  |  L2 2600 A61/58 B44/40  |  L3 2900 A61/58 B46/42  |  L4 3200 A61/58 B48/44  |  L5 3500 A61/58 B50/46  |  L6 3900 A61/58 B52/48  |  L7 4200 A-/58 B-/50
T3  profiles: 02 hot, 04 hot, 07 hot   (first copy at 0x1e820)
   L0 0 B42/-  |  L1 2500 B45/40  |  L2 2600 B50/42  |  L3 2900 B-/45
T4  profiles: 03 hot   (first copy at 0x1e898)
   L0 0 B42/-  |  L1 2500 B44/40  |  L2 2600 B47/42  |  L3 2900 B48/44  |  L4 3200 B49/47  |  L5 3500 B50/48  |  L6 3900 B-/49
T5  profiles: 05 normal   (first copy at 0x1e988)
   L0 0 B36/- C42/-  |  L1 4200 B38/34 C-/39  |  L2 4200 B-/36
T6  profiles: 05 hot   (first copy at 0x1e9bc)
   L0 0 A52/- B39/-  |  L1 4200 A52/49 B42/37  |  L2 4200 A52/49 B44/39  |  L3 4200 A54/49 B46/42  |  L4 4200 A56/52 B48/44  |  L5 4200 A58/54 B50/46  |  L6 4200 A61/56 B53/48  |  L7 4200 A-/58 B-/51
T7  profiles: 08 normal, 09 normal, 0a normal, 0b normal, 0c normal, 0e normal, 0f normal, 10 normal, 11 normal, 12 normal, 13 normal, 16 normal, 17 normal   (first copy at 0x1ecac)
   L0 0 B40/- C42/-  |  L1 2100 B42/38 C-/39  |  L2 2300 B-/40
T8  profiles: 08 hot, 10 hot   (first copy at 0x1ece0)
   L0 0 B42/-  |  L1 2300 B44/40  |  L2 2500 B48/42  |  L3 2600 B50/44  |  L4 2900 B54/48  |  L5 3300 B-/50
T9  profiles: 09 hot, 0e hot, 11 hot, 16 hot   (first copy at 0x1ec24)
   L0 0 A61/- B40/-  |  L1 2300 A61/59 B42/38  |  L2 2500 A61/59 B44/40  |  L3 2600 A61/59 B46/42  |  L4 2900 A61/59 B48/44  |  L5 3300 A61/59 B50/46  |  L6 3600 A61/59 B52/48  |  L7 4000 A-/59 B-/50
T10 profiles: 0a hot, 0f hot, 12 hot, 17 hot   (first copy at 0x1ed7c)
   L0 0 B42/-  |  L1 2300 B45/40  |  L2 2500 B50/42  |  L3 2600 B-/45
T11 profiles: 0b hot, 13 hot   (first copy at 0x1edf4)
   L0 0 B42/-  |  L1 2300 B44/40  |  L2 2500 B47/42  |  L3 2600 B48/44  |  L4 2900 B49/47  |  L5 3300 B50/48  |  L6 3600 B-/49
T12 profiles: 0c hot   (first copy at 0x1eea0)
   L0 0 B42/-  |  L1 2300 B45/40  |  L2 2500 B50/42  |  L3 2600 B-/45
T13 profiles: 0d normal   (first copy at 0x1eee4)
   L0 0 B37/- C42/-  |  L1 4000 B39/35 C-/39  |  L2 4000 B-/37
T14 profiles: 0d hot   (first copy at 0x1ef18)
   L0 0 A49/- B36/-  |  L1 4000 A49/46 B38/35  |  L2 4000 A49/46 B40/36  |  L3 4000 A52/46 B43/38  |  L4 4000 A57/49 B46/40  |  L5 4000 A59/54 B48/43  |  L6 4000 A61/57 B50/46  |  L7 4000 A-/59 B-/48
T15 profiles: 14 normal   (first copy at 0x1f3c8)
   L0 0 B42/- C42/-  |  L1 2100 B42/38 C-/39  |  L2 2300 B-/40
T16 profiles: 14 hot   (first copy at 0x1f3fc)
   L0 0 B42/- C43/-  |  L1 2300 B45/40 C46/41  |  L2 2500 B50/42 C-/43  |  L3 2600 B-/45
T17 profiles: 15 normal   (first copy at 0x1f440)
   L0 0 B37/-  |  L1 4000 B39/35  |  L2 4000 B-/37
T18 profiles: 15 hot   (first copy at 0x1f474)
   L0 0 A52/- B37/-  |  L1 4000 A52/49 B39/36  |  L2 4000 A52/49 B40/37  |  L3 4000 A53/49 B43/39  |  L4 4000 A55/52 B46/40  |  L5 4000 A57/53 B48/43  |  L6 4000 A59/55 B50/46  |  L7 4000 A-/57 B-/48
T19 profiles: 18 normal   (first copy at 0x1e61c)
   L0 0 B32/- C42/-  |  L1 2200 B34/30 C-/39  |  L2 2500 B-/32
T20 profiles: 18 hot   (first copy at 0x1e650)
   L0 0 A52/- B37/-  |  L1 2900 A52/49 B39/35  |  L2 2900 A52/49 B41/37  |  L3 2900 A-/49 B-/39
T21 profiles: 19 normal, 1a normal   (first copy at 0x1eb78)
   L0 0 B32/- C42/-  |  L1 2100 B34/30 C-/39  |  L2 2300 B-/32
T22 profiles: 19 hot, 1a hot   (first copy at 0x1ebac)
   L0 0 A49/- B37/-  |  L1 2600 A49/46 B39/35  |  L2 2600 A49/46 B41/37  |  L3 2600 A-/46 B-/39
```

## 5. Pseudocode

```
every 1 s:   CPUT = filter(SB-TSI)
every 500ms: one step of the board sensor read (CPUS, CHIS, SBTS)

every 50 ms (0x1081a):
  if held:  held_step()                                            # 0xdf86
  if state != S0: level = wanted = stable = 0                      # 0xda9e
  else:
    for s in A,B,C,D:                                              # 0xdac8-0xdcf0
      if lvl[s] < n-1 and T[s] > rec[lvl[s]].up[s]: lvl[s]++
      if lvl[s] > 0  and T[s] < rec[lvl[s]].dn[s]: lvl[s]--
    level = max(lvl)                                               # at most one step per call
    candidate = rec[level].speed
    if wanted == 0 and candidate != 0: wanted = rec[1].speed       # immediate start, 0xddba-0xddcc
    if candidate == previous: after 21 more calls (~1.05 s): wanted = candidate    # 0xddd0-0xde4e
    else: previous = candidate; restart count
  select profile (section 3)                                       # 0x15cb2
  # 0xd740: CPUS >= hot_on -> hot table; CPUS <= hot_off -> normal table; between: keep.
  # A table change or profile change reloads the records and RESETS all levels to 0 (0xd880-0xda98).

every 100 ms (0x1090c):
  read tach                                                        # 0xe11e
  if 0x101fdd == 0 and not dust_cleaning:                          # 0xde82
    if 0x101fe0 bit1:            duty = 32% of max                 # raw command, 0xde8c, 0xdeb6
    elif FULL_SPEED:             duty = max                        # 0xde94-0xdea8
    elif countdown_c06 (3 s):    duty = 32% of max                 # set at 0x12fe4, 0x13a02
    elif state != S0:            duty = 0
    elif 0x101fd6: (pause)   elif 0x101fd7: (fixed-speed mode; setter not found)
    elif wanted == 0 and duty < 60: duty = 0; rpm = 0              # 0xdf0a-0xdf1c
    else:
      if rpm == 0: duty = 60                                       # 0xe100
      f = FANS (hundreds)                                          # 0xe022
      if f < wanted and duty < max:  every 3rd call: duty++
      elif wanted < f and duty > 0:  every 8th call: duty--        # countdown 0x100f05, shared
FULL_SPEED (0x15c58) = 0x100c15 bit7 (cmd 0x59 0x77) | 0x101439 bit1 (setter not found)
                     | 0x101439 bit3 (SB-TSI failed 31 reads, 0x15a64-0x15a6e)

held_step():  (needs 0x101fdd bit6 and state 0x10)                 # 0xdf86-0xe020
  read tach
  if duty != max and FANS != target: duty-- if target < FANS and duty > 0, else duty++ (up to max) if FANS < target
  if duty == max and target < FANS: duty--
```

Proof addresses: levels 0xdac8-0xdd96 (maximum of the per-sensor levels in `$r0`), adoption 0xdda0-0xde7e,
table switch 0xd74a-0xd884, ramps 0xe05c-0xe0fa, interval index 0xe034-0xe05a (highest level whose speed <= FANS;
irrelevant since all intervals are equal).

Consequences (READ):

- In a hot table with an A column (T9 shown), `A61/59` is on every level, so CPUT >= 62 climbs one level per 50 ms to the top and stays until
  CPUT < 59. CPUT is effectively a "go to maximum" switch there, and irrelevant below that.
- With the normal table (CPUS <= 39) no CPU die temperature can speed up the fan.
- Switching hot -> normal at CPUS <= 39 restarts at level 0, and the normal L0 needs CPUS > 40 or CHIS > 42 (T7):
  about 1 s later the fan starts ramping down (one step per 800 ms) and ends at 0.
- Minor: after a profile change with CPUS in 40..42 the previous table pointer is reused until CPUS leaves the band.

Command decoding: `0x59 xx` -> 0x7384 -> 0x7e98; 0x77 -> 0x819e: `0x101fdd &= 0x3f; 0x100c15 |= 0x80`; 0x76 ->
0x8188: `0x101fdd &= 0x3f; 0x100c15 &= 0x7f`. Target handler 0x7c7e-0x7cd8: 0x81/0x82 answer speeds, 0x84 clears
bits 6-7 of 0x101fdd, anything else stores the target and sets bits 6 and 7. That this handler is command 0x46 is
MEASURED/known from the project notes; I did not trace the dispatch from the port to it.

## 6. Speed of reaction and the measured behaviour

- Up: sensor filter, then <= 50 ms per level, ~1 s adoption, then +1 duty per 300 ms.
- Down: adoption ~1 s, then -1 duty per 800 ms. From start: duty 60, immediate.
- Held: up to 20 duty steps per second (6.7x faster up, 16x faster down than automatic).

| MEASURED                           | Model                                            | Verdict                                                                     |
| ---------------------------------- | ------------------------------------------------ | --------------------------------------------------------------------------- |
| Release from 3500: 2200 after 47 s | ~57 duty steps of 0.8 s, ~22 rpm per step        | fits; rpm per step is not in the firmware                                   |
| Held 2100 -> 3500 in 4 s           | 80 calls, enough for ~65 steps                   | fits                                                                        |
| Release from 4500: 100 rpm per 5 s | ~6 steps per 100 rpm                             | fits                                                                        |
| ...and "faster later"              | step interval is constant                        | **not explained by firmware**; INFERRED flatter rpm/duty curve at high duty |
| Idle 2100-2600, never stops        | T7/T9 levels 2100..2600; stop needs CPUS < 38-40 | fits if CPUS stayed >= 40 (CPUS was not logged)                             |
| Compile 3600-4000                  | T9 L6/L7                                         | fits (performance profile)                                                  |

## 7. Critical temperatures and protections

| Mechanism                            | Trigger                                                           | Action                                                                      | While held?                                   |
| ------------------------------------ | ----------------------------------------------------------------- | --------------------------------------------------------------------------- | --------------------------------------------- |
| Fan maximum of the tables            | a hot table with an A column and CPUT >= 62 (FCMO 1/6 type)       | top level                                                                   | **no**                                        |
| Full speed flag                      | SB-TSI read failures (31)                                         | duty = max                                                                  | **no** (inside 0xde82)                        |
| Full speed flag                      | 0x59 0x77 (ends the hold itself)                                  | duty = max                                                                  | n/a                                           |
| Hot flag 0x100c14 bit6 (0x15ba2)     | CHIS >= 86, or SBTS >= 79, or (FANS == 0 and CPUS >= 86), for 6 s | ACPI query 0x86 -> DSDT `_Q86` calls DYTC(0x001F4001); fan profile 05/0d/15 | flag and query **yes**; profile has no effect |
| Hot flag clears (0x15c04-0x15c46)    | CPUT, CPUS, CHIS, SBTS all < 50 and FANS != 0                     | query 0x87                                                                  | yes                                           |
| EC shutdown 0x42 (0x15b3e)           | state S0, 0x100500 bit7, hot flag, **FANS == 0** for 481 s        | power off                                                                   | yes, but FANS = 70 does not count             |
| EC shutdown 0x22 (0x15a74-0x15a88)   | SB-TSI failed 65 reads                                            | power off                                                                   | yes                                           |
| EC shutdown 0x0a (0xb23e-0xb264)     | 0x1004d7 >= 65 (INFERRED battery temperature)                     | power off                                                                   | yes                                           |
| ACPI thermal zone TZ01 (DSDT ~14690) | CPUT >= 110 (`_CRT`, also in /sys)                                | OS critical shutdown                                                        | yes; whether Linux polls it was not checked   |

- **No EC rule was found that reacts to a high CPUT alone** (no throttle, no shutdown) outside the hot table.
- **PROCHOT: not found.** I did not identify the GPIO, so I cannot say the EC never drives it.
- CPU-internal throttling/THERMTRIP are hardware and not part of these files.
- The hot flag never looks at CPUT for setting.

## 8. Low speed, stall and recovery

Tachometer (0xe11e-0xe1b6): count 0x181e/f; both zero -> rpm 0; count >= 7000 -> "rpm" 7000; else 2156250/count.
FANS = rpm/100, plus 1 when the remainder >= 31, 1500 <= rpm <= 3600 and FANS >= target.
So under ~308 rpm FANS = **70**.

- **Held loop:** 70 > any target <= 45, so duty-- every 50 ms down to 0 and stays there. Restart only if the tach
  returns exactly 0. No minimum duty, no kick. READ.
- **Automatic loop:** same direction: 70 > wanted, duty-- every 800 ms to 0. `rpm` is 7000, not 0, so the 60-duty
  kick (0xe100) does not fire. It can stick at duty 0 too, even with a hot CPU. Exits: tach reads 0; wanted becomes 0
  and later nonzero _and_ tach then reads 0; full-speed flag. READ.
- Whether a really stopped rotor gives 0 or a count >= 7000 on this hardware: **unknown**.
- **0x59 0x77:** clears the hold and sets 0x100c15 bit7; within 100 ms duty = PWM maximum (0xf01842; 255 according to
  the project notes), independent of FANS. It would drive a stalled fan when a held 4500 would not. Blocked only
  during dust cleaning (0x1004ab bit3), by raw bits 0-5 left in 0x101fdd, or by the 32% test flag 0x101fe0 bit1. READ.
- `0x84` does **not** recover a FANS = 70 stall (automatic ramps down too).
- Suspend with a held target: neither loop writes the duty outside state 0x10 while held, so it keeps its last value.
  INFERRED. No code that ends the hold by itself was found (writers of 0x101fdd: 0x7cae, 0x7cc6, 0x8192, 0x81ac,
  0x9fde, 0xa000, 0xa03a, 0xa198, 0x10282); a bulk RAM clear at boot was not ruled out.
- 0x10282 is a second way to set a hold (host RAM byte 0x100f01 with bit7).

## 9. Corrections to the earlier notes

- 0x1e2a8 is not the table: it holds pointers to RAM. The data is at 0x1f630 (headers) and the 17-byte records.
- The interval index 0x101fef is the number of levels of the loaded table; the interval is chosen by current FANS.
  In practice it is constant: 3 up, 8 down.
- Automatic speeds are 0 and 2100-4200, not 2200-4200.
- The automatic control can stop the fan. "Never stops in what we saw" is a property of the temperatures seen.
- `module/fan_policy.h`: "FAN_MIN_RPM 2200, the slowest speed of the automatic tables" - the slowest nonzero table
  speed for this machine is probably 2100.

## 10. Not found / not checked

Model byte of this machine; who sets 0x10048d bit6, 0x101439 bit1, 0x101fd6/7; PROCHOT; PWM frequency and the
initialisation of 0xf01842; physical position of CPUS/CHIS/SBTS; behaviour of the tach at a true stall.
BIOS QBCN30WW changed the EC fan logic (release notes): none of this applies to it without re-reading.
