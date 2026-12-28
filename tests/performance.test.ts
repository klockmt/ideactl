import { describe, expect, test } from "bun:test";
import { readMachine } from "../src/hardware/machine";
import { PowerMeter } from "../src/hardware/power";
import { findSensors, readTemperatures } from "../src/hardware/sensors";
import { listProfiles, readActiveProfile, switchProfile } from "../src/hardware/tuned";
import { FakeCommands, FakeFiles, fakePorts } from "./fakes";

const SMU = "/sys/kernel/ryzen_smu_drv";

function filesWithPowerTable(version = 0x450005): FakeFiles {
  const table = new Float32Array(20);
  table.set([54, 6.5, 54, 7.7, 35], 0);
  table.set([90], 16);
  return new FakeFiles()
    .put(`${SMU}/pm_table_version`, new Uint8Array(new Uint32Array([version]).buffer))
    .put(`${SMU}/pm_table`, new Uint8Array(table.buffer));
}

describe("machine", () => {
  test("reads the model and the BIOS", async () => {
    const files = new FakeFiles()
      .put("/sys/class/dmi/id/product_name", "83MM\n")
      .put("/sys/class/dmi/id/bios_version", "QBCN29WW\n");
    expect(await readMachine(files)).toMatchObject({ product: "83MM", biosVersion: "QBCN29WW" });
  });
});

describe("tuned", () => {
  test("lists only the tuned-next profiles, from saving to power", async () => {
    const installed = ["Balanced", "Gaming-mode", "Kernel-comp", "Ultra-Saver", "aws", "balanced"];
    const commands = new FakeCommands().answerBus(" profiles", installed);
    expect(await listProfiles(commands)).toEqual([
      "Ultra-Saver",
      "Balanced",
      "Gaming-mode",
      "Kernel-comp",
    ]);
  });

  test("lists what TuneD has when tuned-next is missing", async () => {
    const commands = new FakeCommands().answerBus(" profiles", ["balanced", "powersave"]);
    expect(await listProfiles(commands)).toEqual(["balanced", "powersave"]);
  });

  test("switches through TuneD only", async () => {
    const ports = fakePorts();
    ports.commands.answerBus("switch_profile", [true, "OK"]);
    expect(await switchProfile(ports, "Balanced")).toBe("Profile set to Balanced");
    expect(ports.commands.calls).toEqual([
      "busctl --system --json=short call com.redhat.tuned /Tuned com.redhat.tuned.control switch_profile s Balanced",
    ]);
  });

  test("reports a switch that TuneD refused", async () => {
    const ports = fakePorts();
    ports.commands.answerBus("switch_profile", [false, "Requested profile 'x' doesn't exist."]);
    await expect(switchProfile(ports, "x")).rejects.toThrow("Requested profile 'x' doesn't exist.");
  });

  test("has no active profile without TuneD", async () => {
    expect(await readActiveProfile(new FakeFiles())).toBeNull();
  });
});

describe("sensors", () => {
  test("finds the sensors by driver name and reads the fastest core", async () => {
    const files = new FakeFiles()
      .put("/sys/class/hwmon/hwmon4/name", "amdgpu\n")
      .put("/sys/class/hwmon/hwmon4/temp1_input", "46000\n")
      .put("/sys/class/hwmon/hwmon5/name", "k10temp\n")
      .put("/sys/class/hwmon/hwmon5/temp1_input", "46625\n")
      .put("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq", "1200000\n")
      .put("/sys/devices/system/cpu/cpu1/cpufreq/scaling_cur_freq", "3161665\n")
      .put("/sys/devices/system/cpu/cpufreq/boost", "1\n");
    expect(await readTemperatures(files, await findSensors(files))).toEqual({
      cpuCelsius: 46.625,
      gpuCelsius: 46,
      cpuGigahertz: 3.161665,
    });
  });

  test("leaves out what the machine does not have", async () => {
    const files = new FakeFiles();
    expect(await readTemperatures(files, await findSensors(files))).toEqual({
      cpuCelsius: null,
      gpuCelsius: null,
      cpuGigahertz: null,
    });
  });
});

describe("PowerMeter", () => {
  test("throws away the first read, which is old", async () => {
    const meter = new PowerMeter(filesWithPowerTable());
    expect(await meter.read()).toEqual({ kind: "applying" });
    const second = await meter.read();
    expect(second).toMatchObject({
      kind: "measured",
      power: { peakLimit: 54, sustainedLimit: 35, temperatureLimit: 90 },
    });
  });

  test("never touches the table while ryzen-klock runs", async () => {
    const files = filesWithPowerTable().put(
      "/sys/fs/cgroup/system.slice/ryzen-klock-apply.service/cgroup.procs",
      "42\n",
    );
    expect(await new PowerMeter(files).read()).toEqual({ kind: "applying" });
    expect(files.reads).toEqual([]);
  });

  test("throws away the first read after ryzen-klock ends too", async () => {
    const files = filesWithPowerTable();
    const meter = new PowerMeter(files);
    await meter.read();
    const unit = "/sys/fs/cgroup/system.slice/ryzen-klock-apply.service/cgroup.procs";
    files.put(unit, "42\n");
    await meter.read();
    files.contents.delete(unit);
    expect(await meter.read()).toEqual({ kind: "applying" });
    expect((await meter.read()).kind).toBe("measured");
  });

  test("shows no watts for a table layout that was not checked", async () => {
    expect(await new PowerMeter(filesWithPowerTable(0x400005)).read()).toEqual({
      kind: "unavailable",
    });
  });
});
