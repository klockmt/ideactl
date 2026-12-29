import { describe, expect, test } from "bun:test";
import type { FanControl } from "../src/hardware/fan";
import { formatCurve, parseCurve } from "../src/hardware/fan-curve";
import { changeValue, editCurve, editorLines, moveRow, nextColumn } from "../src/ui/curve-editor";

const TABLE = "1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";

const control: FanControl = {
  mode: "automatic",
  target: 0,
  minimum: 1000,
  maximum: 4700,
  curve: parseCurve(TABLE) ?? [],
  boardCelsius: 40,
  heatResponse: "fan",
  heatState: "normal",
};

describe("table", () => {
  test("comes back the same after reading and writing", () => {
    expect(formatCurve(parseCurve(`${TABLE}\n`) ?? [])).toBe(TABLE);
  });

  test("is null when it is not one", () => {
    for (const text of ["", "1000:65", "1000:65:46 x", "1000:65:46:1"]) {
      expect(parseCurve(text)).toBeNull();
    }
  });
});

describe("curve editor", () => {
  test("starts on the temperature that starts the fan", () => {
    const lines = editorLines(editCurve(control)).map(({ text }) => text);
    expect(lines.find((text) => text.startsWith("›"))).toContain("1000 rpm    [65 °C]");
  });

  test("changes the chosen value of the chosen level", () => {
    let edit = changeValue(editCurve(control), 1, control);
    expect(formatCurve(edit.levels)).toStartWith("1000:66:46 1800");
    edit = nextColumn(edit);
    edit = changeValue(edit, -1, control);
    expect(formatCurve(edit.levels)).toStartWith("1000:66:45 1800");
    edit = moveRow(nextColumn(edit), 1);
    edit = changeValue(edit, 1, control);
    expect(formatCurve(edit.levels)).toContain("1900:70:48");
  });

  test("stays between the levels around it and inside the limits", () => {
    const press = (row: number, columns: number, direction: number): string => {
      let edit = moveRow(editCurve(control), row);
      for (let i = 0; i < columns; i++) edit = nextColumn(edit);
      for (let i = 0; i < 99; i++) edit = changeValue(edit, direction, control);
      return formatCurve([edit.levels[row]!]);
    };
    expect(press(0, 0, 1)).toBe("1000:70:46");
    expect(press(0, 0, -1)).toBe("1000:40:46");
    expect(press(5, 0, 1)).toBe("4700:85:56");
    expect(press(5, 1, 1)).toBe("4700:84:70");
    expect(press(0, 1, -1)).toBe("1000:65:30");
    expect(press(0, 2, -1)).toBe("1000:65:46");
    expect(press(5, 2, 1)).toBe("4700:84:56");
    expect(press(3, 2, 1)).toBe("4000:78:52");
  });

  test("stops at the first and the last level", () => {
    expect(moveRow(editCurve(control), -1).row).toBe(0);
    expect(moveRow(editCurve(control), 99).row).toBe(5);
  });
});
