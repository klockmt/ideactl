import { applyChange } from "../system/change";
import type { FileStore, LineStream, Ports } from "../system/ports";
import { TESTED_PRODUCT } from "./machine";
import { findHwmon, readNumber } from "./sensors";

/** Installed by the package; the polkit policy names this same path. */
export const FAN_HELPER = "/usr/lib/ideactl/ideactl-fan";

export type FanSource =
  | { readonly kind: "kernel"; readonly path: string }
  | { readonly kind: "helper" }
  | { readonly kind: "none"; readonly reason: string };

/** Prefers the kernel's own reading, which needs no root helper. */
export async function findFanSource(files: FileStore, product: string): Promise<FanSource> {
  for (const directory of (await findHwmon(files)).values()) {
    const path = `${directory}/fan1_input`;
    if ((await readNumber(files, path)) !== null) return { kind: "kernel", path };
  }
  if (product !== TESTED_PRODUCT) {
    return { kind: "none", reason: `the kernel shows no fan on this model (${product})` };
  }
  if (await files.exists(FAN_HELPER)) return { kind: "helper" };
  return { kind: "none", reason: "needs the ideactl package installed" };
}

/** Cleaning writes to the embedded controller, so it stays on the machine it was checked on. */
export async function canCleanFan(files: FileStore, product: string): Promise<boolean> {
  return product === TESTED_PRODUCT && (await files.exists(FAN_HELPER));
}

/** What to do when the CPU gets hot while a speed is held. */
export type HeatResponse = "fan" | "cpu";

/** The speed selector, which only the kernel module of ideactl-fan-dkms offers. */
export interface FanControl {
  /** The speed held in rpm, or 0 for automatic. */
  readonly target: number;
  readonly minimum: number;
  readonly maximum: number;
  readonly heatResponse: HeatResponse;
  readonly heatState: "normal" | "hot" | "emergency";
}

/** The module's directory, or null without it. */
export async function findFanModule(files: FileStore): Promise<string | null> {
  return (await findHwmon(files)).get("ideapad_ec_fan") ?? null;
}

export async function readFanControl(
  files: FileStore,
  directory: string,
): Promise<FanControl | null> {
  const [target, minimum, maximum, response, state] = await Promise.all([
    readNumber(files, `${directory}/fan1_target`),
    readNumber(files, `${directory}/fan1_min`),
    readNumber(files, `${directory}/fan1_max`),
    files.readText(`${directory}/heat_response`),
    files.readText(`${directory}/heat_state`),
  ]);
  if (target === null || minimum === null || maximum === null) return null;
  const heatState = state?.trim();
  return {
    target,
    minimum,
    maximum,
    heatResponse: response?.trim() === "cpu" ? "cpu" : "fan",
    heatState: heatState === "hot" || heatState === "emergency" ? heatState : "normal",
  };
}

/** Holds a speed, also after the panel closes. 0 gives the fan back to the automatic control. */
export function holdFanSpeed(ports: Ports, rpm: number): Promise<string> {
  const command = ["pkexec", FAN_HELPER, "target", String(rpm)];
  return applyChange(ports, command, rpm === 0 ? "Fan on automatic" : `Fan held at ${rpm} rpm`);
}

export function setHeatResponse(ports: Ports, response: HeatResponse): Promise<string> {
  const command = ["pkexec", FAN_HELPER, "heat", response];
  const success = response === "fan" ? "Heat raises the fan" : "Heat slows the CPU";
  return applyChange(ports, command, success);
}

/** Reports the speed every second until the stream is closed. */
export function followFanSpeed(ports: Ports, onSpeed: (rpm: number) => void): LineStream {
  return ports.commands.follow(["pkexec", FAN_HELPER, "rpm"], (line) => {
    const rpm = Number(line);
    if (line !== "" && Number.isInteger(rpm)) onSpeed(rpm);
  });
}

/** A cleaning in progress. The helper runs it to the end even if the app closes. */
export interface Cleaning {
  /** Resolves with the message to show, or rejects with the helper's reason. */
  readonly finished: Promise<string>;
  cancel(): void;
}

export function startCleaning(ports: Ports, onSecondsLeft: (seconds: number) => void): Cleaning {
  const command = ["pkexec", FAN_HELPER, "clean"];
  if (ports.dryRun) {
    const message = `DRY_RUN: would run ${command.join(" ")}`;
    return { finished: Promise.resolve(message), cancel: () => {} };
  }
  let cancelled = false;
  const stream = ports.commands.follow(command, (line) => onSecondsLeft(Number(line)));
  return {
    finished: stream.finished.then(({ code, stderr }) => {
      if (code !== 0) throw new Error(stderr.trim() || "the fan helper failed");
      return cancelled ? "Cleaning cancelled, fan on automatic" : "Fan cleaned, back on automatic";
    }),
    cancel: () => {
      cancelled = true;
      stream.send("cancel");
    },
  };
}
