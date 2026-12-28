import { access, mkdir, readdir, readFile, rename, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { messageOf } from "./errors";
import type {
  CommandResult,
  CommandRunner,
  FileStore,
  HttpClient,
  HttpReply,
  LineStream,
  Ports,
} from "./ports";

const HTTP_TIMEOUT_MS = 10_000;

class LinuxCommands implements CommandRunner {
  async run(argv: readonly string[]): Promise<CommandResult> {
    try {
      const child = Bun.spawn([...argv], { stdin: "ignore", stdout: "pipe", stderr: "pipe" });
      const [stdout, stderr, code] = await Promise.all([
        new Response(child.stdout).text(),
        new Response(child.stderr).text(),
        child.exited,
      ]);
      return { code, stdout, stderr };
    } catch (error) {
      return { code: 127, stdout: "", stderr: messageOf(error) };
    }
  }

  follow(argv: readonly string[], onLine: (line: string) => void): LineStream {
    try {
      return this.startFollowing(argv, onLine);
    } catch (error) {
      const result = { code: 127, stdout: "", stderr: messageOf(error) };
      return { finished: Promise.resolve(result), send: () => {}, close: () => {} };
    }
  }

  private startFollowing(argv: readonly string[], onLine: (line: string) => void): LineStream {
    const child = Bun.spawn([...argv], { stdin: "pipe", stdout: "pipe", stderr: "pipe" });
    const reader = child.stdout.getReader();
    const finished = Promise.all([
      pumpLines(reader, onLine),
      new Response(child.stderr).text(),
      child.exited,
    ]).then(([, stderr, code]) => ({ code, stdout: "", stderr }));
    return {
      finished,
      send: (line) => void child.stdin.write(`${line}\n`),
      close: () => {
        void child.stdin.end();
        void reader.cancel();
      },
    };
  }
}

interface LineSource {
  read(): Promise<{ done: boolean; value?: Uint8Array | undefined }>;
}

async function pumpLines(reader: LineSource, onLine: (line: string) => void): Promise<void> {
  const decoder = new TextDecoder();
  let pending = "";
  for (;;) {
    const { done, value } = await reader.read();
    if (done || !value) return;
    const lines = (pending + decoder.decode(value, { stream: true })).split("\n");
    pending = lines.pop() ?? "";
    lines.forEach(onLine);
  }
}

class LinuxFiles implements FileStore {
  readText(path: string): Promise<string | null> {
    return readFile(path, "utf8").catch(() => null);
  }

  readBytes(path: string): Promise<Uint8Array | null> {
    return readFile(path).catch(() => null);
  }

  list(directory: string): Promise<readonly string[]> {
    return readdir(directory).catch(() => []);
  }

  exists(path: string): Promise<boolean> {
    return access(path).then(
      () => true,
      () => false,
    );
  }

  /** Replaces the file in one step, so closing the app midway never leaves half of it. */
  async writeText(path: string, text: string): Promise<void> {
    await mkdir(dirname(path), { recursive: true });
    const temporary = `${path}.${process.pid}.tmp`;
    await writeFile(temporary, text);
    await rename(temporary, path);
  }
}

class FetchHttp implements HttpClient {
  async get(url: string): Promise<HttpReply> {
    const reply = await fetch(url, { signal: AbortSignal.timeout(HTTP_TIMEOUT_MS) });
    return { status: reply.status, body: await reply.text() };
  }
}

export function linuxPorts(environment: NodeJS.ProcessEnv): Ports {
  const stateHome = environment.XDG_STATE_HOME || join(homedir(), ".local/state");
  return {
    commands: new LinuxCommands(),
    files: new LinuxFiles(),
    http: new FetchHttp(),
    now: () => new Date(),
    stateDirectory: join(stateHome, "ideactl"),
    dryRun: environment.DRY_RUN === "1",
  };
}
