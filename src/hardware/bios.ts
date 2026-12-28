import { isRecord } from "../system/busctl";
import type { HttpClient, Ports } from "../system/ports";
import { localDay } from "./calendar";

const DOWNLOADS = "https://download.lenovo.com/consumer/mobiles";
const SUPPORT_PAGES: Readonly<Record<string, string>> = {
  QBCN: "https://support.lenovo.com/us/en/downloads/ds573329",
};

/**
 * Lenovo skips numbers (QBCN31WW was never published), so one missing page does not mean the end.
 * shortcut: more than 10 numbers skipped in a row would hide an update, raise it if that happens.
 */
const NUMBERS_AHEAD = 10;

export interface BiosRelease {
  readonly version: string;
  readonly changes: readonly string[];
}

export interface BiosCheck {
  readonly installed: string;
  readonly day: string;
  /** Releases after the installed one, oldest first. */
  readonly newer: readonly BiosRelease[];
}

interface BiosVersion {
  readonly family: string;
  readonly number: number;
}

/** "QBCN29WW" is number 29 of the QBCN family. Other formats return null. */
export function parseBiosVersion(version: string): BiosVersion | null {
  const match = /^([A-Z0-9]{4})(\d{2})WW$/.exec(version);
  return match?.[1] && match[2] ? { family: match[1], number: Number(match[2]) } : null;
}

export function supportPage(installed: string): string {
  const family = parseBiosVersion(installed)?.family ?? "";
  return SUPPORT_PAGES[family] ?? "https://support.lenovo.com";
}

/** Asks Lenovo at most once a day. A failed check is not kept, so the next start tries again. */
export async function checkBiosDaily(ports: Ports, installed: string): Promise<BiosCheck> {
  const path = `${ports.stateDirectory}/bios.json`;
  const day = localDay(ports.now());
  const last = parseCheck(await ports.files.readText(path));
  if (last?.day === day && last.installed === installed) return last;
  const check = { installed, day, newer: await findNewerReleases(ports.http, installed) };
  if (!ports.dryRun) await ports.files.writeText(path, JSON.stringify(check));
  return check;
}

/**
 * Looks for the release notes of the next versions. The address pattern is not documented, so the
 * installed version is looked up first: if it is missing, nothing can be said about newer ones.
 */
export async function findNewerReleases(
  http: HttpClient,
  installed: string,
): Promise<readonly BiosRelease[]> {
  const version = parseBiosVersion(installed);
  if (version === null) throw new Error(`BIOS ${installed} does not follow Lenovo's numbering`);
  if ((await readNotes(http, installed)) === null) {
    throw new Error(`Lenovo's server does not list ${installed}`);
  }
  const ahead = Array.from({ length: NUMBERS_AHEAD }, (_, index) => version.number + index + 1);
  const names = ahead.map((number) => `${version.family}${String(number).padStart(2, "0")}WW`);
  const notes = await Promise.all(names.map((name) => readNotes(http, name)));
  return names.flatMap((name, index) => {
    const text = notes[index];
    return typeof text === "string" ? [{ version: name, changes: parseChanges(text) }] : [];
  });
}

async function readNotes(http: HttpClient, version: string): Promise<string | null> {
  const reply = await http.get(`${DOWNLOADS}/${version.toLowerCase()}.txt`);
  if (reply.status === 200) return reply.body;
  if (reply.status === 404) return null;
  throw new Error(`Lenovo's server answered ${reply.status} for ${version}`);
}

/** Takes the "1) …" items after "Summary of changes", without the empty "N/A" ones. */
export function parseChanges(notes: string): readonly string[] {
  const summary = notes.split(/summary of changes/i)[1] ?? "";
  return summary.split("\n").flatMap((line) => {
    const item = /^\s*\d+\)\s*(.+)$/.exec(printable(line))?.[1]?.trim();
    return item && item.toUpperCase() !== "N/A" ? [item] : [];
  });
}

/** The text comes from the network and goes to a terminal: drop control characters. */
function printable(text: string): string {
  return text.replace(/[^\x20-\x7e]/g, "");
}

function parseCheck(text: string | null): BiosCheck | null {
  try {
    const value: unknown = JSON.parse(text ?? "");
    return isBiosCheck(value) ? value : null;
  } catch {
    return null;
  }
}

function isBiosCheck(value: unknown): value is BiosCheck {
  return (
    isRecord(value) &&
    typeof value.installed === "string" &&
    typeof value.day === "string" &&
    Array.isArray(value.newer) &&
    value.newer.every(
      (release) =>
        isRecord(release) && typeof release.version === "string" && Array.isArray(release.changes),
    )
  );
}
