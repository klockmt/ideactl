import { describe, expect, test } from "bun:test";
import {
  checkBiosDaily,
  findNewerReleases,
  parseBiosVersion,
  parseChanges,
  supportPage,
} from "../src/hardware/bios";
import { FakeHttp, fakePorts } from "./fakes";

const url = (version: string) => `https://download.lenovo.com/consumer/mobiles/${version}.txt`;

const NOTES_30 = `Installation README
1. Click the file link to download the file from the web page.

Summary of changes
==================
QBCN30WW:
BIOS Notification    :
1. Fixed
  1) N/A

3. Modified
  1) Optimize code related logic.\r
  2) Enhancement to address security vulnerability CVE-2025-54502.
==========
`;

function lenovoServer(): FakeHttp {
  return new FakeHttp()
    .page(url("qbcn29ww"), "installed")
    .page(url("qbcn30ww"), NOTES_30)
    .page(url("qbcn32ww"), "Summary of changes\n 1) Disable Genesys Cardreader D3Cold.");
}

describe("BIOS", () => {
  test("reads Lenovo's version numbers", () => {
    expect(parseBiosVersion("QBCN29WW")).toEqual({ family: "QBCN", number: 29 });
    expect(parseBiosVersion("F.23")).toBeNull();
  });

  test("takes only the changes from the release notes", () => {
    expect(parseChanges(NOTES_30)).toEqual([
      "Optimize code related logic.",
      "Enhancement to address security vulnerability CVE-2025-54502.",
    ]);
  });

  test("removes terminal control codes from the release notes", () => {
    expect(parseChanges("Summary of changes\n1) a\x1b]0;owned\x07b")).toEqual(["a]0;ownedb"]);
  });

  test("finds every newer release, also after a skipped number", async () => {
    const releases = await findNewerReleases(lenovoServer(), "QBCN29WW");
    expect(releases.map((release) => release.version)).toEqual(["QBCN30WW", "QBCN32WW"]);
  });

  test("never says up to date when the installed version is not listed", async () => {
    await expect(findNewerReleases(new FakeHttp(), "QBCN29WW")).rejects.toThrow(
      "Lenovo's server does not list QBCN29WW",
    );
  });

  test("never says up to date when the server refuses one of the pages", async () => {
    const http = lenovoServer().page(url("qbcn33ww"), "", 503);
    await expect(findNewerReleases(http, "QBCN29WW")).rejects.toThrow("answered 503 for QBCN33WW");
  });

  test("asks Lenovo once a day", async () => {
    const ports = fakePorts();
    lenovoServer().pages.forEach((reply, page) => ports.http.pages.set(page, reply));
    const first = await checkBiosDaily(ports, "QBCN29WW");
    const requests = ports.http.requests.length;
    expect(await checkBiosDaily(ports, "QBCN29WW")).toEqual(first);
    expect(ports.http.requests).toHaveLength(requests);
  });

  test("asks again after a BIOS update on the same day", async () => {
    const ports = fakePorts();
    lenovoServer().pages.forEach((reply, page) => ports.http.pages.set(page, reply));
    await checkBiosDaily(ports, "QBCN29WW");
    expect((await checkBiosDaily(ports, "QBCN32WW")).newer).toEqual([]);
  });

  test("does not keep a failed check", async () => {
    const ports = fakePorts();
    ports.http.offline = true;
    await expect(checkBiosDaily(ports, "QBCN29WW")).rejects.toThrow("network is unreachable");
    expect(ports.files.contents.size).toBe(0);
  });

  test("opens the page of the known model, or Lenovo's support", () => {
    expect(supportPage("QBCN29WW")).toEndWith("/ds573329");
    expect(supportPage("ABCD10WW")).toBe("https://support.lenovo.com");
  });
});
