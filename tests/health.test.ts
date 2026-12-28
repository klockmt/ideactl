import { describe, expect, test } from "bun:test";
import type { Battery } from "../src/hardware/battery";
import { readDisks, type Disk } from "../src/hardware/disk";
import { batteryProblems, diskProblems } from "../src/hardware/health";
import { FakeCommands } from "./fakes";

const DISK: Disk = {
  model: "SAMSUNG MZAMX512HCLV-00BL2",
  percentUsed: 20,
  hours: 1140,
  writtenBytes: 6_841_523_200_000,
  mediaErrors: 0,
  warnings: [],
};

function batteryHolding(fullWattHours: number): Battery {
  return {
    path: "/battery_BAT0",
    percent: 97,
    state: "full",
    watts: 0,
    fullWattHours,
    designWattHours: 50,
    cycles: 64,
    chargeMode: null,
    chargeModes: [],
  };
}

describe("disks", () => {
  test("reads the NVMe disk and skips the USB one", async () => {
    const commands = new FakeCommands()
      .answerBus("GetManagedObjects", {
        "/org/freedesktop/UDisks2/drives/internal": {
          "org.freedesktop.UDisks2.Drive": { Model: { data: DISK.model } },
          "org.freedesktop.UDisks2.NVMe.Controller": {
            SmartPowerOnHours: { data: 1140 },
            SmartCriticalWarning: { data: [] },
          },
        },
        "/org/freedesktop/UDisks2/drives/usb": {
          "org.freedesktop.UDisks2.Drive": { Model: { data: "USB disk" } },
        },
      })
      .answerBus("SmartGetAttributes", {
        percent_used: { data: 20 },
        total_data_written: { data: 6_841_523_200_000 },
        media_errors: { data: 0 },
      });
    expect(await readDisks(commands)).toEqual([DISK]);
  });
});

describe("health", () => {
  test("a battery needs attention below 80 % of the factory capacity", () => {
    expect(batteryProblems(batteryHolding(40))).toEqual([]);
    expect(batteryProblems(batteryHolding(39.9))).toEqual(["holds 79 % of its factory capacity"]);
  });

  test("a disk needs attention from 80 % of wear", () => {
    expect(diskProblems({ ...DISK, percentUsed: 79 })).toEqual([]);
    expect(diskProblems({ ...DISK, percentUsed: 80 })).toEqual(["80 % worn"]);
  });

  test("a disk needs attention for any error or warning", () => {
    expect(diskProblems({ ...DISK, mediaErrors: 1, warnings: ["spare"] })).toEqual([
      "warns about spare",
      "1 read or write errors",
    ]);
  });
});
