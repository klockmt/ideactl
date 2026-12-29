import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const HELPER = join(import.meta.dir, "../helper/ideactl-fan");
const POLICY = join(import.meta.dir, "../helper/io.github.klockmt.ideactl.policy");
const FAN_MODE = "sys/bus/platform/devices/VPC2004:00/fan_mode";
const TEMPERATURE = "sys/class/hwmon/hwmon5/temp1_input";
const FAN_MODULE = "sys/class/hwmon/hwmon9";
const SAVED_CURVE = "etc/ideactl/fan-curve";
const TABLE = "1000:60:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56";

/** Runs the real helper on a fake tree: it only accepts one when it is not root. */
class FakeLaptop {
  constructor(private readonly root: string) {}

  static async create(): Promise<FakeLaptop> {
    const laptop = new FakeLaptop(await mkdtemp(join(tmpdir(), "ideactl-fan-")));
    await laptop.write("sys/class/dmi/id/product_name", "83MM\n");
    await laptop.write("sys/class/hwmon/hwmon5/name", "k10temp\n");
    await laptop.write(TEMPERATURE, "46625\n");
    await laptop.write(FAN_MODE, "133\n");
    await laptop.write("sys/kernel/debug/ec/ec0/io", new Uint8Array([9, 9, 9, 9, 9, 9, 21, 9]));
    return laptop;
  }

  async write(path: string, content: string | Uint8Array): Promise<void> {
    await mkdir(dirname(join(this.root, path)), { recursive: true });
    await Bun.write(join(this.root, path), content);
  }

  async loadFanModule(): Promise<void> {
    await this.write(`${FAN_MODULE}/name`, "ideapad_ec_fan\n");
    await this.write(`${FAN_MODULE}/fan1_target`, "0\n");
    await this.write(`${FAN_MODULE}/heat_response`, "fan\n");
    await this.write(`${FAN_MODULE}/mode`, "automatic\n");
    await this.write(`${FAN_MODULE}/curve`, "the module's own\n");
  }

  async read(path: string): Promise<string> {
    return (await Bun.file(join(this.root, path)).text()).trim();
  }

  has(path: string): Promise<boolean> {
    return Bun.file(join(this.root, path)).exists();
  }

  fanMode(): Promise<string> {
    return this.read(FAN_MODE);
  }

  start(action: string | readonly string[], seconds = 1, environment: Record<string, string> = {}) {
    const words = typeof action === "string" ? action.split(" ") : action;
    return Bun.spawn([HELPER, ...words], {
      env: { IDEACTL_FAKE_ROOT: this.root, IDEACTL_CLEAN_SECONDS: String(seconds), ...environment },
      stdin: "pipe",
      stdout: "pipe",
      stderr: "pipe",
    });
  }

  async waitForMode(mode: string): Promise<void> {
    while ((await this.fanMode()) !== mode) await Bun.sleep(5);
  }

  remove(): Promise<void> {
    return rm(this.root, { recursive: true });
  }
}

let laptop: FakeLaptop;
beforeEach(async () => void (laptop = await FakeLaptop.create()));
afterEach(() => laptop.remove());

async function endOf(child: ReturnType<FakeLaptop["start"]>): Promise<[number, string]> {
  return [await child.exited, await new Response(child.stderr).text()];
}

describe("ideactl-fan rpm", () => {
  test("shows a nearly stopped fan as stopped, not as 7000 rpm", async () => {
    await laptop.write("sys/kernel/debug/ec/ec0/io", new Uint8Array([9, 9, 9, 9, 9, 9, 70, 9]));
    const reader = laptop.start("rpm").stdout.getReader();
    const { value } = await reader.read();
    expect(new TextDecoder().decode(value)).toBe("0\n");
    await reader.cancel();
  });

  test("prints the speed and ends when nobody reads it", async () => {
    const child = laptop.start("rpm");
    const reader = child.stdout.getReader();
    const { value } = await reader.read();
    expect(new TextDecoder().decode(value)).toBe("2100\n");
    await reader.cancel();
    expect(await child.exited).not.toBeNull();
  });
});

describe("ideactl-fan clean", () => {
  test("cleans, then goes back to automatic", async () => {
    const child = laptop.start("clean");
    await laptop.waitForMode("2");
    expect((await endOf(child))[0]).toBe(0);
    expect(await laptop.fanMode()).toBe("0");
  });

  test("goes back to automatic at once when cancelled", async () => {
    const child = laptop.start("clean", 60);
    await laptop.waitForMode("2");
    child.stdin.write("cancel\n");
    child.stdin.flush();
    expect((await endOf(child))[0]).toBe(0);
    expect(await laptop.fanMode()).toBe("0");
  });

  test("runs to the end when the app and its terminal close", async () => {
    const child = laptop.start("clean", 2);
    await laptop.waitForMode("2");
    child.stdin.end();
    await child.stdout.cancel();
    child.kill("SIGHUP");
    await Bun.sleep(300);
    expect(await laptop.fanMode()).toBe("2");
    await child.exited;
    expect(await laptop.fanMode()).toBe("0");
  });

  test("goes back to automatic when the system stops it", async () => {
    const child = laptop.start("clean", 60);
    await laptop.waitForMode("2");
    child.kill("SIGTERM");
    await child.exited;
    expect(await laptop.fanMode()).toBe("0");
  });

  test("does not start on a hot CPU", async () => {
    await laptop.write(TEMPERATURE, "70000\n");
    const [code, reason] = await endOf(laptop.start("clean"));
    expect(code).toBe(1);
    expect(reason).toContain("the CPU is at 70 °C");
    expect(await laptop.fanMode()).toBe("133");
  });

  test("stops when the CPU heats up in the middle", async () => {
    const child = laptop.start("clean", 60);
    await laptop.waitForMode("2");
    await laptop.write(TEMPERATURE, "85000\n");
    const [code, reason] = await endOf(child);
    expect(code).toBe(1);
    expect(reason).toContain("the CPU reached 85 °C");
    expect(await laptop.fanMode()).toBe("0");
  });

  test("does not run twice at the same time", async () => {
    const first = laptop.start("clean", 60);
    await laptop.waitForMode("2");
    expect((await endOf(laptop.start("clean")))[1]).toContain("already cleaning");
    first.kill("SIGTERM");
    await first.exited;
  });

  test("changes nothing under DRY_RUN=1", async () => {
    expect((await endOf(laptop.start("clean", 1, { DRY_RUN: "1" })))[0]).toBe(0);
    expect(await laptop.fanMode()).toBe("133");
  });
});

