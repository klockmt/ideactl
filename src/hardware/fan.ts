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
