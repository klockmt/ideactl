import type { FileStore } from "../system/ports";

const DRIVER = "/sys/kernel/ryzen_smu_drv";
const SERVICES = "/sys/fs/cgroup/system.slice";

/** Where each value sits in the table, in 32-bit floats. Same order as in ryzenadj. */
const PEAK_LIMIT = 2;
const PACKAGE_POWER = 3;
const SUSTAINED_LIMIT = 4;
const TEMPERATURE_LIMIT = 16;

/** Table layouts checked against ryzenadj. Any other version may keep something else there. */
const KNOWN_TABLES: readonly number[] = [0x450005];

export interface PowerReading {
  readonly watts: number;
  readonly peakLimit: number;
  readonly sustainedLimit: number;
  readonly temperatureLimit: number;
}

export type PowerState =
  | { readonly kind: "measured"; readonly power: PowerReading }
  /** ryzen-klock is writing the limits, so they are about to change. */
  | { readonly kind: "applying" }
  | { readonly kind: "unavailable" };

/** Reads watts and limits from the CPU's power table, which the ryzen_smu module exposes. */
export class PowerMeter {
  private fresh = false;

  constructor(private readonly files: FileStore) {}

  /**
   * Never reads while ryzen-klock runs: ryzenadj and this table share the SMU, which takes one
   * caller. Its service sleeps 3 s before calling ryzenadj, longer than the time between two reads.
   */
  async read(): Promise<PowerState> {
    if (await this.isRyzenKlockRunning()) {
      this.fresh = false;
      return { kind: "applying" };
    }
    const power = await this.readTable();
    if (power === null) return { kind: "unavailable" };
    // The first read after a pause returns the table from before the pause.
    if (!this.fresh) {
      this.fresh = true;
      return { kind: "applying" };
    }
    return { kind: "measured", power };
  }

  private async isRyzenKlockRunning(): Promise<boolean> {
    const running = await this.files.list(SERVICES);
    return running.some((unit) => unit.startsWith("ryzen-klock") && unit.endsWith(".service"));
  }

  private async readTable(): Promise<PowerReading | null> {
    const version = await this.files.readBytes(`${DRIVER}/pm_table_version`);
    if (version === null || !KNOWN_TABLES.includes(toView(version).getUint32(0, true))) return null;
    const table = await this.files.readBytes(`${DRIVER}/pm_table`);
    return table === null ? null : decodeTable(table);
  }
}

export function decodeTable(table: Uint8Array): PowerReading | null {
  if (table.byteLength < (TEMPERATURE_LIMIT + 1) * 4) return null;
  const view = toView(table);
  const float = (index: number) => view.getFloat32(index * 4, true);
  return {
    watts: float(PACKAGE_POWER),
    peakLimit: float(PEAK_LIMIT),
    sustainedLimit: float(SUSTAINED_LIMIT),
    temperatureLimit: float(TEMPERATURE_LIMIT),
  };
}

function toView(bytes: Uint8Array): DataView {
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}
