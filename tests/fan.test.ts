import { describe, expect, test } from "bun:test";
import {
  canCleanFan,
  FAN_HELPER,
  findFanSource,
  followFanSpeed,
  startCleaning,
} from "../src/hardware/fan";
import { FakeFiles, fakePorts } from "./fakes";

describe("fan source", () => {
  test("prefers the kernel's reading over the root helper", async () => {
    const files = new FakeFiles()
      .put(FAN_HELPER, "")
      .put("/sys/class/hwmon/hwmon9/name", "yogafan\n")
      .put("/sys/class/hwmon/hwmon9/fan1_input", "0\n");
    expect(await findFanSource(files, "83MM")).toEqual({
      kind: "kernel",
      path: "/sys/class/hwmon/hwmon9/fan1_input",
    });
  });

  test("uses the helper only on the tested model", async () => {
    const files = new FakeFiles().put(FAN_HELPER, "");
    expect(await findFanSource(files, "83MM")).toEqual({ kind: "helper" });
    expect((await findFanSource(files, "82KU")).kind).toBe("none");
    expect(await canCleanFan(files, "82KU")).toBe(false);
  });

  test("says what is missing without the package", async () => {
    expect(await findFanSource(new FakeFiles(), "83MM")).toEqual({
      kind: "none",
      reason: "needs the ideactl package installed",
    });
  });
});

describe("fan speed", () => {
  test("ignores anything that is not a number", () => {
    const ports = fakePorts();
    const speeds: number[] = [];
    followFanSpeed(ports, (rpm) => speeds.push(rpm));
    ["2100", "", "error", "0"].forEach((line) => ports.commands.streams[0]?.emit(line));
    expect(speeds).toEqual([2100, 0]);
  });
});

describe("cleaning", () => {
  test("counts down and ends with a message", async () => {
    const ports = fakePorts();
    const seconds: number[] = [];
    const cleaning = startCleaning(ports, (left) => seconds.push(left));
    const stream = ports.commands.streams[0];
    stream?.emit("60");
    stream?.finish(0);
    expect(await cleaning.finished).toBe("Fan cleaned, back on automatic");
    expect(seconds).toEqual([60]);
  });

  test("cancels by asking the helper, which puts the fan back", async () => {
    const ports = fakePorts();
    const cleaning = startCleaning(ports, () => {});
    cleaning.cancel();
    ports.commands.streams[0]?.finish(0);
    expect(ports.commands.streams[0]?.sent).toEqual(["cancel"]);
    expect(await cleaning.finished).toBe("Cleaning cancelled, fan on automatic");
  });

  test("shows why the helper refused", async () => {
    const ports = fakePorts();
    const cleaning = startCleaning(ports, () => {});
    ports.commands.streams[0]?.finish(1, "ideactl-fan: the CPU is at 80 °C\n");
    await expect(cleaning.finished).rejects.toThrow("the CPU is at 80 °C");
  });

  test("never starts the helper under DRY_RUN=1", async () => {
    const ports = fakePorts({ dryRun: true });
    expect(await startCleaning(ports, () => {}).finished).toContain("would run pkexec");
    expect(ports.commands.calls).toEqual([]);
  });
});
