import type { FileStore } from "../system/ports";

const HWMON = "/sys/class/hwmon";
const CPUS = "/sys/devices/system/cpu";
const CPU_SENSORS = ["k10temp", "coretemp"];

export interface SensorPaths {
  readonly cpuTemperature: string | null;
  readonly gpuTemperature: string | null;
  readonly cpuClocks: readonly string[];
}

export interface Temperatures {
  readonly cpuCelsius: number | null;
  readonly gpuCelsius: number | null;
  /** Clock of the fastest core. */
  readonly cpuGigahertz: number | null;
}

/** Maps each hwmon driver name to its directory. The numbers change between boots. */
export async function findHwmon(files: FileStore): Promise<ReadonlyMap<string, string>> {
  const found = new Map<string, string>();
  for (const entry of await files.list(HWMON)) {
    const name = await files.readText(`${HWMON}/${entry}/name`);
    if (name) found.set(name.trim(), `${HWMON}/${entry}`);
  }
  return found;
}

export async function findSensors(files: FileStore): Promise<SensorPaths> {
  const hwmon = await findHwmon(files);
  const cpuSensor = CPU_SENSORS.map((name) => hwmon.get(name)).find(Boolean);
  const gpuSensor = hwmon.get("amdgpu");
  const cpus = (await files.list(CPUS)).filter((name) => /^cpu\d+$/.test(name));
  return {
    cpuTemperature: cpuSensor ? `${cpuSensor}/temp1_input` : null,
    gpuTemperature: gpuSensor ? `${gpuSensor}/temp1_input` : null,
    cpuClocks: cpus.map((name) => `${CPUS}/${name}/cpufreq/scaling_cur_freq`),
  };
}

export async function readTemperatures(
  files: FileStore,
  paths: SensorPaths,
): Promise<Temperatures> {
  const [cpu, gpu, ...clocks] = await Promise.all([
    readNumber(files, paths.cpuTemperature),
    readNumber(files, paths.gpuTemperature),
    ...paths.cpuClocks.map((path) => readNumber(files, path)),
  ]);
  const fastest = Math.max(0, ...clocks.filter((clock) => clock !== null));
  return {
    cpuCelsius: scaled(cpu, 1_000),
    gpuCelsius: scaled(gpu, 1_000),
    cpuGigahertz: fastest > 0 ? fastest / 1_000_000 : null,
  };
}

function scaled(value: number | null | undefined, divisor: number): number | null {
  return value === null || value === undefined ? null : value / divisor;
}

export async function readNumber(files: FileStore, path: string | null): Promise<number | null> {
  const text = path === null ? null : await files.readText(path);
  const value = Number.parseInt(text ?? "", 10);
  return Number.isNaN(value) ? null : value;
}
