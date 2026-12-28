import { RGBA } from "@opentui/core";
import type { Tone } from "./lines";

/** The terminal's own palette, so the panel follows its light or dark theme. */
export const TONE_COLORS: Readonly<Record<Tone, RGBA>> = {
  normal: RGBA.defaultForeground(),
  muted: RGBA.fromIndex(8),
  good: RGBA.fromIndex(2),
  attention: RGBA.fromIndex(3),
};

export const ACCENT = RGBA.fromIndex(6);
