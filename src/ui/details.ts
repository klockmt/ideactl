import { setChargeMode } from "../hardware/battery";
import { supportPage, type BiosRelease } from "../hardware/bios";
import type { Disk } from "../hardware/disk";
import {
  followCurve,
  holdFanSpeed,
  setHeatResponse,
  type FanControl,
  type HeatResponse,
} from "../hardware/fan";
import type { CapacityRecord } from "../hardware/history";
import { switchProfile } from "../hardware/tuned";
import type { AppState } from "../state";
import { applyChange } from "../system/change";
import type { Ports } from "../system/ports";
import {
  batteryLines,
  batteryVerdict,
  capacityText,
  diskVerdict,
  fanLines,
  latestLine,
  sensorLines,
  type BlockName,
} from "./blocks";
import { field, line, LOADING, type Line } from "./lines";

const HISTORY_ROWS = 10;

/** Detached: without a desktop, xdg-open lasts as long as the browser it starts. */
const OPEN_IN_BROWSER = ["sh", "-c", 'setsid -f xdg-open "$1" >/dev/null 2>&1', "sh"] as const;

const CHARGE_MODE_LABELS: Readonly<Record<string, string>> = {
  Fast: "Fast: charges quicker",
  "Long Life": "Long Life: stops before full, best when always plugged in",
};

// Not 1500: there the fan swings between 1400 and 1600.
const FAN_SPEEDS: readonly number[] = [1000, 1200, 1800, 2200, 2500, 3000, 3500, 4000, 4500, 4700];

const HEAT_CHOICES: readonly (readonly [HeatResponse, string])[] = [
  ["fan", "When hot: raise the fan"],
  ["cpu", "When hot: slow the CPU"],
];

const CONTROL_NOTES: readonly Line[] = [
  line(""),
  line("My automatic stops the fan while it is cool, and stays after a reboot.", "muted"),
  line("A held speed stays after this panel closes, until a suspend or a reboot.", "muted"),
  line("Hot is 85 °C. At 100 °C the fan goes to full speed in any case.", "muted"),
];

export type Action =
  | { readonly kind: "run"; readonly run: (ports: Ports) => Promise<string> }
  /** Asks first: it is loud and disturbs the cooling. */
  | { readonly kind: "clean" }
  /** Opens the table of the user's automatic mode. */
  | { readonly kind: "edit-curve" };

export interface Option {
  readonly label: string;
  /** Null for a plain action, which is never "the current one". */
  readonly active: boolean | null;
  readonly action: Action;
}

export interface Detail {
  readonly lines: readonly Line[];
  readonly options: readonly Option[];
}

const DETAILS: Readonly<Record<BlockName, (state: AppState) => Detail>> = {
  Performance: performanceDetail,
  Battery: batteryDetail,
  Health: healthDetail,
  Fan: fanDetail,
  Firmware: firmwareDetail,
};

/** What a block shows once opened: more lines, and what can be changed there. */
export function detailOf(block: BlockName, state: AppState): Detail {
  return DETAILS[block](state);
}

function runs(
  label: string,
  active: boolean | null,
  run: (ports: Ports) => Promise<string>,
): Option {
  return { label, active, action: { kind: "run", run } };
}

function performanceDetail(state: AppState): Detail {
  const { profiles, profile } = state;
  if (profiles !== null && !profiles.ok) {
    const missing = line("TuneD switches the profiles. Install and start it.", "attention");
    return { lines: [...sensorLines(state), missing], options: [] };
  }
  return {
    lines: sensorLines(state),
    options: (profiles?.value ?? []).map((name) =>
      runs(name, name === profile, (ports) => switchProfile(ports, name)),
    ),
  };
}

function batteryDetail({ battery, history }: AppState): Detail {
  if (battery === null) return { lines: [LOADING], options: [] };
  if (!battery.ok) return { lines: [line(battery.reason, "attention")], options: [] };
  const { path, chargeMode, chargeModes } = battery.value;
  return {
    lines: [...batteryLines(battery.value), line(""), ...historyLines(history)],
    options: chargeModes.map((mode) =>
      runs(CHARGE_MODE_LABELS[mode] ?? mode, mode === chargeMode, (ports) =>
        setChargeMode(ports, path, mode),
      ),
    ),
  };
}

