/** Meaning of a piece of text. The theme turns it into one of the terminal's own colors. */
export type Tone = "normal" | "muted" | "good" | "attention";

export interface Line {
  readonly text: string;
  readonly tone: Tone;
}

export function line(text: string, tone: Tone = "normal"): Line {
  return { text, tone };
}

export const LOADING: Line = line("reading…", "muted");

/** A label and its value in two columns. */
export function field(label: string, value: string, tone: Tone = "normal"): Line {
  return line(`${label.padEnd(10)}${value}`, tone);
}
