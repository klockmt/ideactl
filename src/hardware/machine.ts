import type { FileStore } from "../system/ports";

const DMI = "/sys/class/dmi/id";

/** The only machine type this program was tested on: IdeaPad Slim 3 15ARP10. */
export const TESTED_PRODUCT = "83MM";

export interface Machine {
  readonly vendor: string;
  readonly product: string;
  readonly model: string;
  readonly biosVersion: string;
  readonly biosDate: string;
}

export async function readMachine(files: FileStore): Promise<Machine> {
  const read = async (name: string) => (await files.readText(`${DMI}/${name}`))?.trim() ?? "";
  const [vendor, product, model, biosVersion, biosDate] = await Promise.all([
    read("sys_vendor"),
    read("product_name"),
    read("product_version"),
    read("bios_version"),
    read("bios_date"),
  ]);
  return { vendor, product, model, biosVersion, biosDate };
}
