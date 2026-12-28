import { busCommand, callBus, firstResult, textsFrom, type BusTarget } from "../system/busctl";
import { applyChange } from "../system/change";
import type { CommandRunner, FileStore, Ports } from "../system/ports";

const TUNED: BusTarget = {
  service: "com.redhat.tuned",
  path: "/Tuned",
  interface: "com.redhat.tuned.control",
};

/** The profiles of tuned-next. TuneD brings some 40 more, nearly all for servers. */
export const LAPTOP_PROFILES = ["Ultra-Saver", "Balanced", "Gaming-mode", "Kernel-comp"] as const;

/** Read from the file, not D-Bus: it is asked every second and also follows other programs. */
export async function readActiveProfile(files: FileStore): Promise<string | null> {
  return (await files.readText("/etc/tuned/active_profile"))?.trim() || null;
}

/** The tuned-next profiles when they are installed, otherwise everything TuneD has. */
export async function listProfiles(commands: CommandRunner): Promise<readonly string[]> {
  const installed = textsFrom(await callBus(commands, TUNED, "profiles"));
  const laptop = LAPTOP_PROFILES.filter((name) => installed.includes(name));
  return laptop.length > 0 ? laptop : installed;
}

/**
 * Switches through TuneD and nothing else: a direct write to platform_profile would leave
 * ryzen-klock with the wrong power limits.
 */
export function switchProfile(ports: Ports, profile: string): Promise<string> {
  const command = busCommand(TUNED, "switch_profile", "s", profile);
  return applyChange(ports, command, `Profile set to ${profile}`, throwIfRefused);
}

/** TuneD answers a refused switch with a normal reply: `[false, "reason"]`. */
function throwIfRefused(stdout: string): void {
  const reply = firstResult(stdout);
  if (!Array.isArray(reply) || reply[0] !== true) {
    throw new Error(`TuneD refused the profile: ${Array.isArray(reply) ? reply[1] : stdout}`);
  }
}
