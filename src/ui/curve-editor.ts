import type { FanControl } from "../hardware/fan";
import type { FanLevel } from "../hardware/fan-curve";
import { line, type Line } from "./lines";

type Column = keyof FanLevel;

const COLUMNS: readonly Column[] = ["rpm", "cpu", "board"];
const STEP: Readonly<Record<Column, number>> = { rpm: 100, cpu: 1, board: 1 };
/** The same limits as fan_curve.h, which refuses anything else. */
const CPU_LIMITS = [40, 85] as const;
const BOARD_LIMITS = [30, 70] as const;

export const EDITOR_HELP =
  "↑↓ level   Tab column   ←→ change   Enter saves and uses it   Esc cancels";

/** The table while the user changes it. Nothing reaches the fan before it is saved. */
export interface CurveEdit {
  readonly levels: readonly FanLevel[];
  readonly row: number;
  readonly column: Column;
}

export function editCurve({ curve }: FanControl): CurveEdit {
  return { levels: curve, row: 0, column: "cpu" };
}

export function moveRow(edit: CurveEdit, step: number): CurveEdit {
  return { ...edit, row: clamp(edit.row + step, 0, edit.levels.length - 1) };
}

export function nextColumn(edit: CurveEdit): CurveEdit {
  const next = COLUMNS[(COLUMNS.indexOf(edit.column) + 1) % COLUMNS.length];
  return { ...edit, column: next ?? edit.column };
}

/** Stays between the levels around it, so the table is always one the module accepts. */
export function changeValue(edit: CurveEdit, direction: number, control: FanControl): CurveEdit {
  const { levels, row, column } = edit;
  const [lowest, highest] = limitsOf(column, control);
  const minimum = levels[row - 1]?.[column] ?? lowest;
  const maximum = levels[row + 1]?.[column] ?? highest;
  const change = (level: FanLevel): FanLevel => ({
    ...level,
    [column]: clamp(level[column] + direction * STEP[column], minimum, maximum),
  });
  return { ...edit, levels: levels.map((level, index) => (index === row ? change(level) : level)) };
}

function limitsOf(column: Column, { minimum, maximum }: FanControl): readonly [number, number] {
  if (column === "rpm") return [minimum, maximum];
  return column === "cpu" ? CPU_LIMITS : BOARD_LIMITS;
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.min(Math.max(value, minimum), maximum);
}

export function editorLines(edit: CurveEdit): readonly Line[] {
  return [
    line("    Speed        CPU from   or board from", "muted"),
    line("    stopped      below that", "muted"),
    ...edit.levels.map((level, index) => levelLine(level, index === edit.row ? edit.column : null)),
    line(""),
    line("Whichever is reached first starts a level. It ends 5 °C (CPU) and 4 °C", "muted"),
    line("(board) lower. The fan stops 10 °C below its first level on the CPU.", "muted"),
  ];
}

function levelLine(level: FanLevel, chosen: Column | null): Line {
  const cell = (column: Column, text: string) => (column === chosen ? `[${text}]` : ` ${text} `);
  const cells = [
    cell("rpm", `${level.rpm} rpm`),
    cell("cpu", `${level.cpu} °C`),
    cell("board", `${level.board} °C`),
  ];
  const mark = chosen === null ? " " : "›";
  return line(`${mark}  ${cells.join("   ")}`, chosen === null ? "normal" : "good");
}
