import { capacityPercent, type Battery } from "./battery";
import type { Disk } from "./disk";

const MINIMUM_CAPACITY_PERCENT = 80;
const MAXIMUM_WEAR_PERCENT = 80;

/** What needs attention. Empty means healthy. */
export type Problems = readonly string[];

export function batteryProblems(battery: Battery): Problems {
  const capacity = capacityPercent(battery);
  if (capacity >= MINIMUM_CAPACITY_PERCENT) return [];
  return [`holds ${Math.floor(capacity)} % of its factory capacity`];
}

export function diskProblems(disk: Disk): Problems {
  const problems = disk.warnings.map((warning) => `warns about ${warning}`);
  if (disk.percentUsed >= MAXIMUM_WEAR_PERCENT) problems.push(`${disk.percentUsed} % worn`);
  if (disk.mediaErrors > 0) problems.push(`${disk.mediaErrors} read or write errors`);
  return problems;
}
