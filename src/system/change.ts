import type { Ports } from "./ports";

/**
 * Runs a command that changes the system and returns the message to show.
 * With DRY_RUN=1 it only tells what it would run. `verify` throws when the command ended well
 * but its reply says the change was refused.
 *
 *     await applyChange(ports, ["busctl", …], "Profile set to Balanced")
 */
export async function applyChange(
  ports: Ports,
  argv: readonly string[],
  success: string,
  verify: (stdout: string) => void = () => {},
): Promise<string> {
  if (ports.dryRun) return `DRY_RUN: would run ${argv.join(" ")}`;
  const result = await ports.commands.run(argv);
  if (result.code !== 0) throw new Error(result.stderr.trim() || `${argv[0]} failed`);
  verify(result.stdout);
  return success;
}
