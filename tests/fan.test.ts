import { describe, expect, test } from "bun:test";
import {
  canCleanFan,
  FAN_HELPER,
  findFanModule,
  findFanSource,
  followCurve,
  followFanSpeed,
  holdFanSpeed,
  readFanControl,
  setHeatResponse,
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

describe("fan control", () => {
  const MODULE = "/sys/class/hwmon/hwmon9";
  const files = () =>
    new FakeFiles()
      .put(`${MODULE}/name`, "ideapad_ec_fan\n")
      .put(`${MODULE}/mode`, "curve\n")
      .put(`${MODULE}/curve`, "1000:65:46 4700:84:56\n")
      .put(`${MODULE}/temp1_input`, "41000\n")
      .put(`${MODULE}/fan1_target`, "3500\n")
      .put(`${MODULE}/fan1_min`, "1000\n")
      .put(`${MODULE}/fan1_max`, "4700\n")
      .put(`${MODULE}/heat_response`, "cpu\n")
      .put(`${MODULE}/heat_state`, "hot\n");

  test("reads the kernel module, and is missing without it", async () => {
    expect(await findFanModule(new FakeFiles())).toBeNull();
    expect(await findFanModule(files())).toBe(MODULE);
    expect(await readFanControl(files(), MODULE)).toEqual({
      mode: "curve",
      target: 3500,
      minimum: 1000,
      maximum: 4700,
      curve: [
        { rpm: 1000, cpu: 65, board: 46 },
        { rpm: 4700, cpu: 84, board: 56 },
      ],
      boardCelsius: 41,
      heatResponse: "cpu",
      heatState: "hot",
    });
  });

  test("disappears when the module is unloaded", async () => {
    expect(await readFanControl(new FakeFiles(), MODULE)).toBeNull();
  });

  test("holds a speed and sets the answer to heat through the helper", async () => {
    const ports = fakePorts();
    ports.commands.answer("pkexec", "");
    expect(await holdFanSpeed(ports, 3500)).toBe("Fan held at 3500 rpm");
    expect(await holdFanSpeed(ports, 0)).toBe("Fan on Lenovo's automatic");
    expect(await setHeatResponse(ports, "cpu")).toBe("Heat slows the CPU");
    expect(await followCurve(ports)).toBe("Fan on your automatic");
    await followCurve(ports, [{ rpm: 1000, cpu: 65, board: 46 }]);
    expect(ports.commands.calls).toEqual([
      `pkexec ${FAN_HELPER} target 3500`,
      `pkexec ${FAN_HELPER} target 0`,
      `pkexec ${FAN_HELPER} heat cpu`,
      `pkexec ${FAN_HELPER} curve`,
      `pkexec ${FAN_HELPER} curve 1000:65:46`,
    ]);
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
