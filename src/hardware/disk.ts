import {
  callBus,
  isRecord,
  numberIn,
  textsFrom,
  unwrapVariants,
  type BusProperties,
  type BusTarget,
} from "../system/busctl";
import type { CommandRunner } from "../system/ports";

const UDISKS = "org.freedesktop.UDisks2";
const DRIVE = `${UDISKS}.Drive`;
const NVME = `${UDISKS}.NVMe.Controller`;

export interface Disk {
  readonly model: string;
  readonly percentUsed: number;
  readonly hours: number;
  readonly writtenBytes: number;
  readonly mediaErrors: number;
  readonly warnings: readonly string[];
}

/**
 * Reads every NVMe disk through UDisks, which needs no password.
 * shortcut: SATA disks are left out, add UDisks' Drive.Ata when a laptop needs it.
 */
export async function readDisks(commands: CommandRunner): Promise<readonly Disk[]> {
  const manager: BusTarget = {
    service: UDISKS,
    path: "/org/freedesktop/UDisks2",
    interface: "org.freedesktop.DBus.ObjectManager",
  };
  const objects = await callBus(commands, manager, "GetManagedObjects");
  if (!isRecord(objects)) throw new Error("UDisks sent no list of disks");
  const disks = Object.entries(objects).flatMap(([path, interfaces]) =>
    isRecord(interfaces) && NVME in interfaces
      ? [
          readDisk(
            commands,
            path,
            unwrapVariants(interfaces[DRIVE]),
            unwrapVariants(interfaces[NVME]),
          ),
        ]
      : [],
  );
  return Promise.all(disks);
}

async function readDisk(
  commands: CommandRunner,
  path: string,
  drive: BusProperties,
  controller: BusProperties,
): Promise<Disk> {
  const target: BusTarget = { service: UDISKS, path, interface: NVME };
  const smart = unwrapVariants(await callBus(commands, target, "SmartGetAttributes", "a{sv}", "0"));
  return {
    model: String(drive.get("Model") ?? "NVMe disk"),
    percentUsed: numberIn(smart, "percent_used"),
    hours: numberIn(controller, "SmartPowerOnHours"),
    writtenBytes: numberIn(smart, "total_data_written"),
    mediaErrors: numberIn(smart, "media_errors"),
    warnings: textsFrom(controller.get("SmartCriticalWarning")),
  };
}
