import {
  busCommand,
  callBus,
  numberIn,
  readBusProperties,
  textsFrom,
  type BusProperties,
  type BusTarget,
} from "../system/busctl";
import { applyChange } from "../system/change";
import type { CommandRunner, Ports } from "../system/ports";

const UPOWER: BusTarget = {
  service: "org.freedesktop.UPower",
  path: "/org/freedesktop/UPower",
  interface: "org.freedesktop.UPower",
};

/** UPower's numbers for the State property. */
const STATES: Readonly<Record<number, string>> = {
  1: "charging",
  2: "discharging",
  3: "empty",
  4: "full",
  5: "not charging",
  6: "not charging",
};

/** UPower's numbers for ChargeStrategy: bit N of the kernel's power_supply charge types. */
const STRATEGIES: Readonly<Record<number, string>> = {
  8: "Fast",
  16: "Standard",
  128: "Long Life",
};

export interface Battery {
  readonly path: string;
  readonly percent: number;
  readonly state: string;
  readonly watts: number;
  readonly fullWattHours: number;
  readonly designWattHours: number;
  readonly cycles: number | null;
  readonly chargeMode: string | null;
  readonly chargeModes: readonly string[];
}

/** Share of the factory capacity that is left. A new battery may be a little above 100. */
export function capacityPercent(
  battery: Pick<Battery, "fullWattHours" | "designWattHours">,
): number {
  return (battery.fullWattHours / battery.designWattHours) * 100;
}

export async function findBattery(commands: CommandRunner): Promise<string | null> {
  const devices = textsFrom(await callBus(commands, UPOWER, "EnumerateDevices"));
  return devices.find((path) => path.includes("/battery_BAT")) ?? null;
}

export async function readBattery(commands: CommandRunner, path: string): Promise<Battery> {
  const properties = await readBusProperties(commands, deviceAt(path));
  const cycles = numberIn(properties, "ChargeCycles");
  return {
    path,
    percent: numberIn(properties, "Percentage"),
    state: STATES[numberIn(properties, "State")] ?? "unknown",
    watts: numberIn(properties, "EnergyRate"),
    fullWattHours: numberIn(properties, "EnergyFull"),
    designWattHours: numberIn(properties, "EnergyFullDesign"),
    cycles: cycles >= 0 ? cycles : null,
    ...chargeModesIn(properties),
  };
}

/** UPower before 1.91 has no charge strategy: the battery then shows without modes. */
function chargeModesIn(properties: BusProperties): Pick<Battery, "chargeMode" | "chargeModes"> {
  const supported = properties.get("ChargeStrategiesSupported");
  if (typeof supported !== "number") return { chargeMode: null, chargeModes: [] };
  const bits = Object.keys(STRATEGIES).map(Number);
  return {
    chargeMode: STRATEGIES[numberIn(properties, "ChargeStrategy")] ?? null,
    chargeModes: bits.flatMap((bit) => ((supported & bit) !== 0 ? (STRATEGIES[bit] ?? []) : [])),
  };
}

export function setChargeMode(ports: Ports, batteryPath: string, mode: string): Promise<string> {
  const command = busCommand(deviceAt(batteryPath), "SetChargeStrategy", "s", mode);
  return applyChange(ports, command, `Charge mode set to ${mode}`);
}

function deviceAt(path: string): BusTarget {
  return { service: UPOWER.service, path, interface: "org.freedesktop.UPower.Device" };
}
