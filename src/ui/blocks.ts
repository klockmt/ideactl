import { capacityPercent, type Battery } from "../hardware/battery";
import type { Disk } from "../hardware/disk";
import type { FanControl } from "../hardware/fan";
import { batteryProblems, diskProblems, type Problems } from "../hardware/health";
import type { PowerState } from "../hardware/power";
import type { AppState } from "../state";
import { field, line, LOADING, type Line } from "./lines";

export const BLOCKS = ["Performance", "Health", "Battery", "Fan", "Firmware"] as const;
export type BlockName = (typeof BLOCKS)[number];

/** Where each block sits on the main screen. */
export const COLUMNS: readonly (readonly BlockName[])[] = [
  ["Performance", "Health"],
  ["Battery", "Fan", "Firmware"],
];

const SUMMARIES: Readonly<Record<BlockName, (state: AppState) => readonly Line[]>> = {
  Performance: (state) => [profileLine(state), ...sensorLines(state)],
  Battery: batterySummary,
  Health: healthSummary,
  Fan: fanLines,
  Firmware: firmwareSummary,
};

/** The few lines each block shows on the main screen. */
export function summaryOf(block: BlockName, state: AppState): readonly Line[] {
  return SUMMARIES[block](state);
}

function profileLine({ profile, profiles }: AppState): Line {
  if (profile !== null) return field("Profile", profile, "good");
  if (profiles === null) return LOADING;
  return line(profiles.ok ? "No active profile" : "TuneD is not running", "attention");
}

export function sensorLines({ temperatures, power }: AppState): readonly Line[] {
  if (temperatures === null) return [];
  const { cpuCelsius, gpuCelsius, cpuGigahertz } = temperatures;
  const clock = cpuGigahertz === null ? "" : `, ${cpuGigahertz.toFixed(1)} GHz`;
  return [
    ...(cpuCelsius === null ? [] : [field("CPU", `${Math.round(cpuCelsius)} °C${clock}`)]),
    ...(gpuCelsius === null ? [] : [field("Graphics", `${Math.round(gpuCelsius)} °C`)]),
    ...powerLines(power),
  ];
}

function powerLines(power: PowerState | null): readonly Line[] {
  if (power === null || power.kind === "unavailable") return [];
  if (power.kind === "applying") return [field("Power", "reading the limits…", "muted")];
  const { watts, peakLimit, sustainedLimit, temperatureLimit } = power.power;
  const limits = [`${Math.round(peakLimit)} W peak`, `${Math.round(sustainedLimit)} W`];
  return [
    field("Power", `${watts.toFixed(1)} W`),
    field("Limits", `${limits.join(", ")}, ${Math.round(temperatureLimit)} °C`),
  ];
}

function batterySummary({ battery }: AppState): readonly Line[] {
  if (battery === null) return [LOADING];
  return battery.ok ? batteryLines(battery.value) : [line(battery.reason, "attention")];
}

export function batteryLines(battery: Battery): readonly Line[] {
  const flow = battery.watts > 0 ? `, ${battery.watts.toFixed(1)} W` : "";
  const { fullWattHours, designWattHours, cycles, chargeMode } = battery;
  const energy = `${fullWattHours.toFixed(1)} of ${designWattHours.toFixed(1)} Wh`;
  return [
    field("Charge", `${Math.round(battery.percent)} %, ${battery.state}${flow}`),
    field("Capacity", `${capacityText(battery)}, ${energy}`),
    ...(cycles === null ? [] : [field("Cycles", String(cycles))]),
    ...(chargeMode === null ? [] : [field("Mode", chargeMode)]),
  ];
}

export function capacityText(battery: Pick<Battery, "fullWattHours" | "designWattHours">): string {
  return `${Math.floor(capacityPercent(battery))} %`;
}

function healthSummary({ battery, disks }: AppState): readonly Line[] {
  if (battery === null || disks === null) return [LOADING];
  return [
    battery.ok ? batteryVerdict(battery.value) : field("Battery", battery.reason, "attention"),
    ...(disks.ok ? disks.value.map(diskVerdict) : [field("Disk", disks.reason, "attention")]),
  ];
}

export function batteryVerdict(battery: Battery): Line {
  return verdict("Battery", batteryProblems(battery), capacityText(battery));
}

export function diskVerdict(disk: Disk): Line {
  return verdict("Disk", diskProblems(disk), `${disk.percentUsed} % worn`);
}

function verdict(label: string, problems: Problems, number: string): Line {
  if (problems.length === 0) return field(label, `OK, ${number}`, "good");
  return field(label, `Attention: ${problems.join(", ")}`, "attention");
}

export function fanLines(state: AppState): readonly Line[] {
  const { fanSource, fanSpeed, fanControl, canClean } = state;
  if (fanSource === null) return [LOADING];
  const speed = fanSpeed === null ? "reading…" : `${fanSpeed} rpm`;
  return [
    fanSource.kind === "none" ? line(fanSource.reason, "muted") : field("Speed", speed),
    // Without the helper or the module nothing here knows or changes the mode.
    ...(canClean || fanControl !== null ? [field("Mode", fanMode(state))] : []),
    ...(fanControl === null ? [] : heatLines(fanControl)),
  ];
}

function fanMode({ cleaningLeft, fanControl }: AppState): string {
  if (cleaningLeft !== null) return `cleaning, ${cleaningLeft} s left`;
  if (fanControl === null) return "automatic";
  const { mode, target } = fanControl;
  if (mode === "automatic") return "Lenovo automatic";
  if (mode === "held") return `held at ${target} rpm`;
  return target === 0 ? "my automatic, stopped" : `my automatic, ${target} rpm`;
}

function heatLines({ heatState, heatResponse }: FanControl): readonly Line[] {
  if (heatState === "normal") return [];
  if (heatState === "emergency") return [field("Heat", "emergency, full speed", "attention")];
  const reaction = heatResponse === "fan" ? "hot, raising the fan" : "hot, slowing the CPU";
  return [field("Heat", reaction, "attention")];
}

function firmwareSummary({ machine, bios }: AppState): readonly Line[] {
  if (machine === null) return [LOADING];
  return [field("Installed", machine.biosVersion), latestLine(bios)];
}

export function latestLine(bios: AppState["bios"]): Line {
  if (bios === null) return field("Latest", "asking Lenovo…", "muted");
  if (!bios.ok) return field("Latest", "could not check", "attention");
  const latest = bios.value.newer.at(-1);
  if (latest === undefined) return field("Latest", "up to date", "good");
  return field("Latest", `${latest.version} is out`, "attention");
}
