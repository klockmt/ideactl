import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

const HELPER = join(import.meta.dir, "../helper/ideactl-fan");
const POLICY = join(import.meta.dir, "../helper/io.github.klockmt.ideactl.policy");
const FAN_MODE = "sys/bus/platform/devices/VPC2004:00/fan_mode";
const TEMPERATURE = "sys/class/hwmon/hwmon5/temp1_input";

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

  async fanMode(): Promise<string> {
    return (await Bun.file(join(this.root, FAN_MODE)).text()).trim();
  }

  start(action: string, seconds = 1, environment: Record<string, string> = {}) {
    return Bun.spawn([HELPER, action], {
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
