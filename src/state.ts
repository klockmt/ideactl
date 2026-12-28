import type { Battery } from "./hardware/battery";
import type { BiosCheck } from "./hardware/bios";
import type { Disk } from "./hardware/disk";
import type { FanControl, FanSource } from "./hardware/fan";
import type { CapacityRecord } from "./hardware/history";
import type { Machine } from "./hardware/machine";
import type { PowerState } from "./hardware/power";
import type { Reading } from "./hardware/reading";
import type { Temperatures } from "./hardware/sensors";

/** Everything the screen shows. Null means it was not read yet. */
export interface AppState {
  readonly machine: Machine | null;
  readonly profile: string | null;
  readonly profiles: Reading<readonly string[]> | null;
  readonly temperatures: Temperatures | null;
  readonly power: PowerState | null;
  readonly battery: Reading<Battery> | null;
  readonly history: readonly CapacityRecord[];
  readonly disks: Reading<readonly Disk[]> | null;
  readonly fanSource: FanSource | null;
  readonly fanSpeed: number | null;
  /** Null without the kernel module. */
  readonly fanControl: FanControl | null;
  readonly canClean: boolean;
  /** Seconds left of a cleaning, or null when none is running. */
  readonly cleaningLeft: number | null;
  readonly bios: Reading<BiosCheck> | null;
}

export const EMPTY_STATE: AppState = {
  machine: null,
  profile: null,
  profiles: null,
  temperatures: null,
  power: null,
  battery: null,
  history: [],
  disks: null,
  fanSource: null,
  fanSpeed: null,
  fanControl: null,
  canClean: false,
  cleaningLeft: null,
  bios: null,
};