function historyLines(history: readonly CapacityRecord[]): readonly Line[] {
  if (history.length === 0) return [];
  const rows = history.slice(-HISTORY_ROWS).map((record) => {
    const energy = `${record.fullWattHours.toFixed(1)} Wh`;
    const cycles = record.cycles === null ? "" : `  ${record.cycles} cycles`;
    return line(`${record.day}  ${capacityText(record).padStart(5)}  ${energy}${cycles}`);
  });
  return [line("Capacity on the days this panel was opened", "muted"), ...rows];
}

function healthDetail({ battery, disks }: AppState): Detail {
  if (battery === null || disks === null) return { lines: [LOADING], options: [] };
  const rule = "Attention means: battery under 80 %, disk 80 % worn, or any disk error.";
  return {
    lines: [
      battery.ok ? batteryVerdict(battery.value) : line(battery.reason, "attention"),
      ...(disks.ok ? disks.value.flatMap(diskLines) : [line(disks.reason, "attention")]),
      line(""),
      line(rule, "muted"),
    ],
    options: [],
  };
}

function diskLines(disk: Disk): readonly Line[] {
  return [
    diskVerdict(disk),
    line(""),
    line(disk.model),
    field("Written", `${(disk.writtenBytes / 1e12).toFixed(1)} TB`),
    field("Used for", `${disk.hours} hours`),
    field("Errors", String(disk.mediaErrors)),
  ];
}

function fanDetail(state: AppState): Detail {
  const { fanControl, canClean } = state;
  const clean: Option = {
    label: "Clean the dust for 1 minute",
    active: null,
    action: { kind: "clean" },
  };
  return {
    lines: [...fanLines(state), ...(fanControl === null ? [] : controlLines(fanControl))],
    options: [
      ...(fanControl === null ? [] : [...speedOptions(fanControl), ...heatOptions(fanControl)]),
      ...(canClean ? [clean] : []),
    ],
  };
}

function controlLines({ boardCelsius }: FanControl): readonly Line[] {
  const board = boardCelsius === null ? [] : [field("Board", `${boardCelsius} °C`)];
  return [...board, ...CONTROL_NOTES];
}

function speedOptions({ mode, target, minimum, maximum }: FanControl): readonly Option[] {
  const offered = FAN_SPEEDS.filter((rpm) => rpm >= minimum && rpm <= maximum);
  return [
    runs("Lenovo automatic", mode === "automatic", (ports) => holdFanSpeed(ports, 0)),
    runs("My automatic", mode === "curve", (ports) => followCurve(ports)),
    { label: "Change my automatic", active: null, action: { kind: "edit-curve" } },
    ...offered.map((rpm) =>
      runs(`${rpm} rpm`, mode === "held" && rpm === target, (ports) => holdFanSpeed(ports, rpm)),
    ),
  ];
}

function heatOptions({ heatResponse }: FanControl): readonly Option[] {
  return HEAT_CHOICES.map(([response, label]) =>
    runs(label, response === heatResponse, (ports) => setHeatResponse(ports, response)),
  );
}

function firmwareDetail({ machine, bios }: AppState): Detail {
  if (machine === null) return { lines: [LOADING], options: [] };
  const page = supportPage(machine.biosVersion);
  return {
    lines: [
      field("Installed", `${machine.biosVersion}, ${machine.biosDate}`),
      latestLine(bios),
      ...(bios !== null && !bios.ok ? [line(bios.reason, "muted")] : []),
      ...(bios?.ok ? bios.value.newer.flatMap(releaseLines) : []),
      line(""),
      line("Lenovo only publishes a Windows installer.", "muted"),
      line("An update may reset the settings changed in the BIOS.", "muted"),
    ],
    options: [
      runs("Open Lenovo's page", null, (ports) =>
        applyChange(ports, [...OPEN_IN_BROWSER, page], `Opened ${page}`),
      ),
    ],
  };
}

function releaseLines({ version, changes }: BiosRelease): readonly Line[] {
  return [line(""), line(version), ...changes.map((change) => line(`  ${change}`))];
}
