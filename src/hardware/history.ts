import { isRecord } from "../system/busctl";
import type { Ports } from "../system/ports";
import type { Battery } from "./battery";
import { localDay } from "./calendar";

/** The battery's real capacity on one day. */
export interface CapacityRecord {
  readonly day: string;
  readonly fullWattHours: number;
  readonly designWattHours: number;
  readonly cycles: number | null;
}

/** Adds today's capacity, at most once a day, and returns every record, oldest first. */
export async function recordCapacity(
  ports: Ports,
  battery: Battery,
): Promise<readonly CapacityRecord[]> {
  const path = `${ports.stateDirectory}/battery.jsonl`;
  const text = (await ports.files.readText(path)) ?? "";
  const records = text.split("\n").flatMap(parseRecord);
  const today = localDay(ports.now());
  if (records.some((record) => record.day === today)) return records;
  const { fullWattHours, designWattHours, cycles } = battery;
  const added: CapacityRecord = { day: today, fullWattHours, designWattHours, cycles };
  if (!ports.dryRun) await ports.files.writeText(path, appendLine(text, JSON.stringify(added)));
  return [...records, added];
}

/** Keeps the lines this version cannot read: they may come from a newer one. */
function appendLine(text: string, line: string): string {
  const separator = text === "" || text.endsWith("\n") ? "" : "\n";
  return `${text}${separator}${line}\n`;
}

function parseRecord(line: string): readonly CapacityRecord[] {
  try {
    const value: unknown = JSON.parse(line);
    return isCapacityRecord(value) ? [value] : [];
  } catch {
    return [];
  }
}

function isCapacityRecord(value: unknown): value is CapacityRecord {
  return (
    isRecord(value) &&
    typeof value.day === "string" &&
    typeof value.fullWattHours === "number" &&
    typeof value.designWattHours === "number" &&
    (value.cycles === null || typeof value.cycles === "number")
  );
}
