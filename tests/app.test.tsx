import { afterEach, describe, expect, test } from "bun:test";
import { testRender } from "@opentui/solid";
import { FAN_HELPER } from "../src/hardware/fan";
import { App } from "../src/ui/app";
import { fakePorts, type FakePorts } from "./fakes";

const BATTERY = "/org/freedesktop/UPower/devices/battery_BAT0";
const NOTES = "https://download.lenovo.com/consumer/mobiles";

/** A fake IdeaPad Slim 3 15ARP10 with TuneD, UPower and one newer BIOS. */
function fakeLaptop(options: { dryRun?: boolean } = {}): FakePorts {
  const ports = fakePorts(options);
  ports.files
    .put("/sys/class/dmi/id/product_name", "83MM\n")
    .put("/sys/class/dmi/id/product_version", "IdeaPad Slim 3 15ARP10\n")
    .put("/sys/class/dmi/id/bios_version", "QBCN29WW\n")
    .put("/sys/class/hwmon/hwmon5/name", "k10temp\n")
    .put("/sys/class/hwmon/hwmon5/temp1_input", "46625\n")
    .put("/etc/tuned/active_profile", "Balanced\n")
    .put(FAN_HELPER, "");
  ports.commands
    .answerBus(" profiles", ["Balanced", "Gaming-mode", "Kernel-comp", "Ultra-Saver"])
    .answerBus("switch_profile", [true, "OK"])
    .answerBus("EnumerateDevices", [BATTERY])
    .answerBus("GetAll", batteryReply())
    .answer("SetChargeStrategy", "")
    .answer("xdg-open", "")
    .answerBus("GetManagedObjects", {});
  ports.http
    .page(`${NOTES}/qbcn29ww.txt`, "")
    .page(`${NOTES}/qbcn32ww.txt`, "Summary of changes\n1) Disable Genesys Cardreader D3Cold.");
  return ports;
}

function batteryReply(): Record<string, { data: number }> {
  const values = {
    Percentage: 97,
    State: 4,
    EnergyRate: 0,
    EnergyFull: 50.74,
    EnergyFullDesign: 50,
    ChargeCycles: 64,
    ChargeStrategy: 8,
    ChargeStrategiesSupported: 152,
  };
  return Object.fromEntries(Object.entries(values).map(([name, data]) => [name, { data }]));
}

const DEADLINE_MS = 2_000;

type TestScreen = Awaited<ReturnType<typeof testRender>>;
interface Screen extends TestScreen {
  /** Waits by the clock: the terminal holds Esc for some milliseconds to tell it from an arrow. */
  until(done: () => boolean): Promise<void>;
  /** Waits for a text and returns the whole frame. */
  see(text: string): Promise<string>;
}

let screen: Screen | null = null;
afterEach(() => screen?.renderer.destroy());

async function show(ports: FakePorts, width = 80, height = 24): Promise<Screen> {
  const quit = () => ports.commands.calls.push("quit");
  const setup = await testRender(() => <App ports={ports} quit={quit} />, { width, height });
  const until = async (done: () => boolean) => {
    const deadline = Date.now() + DEADLINE_MS;
    while (!done()) {
      if (Date.now() > deadline) throw new Error(`timed out on:\n${setup.captureCharFrame()}`);
      await setup.renderOnce();
      await Bun.sleep(2);
    }
  };
  const see = async (text: string) => {
    await until(() => setup.captureCharFrame().includes(text));
    return setup.captureCharFrame();
  };
  screen = { ...setup, until, see };
  return screen;
}

/** The fan speed stream starts with the app, so a cleaning is the last one. */
function cleaningOf(ports: FakePorts) {
  return ports.commands.streams.at(-1);
}