describe("ideactl-fan target and heat", () => {
  test("holds a speed and goes back to automatic", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start("target 3500")))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/fan1_target`)).toBe("3500");
    expect((await endOf(laptop.start("target 0")))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/fan1_target`)).toBe("0");
  });

  test("sets what to do about heat", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start("heat cpu")))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/heat_response`)).toBe("cpu");
  });

  test("refuses anything but a number or the two answers", async () => {
    await laptop.loadFanModule();
    for (const words of ["target", "target -1", "target 3500x", "target 0x10", "target 99999"]) {
      expect((await endOf(laptop.start(words)))[1]).toContain("usage");
    }
    expect((await endOf(laptop.start("heat off")))[1]).toContain("usage");
    expect((await endOf(laptop.start("target 3500 1")))[1]).toContain("usage");
    expect(await laptop.read(`${FAN_MODULE}/fan1_target`)).toBe("0");
  });

  test("says what is missing without the kernel module", async () => {
    expect((await endOf(laptop.start("target 3500")))[1]).toContain("ideactl-fan-dkms");
  });

  test("does not mix a held speed with the cleaning", async () => {
    await laptop.loadFanModule();
    for (const mode of ["held", "curve"]) {
      await laptop.write(`${FAN_MODULE}/mode`, `${mode}\n`);
      expect((await endOf(laptop.start("clean")))[1]).toContain("Lenovo's automatic first");
    }
    expect(await laptop.fanMode()).toBe("133");
    await laptop.write(`${FAN_MODULE}/mode`, "automatic\n");
    const cleaning = laptop.start("clean", 60);
    await laptop.waitForMode("2");
    expect((await endOf(laptop.start("target 3500")))[1]).toContain("cleaning");
    cleaning.kill("SIGTERM");
    await cleaning.exited;
  });

  test("changes nothing under DRY_RUN=1", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start("target 3500", 1, { DRY_RUN: "1" })))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/fan1_target`)).toBe("0");
  });
});

describe("ideactl-fan curve", () => {
  test("starts the user's automatic with the module's own table", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start("curve")))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("curve");
    expect(await laptop.read(`${FAN_MODULE}/curve`)).toBe("the module's own");
  });

  test("takes a table, starts it and brings both back when the module loads again", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start(["curve", TABLE])))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/curve`)).toBe(TABLE);
    expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("curve");
    expect(await laptop.read(SAVED_CURVE)).toBe(TABLE);
    await laptop.loadFanModule();
    expect((await endOf(laptop.start("restore")))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/curve`)).toBe(TABLE);
    expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("curve");
  });

  test("a held speed or Lenovo's automatic ends it for the next start too", async () => {
    for (const rpm of ["3500", "0"]) {
      await laptop.loadFanModule();
      await endOf(laptop.start(["curve", TABLE]));
      await endOf(laptop.start(`target ${rpm}`));
      await laptop.loadFanModule();
      expect((await endOf(laptop.start("restore")))[0]).toBe(0);
      expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("automatic");
      expect(await laptop.read(`${FAN_MODULE}/curve`)).toBe(TABLE);
    }
  });

  test("restores nothing when nothing was chosen", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start("restore")))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("automatic");
  });

  test("refuses what is not a table, and saves nothing", async () => {
    await laptop.loadFanModule();
    for (const table of ["", "$(id)", "1000:65:46;id", "../../etc/passwd", "1".repeat(200)]) {
      expect((await endOf(laptop.start(["curve", table])))[1]).toContain("usage");
    }
    expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("automatic");
    expect(await laptop.has(SAVED_CURVE)).toBe(false);
  });

  test("changes nothing under DRY_RUN=1", async () => {
    await laptop.loadFanModule();
    expect((await endOf(laptop.start(["curve", TABLE], 1, { DRY_RUN: "1" })))[0]).toBe(0);
    expect(await laptop.read(`${FAN_MODULE}/mode`)).toBe("automatic");
    expect(await laptop.has(SAVED_CURVE)).toBe(false);
  });
});

describe("ideactl-fan limits", () => {
  test("refuses another model and any other word", async () => {
    expect((await endOf(laptop.start("2")))[1]).toContain("usage");
    await laptop.write("sys/class/dmi/id/product_name", "82KU\n");
    expect((await endOf(laptop.start("clean")))[1]).toContain("not tested on 82KU");
    expect(await laptop.fanMode()).toBe("133");
  });

  test("the policy frees only this program", async () => {
    const policy = await Bun.file(POLICY).text();
    expect(policy.match(/<action /g)).toHaveLength(1);
    expect(policy).toContain('exec.path">/usr/lib/ideactl/ideactl-fan</annotate>');
  });
});
