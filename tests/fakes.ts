import type {
  CommandResult,
  CommandRunner,
  FileStore,
  HttpClient,
  HttpReply,
  LineStream,
  Ports,
} from "../src/system/ports";

/** Answers a command by the first registered text that the command line contains. */
export class FakeCommands implements CommandRunner {
  readonly calls: string[] = [];
  readonly streams: FakeStream[] = [];
  private readonly answers: [string, CommandResult][] = [];

  answer(fragment: string, stdout: string, code = 0, stderr = ""): this {
    this.answers.unshift([fragment, { code, stdout, stderr }]);
    return this;
  }

  answerBus(fragment: string, first: unknown): this {
    return this.answer(fragment, JSON.stringify({ type: "?", data: [first] }));
  }

  async run(argv: readonly string[]): Promise<CommandResult> {
    const line = argv.join(" ");
    this.calls.push(line);
    const match = this.answers.find(([fragment]) => line.includes(fragment));
    return match?.[1] ?? { code: 1, stdout: "", stderr: `no answer for: ${line}` };
  }

  follow(argv: readonly string[], onLine: (line: string) => void): LineStream {
    this.calls.push(argv.join(" "));
    const stream = new FakeStream(onLine);
    this.streams.push(stream);
    return stream;
  }
}

export class FakeStream implements LineStream {
  readonly sent: string[] = [];
  closed = false;
  readonly finished: Promise<CommandResult>;
  private resolve: (result: CommandResult) => void = () => {};

  constructor(readonly emit: (line: string) => void) {
    this.finished = new Promise((resolve) => (this.resolve = resolve));
  }

  send(line: string): void {
    this.sent.push(line);
  }

  close(): void {
    this.closed = true;
  }

  finish(code: number, stderr = ""): void {
    this.resolve({ code, stdout: "", stderr });
  }
}

export class FakeFiles implements FileStore {
  readonly contents = new Map<string, string | Uint8Array>();
  readonly reads: string[] = [];

  put(path: string, content: string | Uint8Array): this {
    this.contents.set(path, content);
    return this;
  }

  async readText(path: string): Promise<string | null> {
    this.reads.push(path);
    const content = this.contents.get(path);
    return typeof content === "string" ? content : null;
  }

  async readBytes(path: string): Promise<Uint8Array | null> {
    this.reads.push(path);
    const content = this.contents.get(path);
    return content instanceof Uint8Array ? content : null;
  }

  async list(directory: string): Promise<readonly string[]> {
    const prefix = `${directory}/`;
    const inside = [...this.contents.keys()].filter((path) => path.startsWith(prefix));
    return [...new Set(inside.map((path) => path.slice(prefix.length).split("/")[0] ?? ""))];
  }

  async exists(path: string): Promise<boolean> {
    return [...this.contents.keys()].some(
      (known) => known === path || known.startsWith(`${path}/`),
    );
  }

  async writeText(path: string, text: string): Promise<void> {
    this.contents.set(path, text);
  }
}

/** Answers 404 to any address that was not registered, like Lenovo's server. */
export class FakeHttp implements HttpClient {
  readonly pages = new Map<string, HttpReply>();
  readonly requests: string[] = [];
  offline = false;

  page(url: string, body: string, status = 200): this {
    this.pages.set(url, { status, body });
    return this;
  }

  async get(url: string): Promise<HttpReply> {
    this.requests.push(url);
    if (this.offline) throw new Error("network is unreachable");
    return this.pages.get(url) ?? { status: 404, body: "" };
  }
}

export interface FakePorts extends Ports {
  readonly commands: FakeCommands;
  readonly files: FakeFiles;
  readonly http: FakeHttp;
}

export function fakePorts(options: { dryRun?: boolean; today?: string } = {}): FakePorts {
  return {
    commands: new FakeCommands(),
    files: new FakeFiles(),
    http: new FakeHttp(),
    now: () => new Date(`${options.today ?? "2026-12-28"}T12:00:00`),
    stateDirectory: "/state/ideactl",
    dryRun: options.dryRun ?? false,
  };
}
