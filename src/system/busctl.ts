import type { CommandRunner } from "./ports";

/** One D-Bus object and the interface to talk to. */
export interface BusTarget {
  readonly service: string;
  readonly path: string;
  readonly interface: string;
}

/** D-Bus properties by name, already out of their variant wrappers. */
export type BusProperties = ReadonlyMap<string, unknown>;

/** Builds the busctl command for a method call. `signature` and `args` follow busctl's own format. */
export function busCommand(
  target: BusTarget,
  method: string,
  ...args: readonly string[]
): readonly string[] {
  const { service, path } = target;
  return [
    "busctl",
    "--system",
    "--json=short",
    "call",
    service,
    path,
    target.interface,
    method,
    ...args,
  ];
}

/**
 * Calls a method and returns its first result.
 *
 *     await callBus(commands, TUNED, "active_profile") // "Balanced"
 */
export async function callBus(
  commands: CommandRunner,
  target: BusTarget,
  method: string,
  ...args: readonly string[]
): Promise<unknown> {
  const result = await commands.run(busCommand(target, method, ...args));
  if (result.code !== 0) throw new Error(`${target.service} ${method}: ${result.stderr.trim()}`);
  return firstResult(result.stdout);
}

export async function readBusProperties(
  commands: CommandRunner,
  target: BusTarget,
): Promise<BusProperties> {
  const properties = { ...target, interface: "org.freedesktop.DBus.Properties" };
  return unwrapVariants(await callBus(commands, properties, "GetAll", "s", target.interface));
}

export function firstResult(json: string): unknown {
  const reply: unknown = JSON.parse(json);
  const results = isRecord(reply) ? reply.data : undefined;
  if (!Array.isArray(results)) throw new Error(`busctl reply without a data list: ${json}`);
  return results[0];
}

/** Turns `{ Name: { type, data } }` into a map of name to data. */
export function unwrapVariants(dictionary: unknown): BusProperties {
  if (!isRecord(dictionary)) throw new Error(`expected a D-Bus dictionary, got ${dictionary}`);
  return new Map(
    Object.entries(dictionary).map(([name, variant]) => [
      name,
      isRecord(variant) ? variant.data : variant,
    ]),
  );
}

export function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function numberIn(properties: BusProperties, name: string): number {
  const value = properties.get(name);
  if (typeof value !== "number") throw new Error(`${name}: expected a number, got ${value}`);
  return value;
}

export function textsFrom(value: unknown): readonly string[] {
  if (Array.isArray(value) && value.every((item) => typeof item === "string")) return value;
  throw new Error(`expected a list of texts, got ${JSON.stringify(value)}`);
}