describe("main screen", () => {
  test("shows the five blocks in 80x24", async () => {
    const ports = fakeLaptop();
    const { see } = await show(ports);
    const frame = await see("QBCN32WW is out");
    for (const text of [
      "IdeaPad Slim 3 15ARP10",
      "1 Performance",
      "Profile   Balanced",
      "CPU       47 °C",
      "2 Health",
      "Battery   OK, 101 %",
      "3 Battery",
      "Charge    97 %, full",
      "4 Fan",
      "5 Firmware",
      "Installed QBCN29WW",
      "q quits",
    ]) {
      expect(frame).toContain(text);
    }
  });

  test("follows the fan speed", async () => {
    const ports = fakeLaptop();
    const { until, see } = await show(ports);
    await until(() => ports.commands.streams.length === 1);
    ports.commands.streams[0]?.emit("2100");
    expect(await see("2100 rpm")).toContain("Speed     2100 rpm");
  });

  test("keeps the other blocks when the machine offers little", async () => {
    const ports = fakePorts();
    const { see } = await show(ports);
    const frame = await see("TuneD is not running");
    expect(frame).not.toContain("automatic");
    expect(frame).toContain("5 Firmware");
    expect(await see("could not check")).not.toContain("up to date");
  });

  test("shows the reason when the fan helper is refused", async () => {
    const ports = fakeLaptop();
    const { until, see } = await show(ports);
    await until(() => ports.commands.streams.length === 1);
    ports.commands.streams[0]?.finish(127, "Not authorized\n");
    expect(await see("Not authorized")).toContain("4 Fan");
  });

  test("stops the fan helper when it closes", async () => {
    const ports = fakeLaptop();
    const { until, renderer } = await show(ports);
    await until(() => ports.commands.streams.length === 1);
    renderer.destroy();
    expect(ports.commands.streams[0]?.closed).toBe(true);
  });

  test("quits with q", async () => {
    const ports = fakeLaptop();
    const { mockInput, until } = await show(ports);
    mockInput.pressKey("q");
    await until(() => ports.commands.calls.includes("quit"));
  });
});

describe("open block", () => {
  test("switches the profile with the arrows and Enter", async () => {
    const ports = fakeLaptop();
    const { mockInput, see } = await show(ports);
    await see("Profile   Balanced");
    mockInput.pressEnter();
    expect(await see("Kernel-comp")).toContain("› ● Balanced");
    mockInput.pressArrow("down");
    await see("› ○ Gaming-mode");
    mockInput.pressEnter();
    await see("Profile set to Gaming-mode");
    expect(ports.commands.calls.some((call) => call.endsWith("s Gaming-mode"))).toBe(true);
  });

  test("sets the charge mode with the mouse", async () => {
    const ports = fakeLaptop();
    const { mockInput, mockMouse, see } = await show(ports);
    await see("Mode      Fast");
    mockInput.pressKey("3");
    const frame = await see("Long Life:");
    const row = frame.split("\n").findIndex((text) => text.includes("Long Life:"));
    await mockMouse.click(8, row);
    await see("Charge mode set to Long Life");
  });

  test("shows what the newer BIOS changes and opens Lenovo's page", async () => {
    const ports = fakeLaptop();
    const { mockInput, see } = await show(ports);
    await see("QBCN32WW is out");
    mockInput.pressKey("5");
    await see("Disable Genesys Cardreader D3Cold.");
    mockInput.pressEnter();
    await see("Opened https://support.lenovo.com");
    expect(ports.commands.calls.some((call) => call.endsWith("/ds573329"))).toBe(true);
  });

  test("shows the reason of a failed change", async () => {
    const ports = fakeLaptop();
    ports.commands.answer("switch_profile", "", 1, "Access denied");
    const { mockInput, see } = await show(ports);
    await see("Profile   Balanced");
    mockInput.pressEnter();
    await see("› ● Balanced");
    mockInput.pressEnter();
    await see("Access denied");
  });

  test("changes nothing under DRY_RUN=1", async () => {
    const ports = fakeLaptop({ dryRun: true });
    const { mockInput, see } = await show(ports);
    await see("Profile   Balanced");
    mockInput.pressEnter();
    await see("› ● Balanced");
    mockInput.pressEnter();
    await see("DRY_RUN: would run busctl");
    expect(ports.commands.calls.some((call) => call.includes("switch_profile"))).toBe(false);
  });
});

describe("cleaning", () => {
  async function openFan(ports: FakePorts): Promise<Screen> {
    const opened = await show(ports);
    await opened.until(() => ports.commands.streams.length === 1);
    opened.mockInput.pressKey("4");
    await opened.see("Clean the dust");
    opened.mockInput.pressEnter();
    await opened.see("Enter starts, Esc cancels");
    return opened;
  }

  test("asks first, and Esc at the question starts nothing", async () => {
    const ports = fakeLaptop();
    const { mockInput, see } = await openFan(ports);
    mockInput.pressEscape();
    await see("Esc goes back");
    expect(ports.commands.streams).toHaveLength(1);
  });

  test("counts down, and Esc cancels it without leaving the block", async () => {
    const ports = fakeLaptop();
    const { mockInput, until, see } = await openFan(ports);
    mockInput.pressEnter();
    await until(() => ports.commands.streams.length === 2);
    cleaningOf(ports)?.emit("59");
    await see("cleaning, 59 s left");
    mockInput.pressEscape();
    await until(() => cleaningOf(ports)?.sent.length === 1);
    cleaningOf(ports)?.finish(0);
    expect(await see("Cleaning cancelled")).toContain("Mode      automatic");
  });
});

