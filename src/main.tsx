import { createCliRenderer } from "@opentui/core";
import { render } from "@opentui/solid";
import { version } from "../package.json";
import { linuxPorts } from "./system/linux";
import { App } from "./ui/app";

const HELP = `ideactl ${version}: terminal panel for Lenovo IdeaPad laptops

Usage: ideactl [--help | --version]

DRY_RUN=1 ideactl   show what each change would run, without changing anything`;

async function openPanel(): Promise<void> {
  const renderer = await createCliRenderer({ exitOnCtrlC: true });
  await render(
    () => <App ports={linuxPorts(process.env)} quit={() => renderer.destroy()} />,
    renderer,
  );
  await renderer.closed;
}

async function main(argument: string | undefined): Promise<number> {
  if (argument === "--version") console.log(version);
  else if (argument === "--help") console.log(HELP);
  else if (argument !== undefined) return refuse(`unknown option ${argument}\n\n${HELP}`);
  else if (!process.stdin.isTTY || !process.stdout.isTTY) return refuse("needs a terminal");
  else await openPanel();
  return 0;
}

function refuse(reason: string): number {
  console.error(`ideactl: ${reason}`);
  return 1;
}

// A cleaning in progress keeps its pipes open and would hold the process: the helper ends it alone.
process.exit(await main(process.argv[2]));
