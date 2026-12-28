import { expect, test } from "bun:test";
import { join } from "node:path";
import { version } from "../package.json";

async function versionIn(file: string, pattern: RegExp): Promise<string | undefined> {
  return pattern.exec(await Bun.file(join(import.meta.dir, "..", file)).text())?.[1];
}

test("the program, the packages and the kernel module share one version", async () => {
  expect(await versionIn("packaging/PKGBUILD", /^pkgver=(.+)$/m)).toBe(version);
  expect(await versionIn("module/dkms.conf", /^PACKAGE_VERSION="(.+)"$/m)).toBe(version);
});