describe("fan control", () => {
  const MODULE = "/sys/class/hwmon/hwmon9";
  const TABLE = "1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";
  function laptopWithModule(mode: string, target: string, heatState = "normal"): FakePorts {
    const ports = fakeLaptop();
    ports.files
      .put(`${MODULE}/name`, "ideapad_ec_fan\n")
      .put(`${MODULE}/mode`, mode)
      .put(`${MODULE}/curve`, TABLE)
      .put(`${MODULE}/temp1_input`, "41000\n")
      .put(`${MODULE}/fan1_input`, "2100\n")
      .put(`${MODULE}/fan1_target`, target)
      .put(`${MODULE}/fan1_min`, "1000\n")
      .put(`${MODULE}/fan1_max`, "4700\n")
      .put(`${MODULE}/heat_response`, "fan\n")
      .put(`${MODULE}/heat_state`, heatState);
    ports.commands.answer("pkexec", "");
    return ports;
  }

  test("offers the automatics, the speeds and the two answers to heat", async () => {
    const ports = laptopWithModule("automatic", "0");
    const { mockInput, see } = await show(ports);
    await see("Mode      Lenovo automatic");
    mockInput.pressKey("4");
    const frame = await see("› ● Lenovo automatic");
    for (const text of ["○ My automatic", "Change my automatic", "○ 4700 rpm"]) {
      expect(frame).toContain(text);
    }
    mockInput.pressArrow("down");
    await see("› ○ My automatic");
    mockInput.pressEnter();
    await see("Fan on your automatic");
    for (const _ of [1, 2]) mockInput.pressArrow("down");
    await see("› ○ 1000 rpm");
    mockInput.pressEnter();
    await see("Fan held at 1000 rpm");
    expect(ports.commands.calls).toContain(`pkexec ${FAN_HELPER} curve`);
    expect(ports.commands.calls).toContain(`pkexec ${FAN_HELPER} target 1000`);
  });

  test("changes the table and uses it, or leaves it alone", async () => {
    const ports = laptopWithModule("automatic", "0");
    const { mockInput, see } = await show(ports);
    await see("Lenovo automatic");
    mockInput.pressKey("4");
    await see("› ● Lenovo automatic");
    for (const _ of [1, 2]) mockInput.pressArrow("down");
    await see("› Change my automatic");
    mockInput.pressEnter();
    await see("[65 °C]");
    mockInput.pressArrow("left");
    await see("[64 °C]");
    mockInput.pressEscape();
    await see("› Change my automatic");
    expect(ports.commands.calls.join()).not.toContain("curve");
    mockInput.pressEnter();
    await see("[65 °C]");
    mockInput.pressArrow("left");
    await see("[64 °C]");
    mockInput.pressEnter();
    await see("Fan on your automatic");
    const table = TABLE.replace("1000:65", "1000:64");
    expect(ports.commands.calls).toContain(`pkexec ${FAN_HELPER} curve ${table}`);
  });

  test("shows what the fan is doing and the reaction to heat", async () => {
    const held = await show(laptopWithModule("held", "3500", "hot"));
    expect(await held.see("hot, raising the fan")).toContain("held at 3500 rpm");
    const stopped = await show(laptopWithModule("curve", "0"));
    await stopped.see("my automatic, stopped");
  });

  test("reads the speed from the module, without the root helper", async () => {
    const ports = laptopWithModule("automatic", "0");
    const { see } = await show(ports);
    await see("Speed     2100 rpm");
    expect(ports.commands.streams).toHaveLength(0);
  });
});

describe("narrow terminal", () => {
  test("puts the blocks in one column and scrolls to the selected one", async () => {
    const ports = fakeLaptop();
    const { mockInput, see } = await show(ports, 50, 14);
    expect(await see("Profile   Balanced")).not.toContain("5 Firmware");
    for (let presses = 0; presses < 4; presses += 1) mockInput.pressTab();
    await see("5 Firmware");
  });
});
