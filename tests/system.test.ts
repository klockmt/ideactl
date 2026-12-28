import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { callBus, readBusProperties, textsFrom } from "../src/system/busctl";
import { applyChange } from "../src/system/change";
import { linuxPorts } from "../src/system/linux";
import { FakeCommands, fakePorts } from "./fakes";

const TARGET = { service: "org.example", path: "/a", interface: "org.example.A" };

describe("busctl", () => {
  test("returns the first result of a call", async () => {
    const commands = new FakeCommands().answerBus("active_profile", "Balanced");
    expect(await callBus(commands, TARGET, "active_profile")).toBe("Balanced");
    expect(commands.calls).toEqual([
      "busctl --system --json=short call org.example /a org.example.A active_profile",
    ]);
  });

  test("names the service and the reason when a call fails", async () => {
    const commands = new FakeCommands().answer("profiles", "", 1, "Unit not found\n");
    await expect(callBus(commands, TARGET, "profiles")).rejects.toThrow(
      "org.example profiles: Unit not found",
    );
  });

  test("takes properties out of their variants", async () => {
    const commands = new FakeCommands().answerBus("GetAll s org.example.A", {
      Percentage: { type: "d", data: 97 },
    });
    expect((await readBusProperties(commands, TARGET)).get("Percentage")).toBe(97);
  });

  test("refuses a list with something other than text", () => {
    expect(() => textsFrom(["a", 1])).toThrow('expected a list of texts, got ["a",1]');
  });
});

describe("applyChange", () => {
  test("runs the command and returns the success message", async () => {
    const ports = fakePorts();
    ports.commands.answer("do it", "");
    expect(await applyChange(ports, ["do", "it"], "Done")).toBe("Done");
  });

  test("runs nothing under DRY_RUN=1", async () => {
    const ports = fakePorts({ dryRun: true });
    expect(await applyChange(ports, ["do", "it"], "Done")).toBe("DRY_RUN: would run do it");
    expect(ports.commands.calls).toEqual([]);
  });

  test("fails with what the command printed", async () => {
    const ports = fakePorts();
    ports.commands.answer("do it", "", 1, "not authorized\n");
    await expect(applyChange(ports, ["do", "it"], "Done")).rejects.toThrow("not authorized");
  });
});

describe("linuxPorts", () => {
  let directory = "";
  beforeAll(async () => void (directory = await mkdtemp(join(tmpdir(), "ideactl-"))));
  afterAll(() => rm(directory, { recursive: true }));

  test("reads the environment", () => {
    const ports = linuxPorts({ XDG_STATE_HOME: "/s", DRY_RUN: "1" });
    expect(ports.stateDirectory).toBe("/s/ideactl");
    expect(ports.dryRun).toBe(true);
  });

  test("writes a file in a new directory and leaves no temporary file", async () => {
    const { files } = linuxPorts({});
    await files.writeText(join(directory, "new/a.txt"), "hello");
    expect(await files.readText(join(directory, "new/a.txt"))).toBe("hello");
    expect(await readdir(join(directory, "new"))).toEqual(["a.txt"]);
  });

  test("returns null for a missing file and 127 for a missing program", async () => {
    const { files, commands } = linuxPorts({});
    expect(await files.readText(join(directory, "missing"))).toBeNull();
    expect((await commands.run(["ideactl-no-such-program"])).code).toBe(127);
  });

  test("reports a missing program instead of throwing when following it", async () => {
    const stream = linuxPorts({}).commands.follow(["ideactl-no-such-program"], () => {});
    stream.close();
    expect((await stream.finished).code).toBe(127);
  });

  test("follows a program line by line and can talk to it", async () => {
    const lines: string[] = [];
    const stream = linuxPorts({}).commands.follow(
      ["sh", "-c", "echo ready; read -r word; echo got $word"],
      (line) => lines.push(line),
    );
    stream.send("cancel");
    expect((await stream.finished).code).toBe(0);
    expect(lines).toEqual(["ready", "got cancel"]);
  });

  test("ends a program that ignores its input when the stream closes", async () => {
    const stream = linuxPorts({}).commands.follow(
      ["bash", "-c", "trap '' PIPE; while echo tick; do sleep 0.05; done; exit 3"],
      () => {},
    );
    await Bun.sleep(100);
    stream.close();
    expect((await stream.finished).code).toBe(3);
  });
});
