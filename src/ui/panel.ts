import { createMemo, createSignal, type Accessor } from "solid-js";
import { followCurve, startCleaning, type Cleaning } from "../hardware/fan";
import { attempt, type Reading } from "../hardware/reading";
import { Monitor } from "../monitor";
import { EMPTY_STATE, type AppState } from "../state";
import type { Ports } from "../system/ports";
import { BLOCKS, COLUMNS, type BlockName } from "./blocks";
import {
  changeValue,
  editCurve,
  EDITOR_HELP,
  editorLines,
  moveRow,
  nextColumn,
  type CurveEdit,
} from "./curve-editor";
import { detailOf, type Action, type Detail } from "./details";
import { line, type Line } from "./lines";

const CLEANING_QUESTION = "The fan gets loud and slows down in turns. Enter starts, Esc cancels.";

/** What the screen draws and the two things it can report: a key or a click. */
export interface Panel {
  readonly state: Accessor<AppState>;
  readonly selected: Accessor<BlockName>;
  readonly opened: Accessor<boolean>;
  readonly detail: Accessor<Detail>;
  readonly cursor: Accessor<number>;
  readonly message: Accessor<Line | null>;
  start(): Promise<void>;
  stop(): void;
  press(key: string): void;
  open(block: BlockName): void;
  choose(index: number): void;
}

/** Holds the selection and turns keys into actions. It knows nothing about drawing. */
export function createPanel(ports: Ports, quit: () => void): Panel {
  const [state, setState] = createSignal<AppState>(EMPTY_STATE);
  const [selected, setSelected] = createSignal<BlockName>("Performance");
  const [opened, setOpened] = createSignal(false);
  const [cursor, setCursor] = createSignal(0);
  const [asking, setAsking] = createSignal(false);
  const [message, setMessage] = createSignal<Line | null>(null);
  const [edit, setEdit] = createSignal<CurveEdit | null>(null);
  const detail = createMemo<Detail>(() => {
    const table = edit();
    return table === null
      ? detailOf(selected(), state())
      : { lines: editorLines(table), options: [] };
  });
  const publish = (change: Partial<AppState>) => void setState((now) => ({ ...now, ...change }));
  const monitor = new Monitor(ports, publish);
  let cleaning: Cleaning | null = null;

  function open(block: BlockName): void {
    setSelected(block);
    setCursor(
      Math.max(
        0,
        detail().options.findIndex((option) => option.active),
      ),
    );
    setMessage(null);
    setOpened(true);
  }

  /** Esc undoes one thing at a time: the question, the cleaning, then the open block. */
  function goBack(): void {
    if (asking()) {
      setAsking(false);
      setMessage(null);
    } else if (cleaning !== null) {
      cleaning.cancel();
    } else {
      setOpened(false);
      setMessage(null);
    }
  }

  function choose(index: number): void {
    const option = detail().options[index];
    if (option === undefined) return;
    setCursor(index);
    void perform(option.action);
  }

  async function perform(action: Action): Promise<void> {
    if (action.kind === "clean") return clean();
    if (action.kind === "edit-curve") return startEdit();
    setMessage(line("working…", "muted"));
    report(await attempt(() => action.run(ports)));
    await monitor.refreshBattery();
  }

  function startEdit(): void {
    const { fanControl } = state();
    if (fanControl === null) return;
    setEdit(editCurve(fanControl));
    setMessage(line(EDITOR_HELP, "muted"));
  }

  function endEdit(): void {
    setEdit(null);
    setMessage(null);
  }

  function saveEdit({ levels }: CurveEdit): void {
    endEdit();
    void perform({ kind: "run", run: (to) => followCurve(to, levels) });
  }

  async function clean(): Promise<void> {
    if (cleaning !== null) return;
    if (!asking()) {
      setAsking(true);
      setMessage(line(CLEANING_QUESTION, "attention"));
      return;
    }
    setAsking(false);
    setMessage(line("Cleaning. Esc stops it.", "muted"));
    cleaning = startCleaning(ports, (cleaningLeft) => publish({ cleaningLeft }));
    const { finished } = cleaning;
    const result = await attempt(() => finished);
    cleaning = null;
    publish({ cleaningLeft: null });
    report(result);
  }

  function report(result: Reading<string>): void {
    setMessage(result.ok ? line(result.value, "good") : line(result.reason, "attention"));
  }

  function moveCursor(step: number): void {
    const last = detail().options.length - 1;
    setCursor((now) => Math.min(Math.max(now + step, 0), Math.max(last, 0)));
  }

  const overviewKeys: Readonly<Record<string, () => void>> = {
    up: () => setSelected((block) => moveInColumn(block, -1)),
    down: () => setSelected((block) => moveInColumn(block, 1)),
    left: () => setSelected((block) => moveToColumn(block, 0)),
    right: () => setSelected((block) => moveToColumn(block, 1)),
    tab: () => setSelected((block) => BLOCKS[(BLOCKS.indexOf(block) + 1) % BLOCKS.length] ?? block),
    return: () => open(selected()),
  };
  const detailKeys: Readonly<Record<string, () => void>> = {
    up: () => moveCursor(-1),
    down: () => moveCursor(1),
    return: () => choose(cursor()),
    escape: goBack,
  };

  function pressInEditor(key: string, table: CurveEdit): void {
    const { fanControl } = state();
    if (key === "escape" || fanControl === null) return endEdit();
    if (key === "return") return saveEdit(table);
    const change: Readonly<Record<string, () => CurveEdit>> = {
      up: () => moveRow(table, -1),
      down: () => moveRow(table, 1),
      tab: () => nextColumn(table),
      left: () => changeValue(table, -1, fanControl),
      right: () => changeValue(table, 1, fanControl),
    };
    setEdit(change[key]?.() ?? table);
  }

  function press(key: string): void {
    if (key === "q") return quit();
    const table = edit();
    if (table !== null) return pressInEditor(key, table);
    const block = BLOCKS[Number(key) - 1];
    if (!opened() && block !== undefined) return open(block);
    (opened() ? detailKeys : overviewKeys)[key]?.();
  }

  return {
    state,
    selected,
    opened,
    detail,
    cursor,
    message,
    start: () => monitor.start(),
    stop: () => monitor.stop(),
    press,
    open,
    choose,
  };
}

function columnOf(block: BlockName): number {
  return COLUMNS.findIndex((column) => column.includes(block));
}

function moveInColumn(block: BlockName, step: number): BlockName {
  const column = COLUMNS[columnOf(block)] ?? [];
  return column[column.indexOf(block) + step] ?? block;
}

/** Keeps the row when the other column has one there, otherwise takes its last block. */
function moveToColumn(block: BlockName, target: number): BlockName {
  if (columnOf(block) === target) return block;
  const row = (COLUMNS[columnOf(block)] ?? []).indexOf(block);
  const column = COLUMNS[target] ?? [];
  return column[row] ?? column.at(-1) ?? block;
}
