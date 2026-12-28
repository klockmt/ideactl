/** What the rest of the program may ask of the machine. Tests use the fakes in tests/fakes.ts. */

export interface CommandResult {
  readonly code: number;
  readonly stdout: string;
  readonly stderr: string;
}

/** A program that keeps printing lines until it ends or is told to stop. */
export interface LineStream {
  readonly finished: Promise<CommandResult>;
  send(line: string): void;
  /** Closes both pipes. The app cannot signal a root process, so the helper ends by itself. */
  close(): void;
}

export interface CommandRunner {
  run(argv: readonly string[]): Promise<CommandResult>;
  follow(argv: readonly string[], onLine: (line: string) => void): LineStream;
}

/** Reads return null when the file is missing or refuses the read. */
export interface FileStore {
  readText(path: string): Promise<string | null>;
  readBytes(path: string): Promise<Uint8Array | null>;
  list(directory: string): Promise<readonly string[]>;
  exists(path: string): Promise<boolean>;
  writeText(path: string, text: string): Promise<void>;
}

export interface HttpReply {
  readonly status: number;
  readonly body: string;
}

export interface HttpClient {
  get(url: string): Promise<HttpReply>;
}

export interface Ports {
  readonly commands: CommandRunner;
  readonly files: FileStore;
  readonly http: HttpClient;
  readonly now: () => Date;
  readonly stateDirectory: string;
  readonly dryRun: boolean;
}
