/** One step of the user's automatic mode: it starts at either temperature. */
export interface FanLevel {
  readonly rpm: number;
  readonly cpu: number;
  readonly board: number;
}

/**
 * Reads the kernel module's table, or null when it is not one.
 *
 * @example parseCurve("1000:65:46 1800:70:48")?.[0] // { rpm: 1000, cpu: 65, board: 46 }
 */
export function parseCurve(text: string): readonly FanLevel[] | null {
  const levels = text.trim().split(/\s+/).map(parseLevel);
  return levels.every((level) => level !== null) ? levels : null;
}

function parseLevel(text: string): FanLevel | null {
  const [, rpm, cpu, board] = /^(\d+):(\d+):(\d+)$/.exec(text) ?? [];
  if (rpm === undefined || cpu === undefined || board === undefined) return null;
  return { rpm: Number(rpm), cpu: Number(cpu), board: Number(board) };
}

export function formatCurve(levels: readonly FanLevel[]): string {
  return levels.map(({ rpm, cpu, board }) => `${rpm}:${cpu}:${board}`).join(" ");
}
