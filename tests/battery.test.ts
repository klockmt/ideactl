import { describe, expect, test } from "bun:test";
import {
  capacityPercent,
  findBattery,
  readBattery,
  setChargeMode,
  type Battery,
} from "../src/hardware/battery";
import { recordCapacity } from "../src/hardware/history";
import { fakePorts, FakeCommands } from "./fakes";

const PATH = "/org/freedesktop/UPower/devices/battery_BAT0";
const HISTORY = "/state/ideactl/battery.jsonl";

const BATTERY: Battery = {
  path: PATH,
  percent: 97,
  state: "full",
  watts: 0,
  fullWattHours: 50.74,
  designWattHours: 50,
  cycles: 64,
  chargeMode: "Fast",
  chargeModes: ["Fast", "Standard", "Long Life"],
};

function upowerReply(overrides: Record<string, number> = {}): Record<string, { data: number }> {
  const values = {
    Percentage: 97,
    State: 4,
    EnergyRate: 0,
    EnergyFull: 50.74,
    EnergyFullDesign: 50,
    ChargeCycles: 64,
    ChargeStrategy: 8,
    ChargeStrategiesSupported: 152,
    ...overrides,
  };
  return Object.fromEntries(Object.entries(values).map(([name, data]) => [name, { data }]));
}

describe("battery", () => {
  test("finds the laptop battery among the UPower devices", async () => {
    const commands = new FakeCommands().answerBus("EnumerateDevices", [
      "/org/freedesktop/UPower/devices/line_power_ADP0",
      PATH,
    ]);
    expect(await findBattery(commands)).toBe(PATH);
  });

  test("reads charge, capacity and the charge modes the laptop accepts", async () => {
    const commands = new FakeCommands().answerBus("GetAll", upowerReply());
    expect(await readBattery(commands, PATH)).toEqual(BATTERY);
  });

  test("shows unknown cycles as missing, not as -1", async () => {
    const commands = new FakeCommands().answerBus("GetAll", upowerReply({ ChargeCycles: -1 }));
    expect((await readBattery(commands, PATH)).cycles).toBeNull();
  });

  test("works without charge modes on an older UPower", async () => {
    const reply = upowerReply();
    delete reply.ChargeStrategiesSupported;
    const commands = new FakeCommands().answerBus("GetAll", reply);
    expect(await readBattery(commands, PATH)).toMatchObject({ chargeMode: null, chargeModes: [] });
  });

  test("compares the capacity with the factory one", () => {
    expect(capacityPercent(BATTERY)).toBeCloseTo(101.48);
  });

  test("sets the charge mode through UPower", async () => {
    const ports = fakePorts();
    ports.commands.answer("SetChargeStrategy", "");
    expect(await setChargeMode(ports, PATH, "Long Life")).toBe("Charge mode set to Long Life");
    expect(ports.commands.calls[0]).toEndWith("Device SetChargeStrategy s Long Life");
  });
});

describe("capacity history", () => {
  test("records once a day", async () => {
    const ports = fakePorts();
    await recordCapacity(ports, BATTERY);
    const records = await recordCapacity(ports, { ...BATTERY, fullWattHours: 49 });
    expect(records).toEqual([
      { day: "2026-12-28", fullWattHours: 50.74, designWattHours: 50, cycles: 64 },
    ]);
  });

  test("keeps older days and lines it cannot read", async () => {
    const ports = fakePorts();
    const older = '{"day":"2026-12-01","fullWattHours":51,"designWattHours":50,"cycles":60}';
    ports.files.put(HISTORY, `${older}\nnot json`);
    const records = await recordCapacity(ports, BATTERY);
    expect(records.map((record) => record.day)).toEqual(["2026-12-01", "2026-12-28"]);
    expect(await ports.files.readText(HISTORY)).toStartWith(`${older}\nnot json\n{`);
  });

  test("writes nothing under DRY_RUN=1", async () => {
    const ports = fakePorts({ dryRun: true });
    expect(await recordCapacity(ports, BATTERY)).toHaveLength(1);
    expect(ports.files.contents.size).toBe(0);
  });
});
