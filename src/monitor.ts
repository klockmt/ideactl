import { findBattery, readBattery, type Battery } from "./hardware/battery";
import { checkBiosDaily } from "./hardware/bios";
import { readDisks } from "./hardware/disk";
import {
  canCleanFan,
  findFanModule,
  findFanSource,
  followFanSpeed,
  readFanControl,
  type FanSource,
} from "./hardware/fan";
import { recordCapacity } from "./hardware/history";
import { readMachine } from "./hardware/machine";
import { PowerMeter } from "./hardware/power";
import { attempt } from "./hardware/reading";
import { findSensors, readNumber, readTemperatures, type SensorPaths } from "./hardware/sensors";
import { listProfiles, readActiveProfile } from "./hardware/tuned";
import type { AppState } from "./state";
import type { LineStream, Ports } from "./system/ports";

const TICK_MS = 1_000;
/** The battery goes through D-Bus, which costs a process, and changes slowly. */
const TICKS_PER_BATTERY_READ = 5;

export type Publish = (change: Partial<AppState>) => void;

/** Keeps the state up to date while the app is open. Nothing runs after `stop`. */
export class Monitor {
  private readonly meter: PowerMeter;
  private sensors: SensorPaths | null = null;
  private fanSource: FanSource | null = null;
  private fanModule: string | null = null;
  private batteryPath: string | null = null;
  private fanStream: LineStream | null = null;
  private timer: ReturnType<typeof setInterval> | null = null;
  private ticks = 0;
  private busy = false;
  private stopped = false;

  constructor(
    private readonly ports: Ports,
    private readonly publish: Publish,
  ) {
    this.meter = new PowerMeter(ports.files);
  }

  /** Reads everything once, each part on its own so a slow one does not hold the others. */
  async start(): Promise<void> {
    this.timer = setInterval(() => void this.tick(), TICK_MS);
    const machine = await readMachine(this.ports.files);
    this.publish({ machine });
    await Promise.all([
      this.startSensors(),
      this.startFan(machine.product),
      this.startBattery(),
      this.publishProfiles(),
      attempt(() => readDisks(this.ports.commands)).then((disks) => this.publish({ disks })),
      attempt(() => checkBiosDaily(this.ports, machine.biosVersion)).then((bios) =>
        this.publish({ bios }),
      ),
    ]);
  }

  stop(): void {
    this.stopped = true;
    if (this.timer !== null) clearInterval(this.timer);
    this.fanStream?.close();
  }

  /** One round of the values that change all the time. Skipped if the last one is not done. */
  async tick(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      await Promise.all([this.publishPerformance(), this.publishKernelFan()]);
      this.ticks += 1;
      if (this.ticks % TICKS_PER_BATTERY_READ === 0) await this.refreshBattery();
    } finally {
      this.busy = false;
    }
  }

  async refreshBattery(): Promise<void> {
    const path = this.batteryPath;
    if (path === null) return;
    this.publish({ battery: await attempt(() => readBattery(this.ports.commands, path)) });
  }

  private async startSensors(): Promise<void> {
    this.sensors = await findSensors(this.ports.files);
    await this.tick();
  }

  private async publishPerformance(): Promise<void> {
    if (this.sensors === null) return;
    const [temperatures, power, profile] = await Promise.all([
      readTemperatures(this.ports.files, this.sensors),
      this.meter.read(),
      readActiveProfile(this.ports.files),
    ]);
    this.publish({ temperatures, power, profile });
  }

  private async publishProfiles(): Promise<void> {
    this.publish({ profiles: await attempt(() => listProfiles(this.ports.commands)) });
  }

  private async startBattery(): Promise<void> {
    const battery = await attempt(() => this.findAndReadBattery());
    this.publish({ battery });
    if (!battery.ok) return;
    const history = await attempt(() => recordCapacity(this.ports, battery.value));
    if (history.ok) this.publish({ history: history.value });
  }

  private async findAndReadBattery(): Promise<Battery> {
    this.batteryPath = await findBattery(this.ports.commands);
    if (this.batteryPath === null) throw new Error("no battery found");
    return readBattery(this.ports.commands, this.batteryPath);
  }

  private async startFan(product: string): Promise<void> {
    this.fanModule = await findFanModule(this.ports.files);
    const fanSource = await findFanSource(this.ports.files, product);
    this.fanSource = fanSource;
    this.publish({ fanSource, canClean: await canCleanFan(this.ports.files, product) });
    if (fanSource.kind !== "helper" || this.stopped) return;
    this.fanStream = followFanSpeed(this.ports, (fanSpeed) => this.publish({ fanSpeed }));
    const { stderr } = await this.fanStream.finished;
    if (this.stopped) return;
    const reason = stderr.trim() || "the fan helper stopped";
    this.publish({ fanSource: { kind: "none", reason }, fanSpeed: null });
  }

  private async publishKernelFan(): Promise<void> {
    const { files } = this.ports;
    if (this.fanSource?.kind === "kernel") {
      this.publish({ fanSpeed: await readNumber(files, this.fanSource.path) });
    }
    if (this.fanModule !== null) {
      this.publish({ fanControl: await readFanControl(files, this.fanModule) });
    }
  }
}
