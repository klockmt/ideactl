import type { ScrollBoxRenderable } from "@opentui/core";
import { useKeyboard, useTerminalDimensions } from "@opentui/solid";
import { createEffect, For, onCleanup, onMount, Show } from "solid-js";
import type { Ports } from "../system/ports";
import { BLOCKS, COLUMNS, summaryOf, type BlockName } from "./blocks";
import type { Option } from "./details";
import type { Line } from "./lines";
import { createPanel, type Panel } from "./panel";
import { ACCENT, TONE_COLORS } from "./theme";

/** Below this width the two columns would cut their text, so the blocks go one under the other. */
const TWO_COLUMNS_WIDTH = 76;

const OVERVIEW_HELP = "arrows move   Enter opens   1-5 open directly   q quits";
const DETAIL_HELP = "arrows move   Enter applies   Esc goes back   q quits";

export function App(props: { readonly ports: Ports; readonly quit: () => void }) {
  const panel = createPanel(props.ports, props.quit);
  let scroll: ScrollBoxRenderable | undefined;

  onMount(() => void panel.start());
  onCleanup(() => panel.stop());
  useKeyboard((key) => {
    if (key.name === "pageup" || key.name === "pagedown") {
      scroll?.scrollBy(key.name === "pageup" ? -5 : 5);
    } else {
      panel.press(key.name);
    }
  });
  createEffect(() => {
    if (panel.opened()) scroll?.scrollTo(0);
    else scroll?.scrollChildIntoView(panel.selected());
  });

  return (
    <box flexDirection="column" width="100%" height="100%">
      <Header panel={panel} dryRun={props.ports.dryRun} />
      <scrollbox ref={(box: ScrollBoxRenderable) => (scroll = box)} flexGrow={1}>
        <Show when={panel.opened()} fallback={<Overview panel={panel} />}>
          <OpenBlock panel={panel} />
        </Show>
      </scrollbox>
      <Footer panel={panel} />
    </box>
  );
}

function Header(props: { readonly panel: Panel; readonly dryRun: boolean }) {
  const model = () => props.panel.state().machine?.model ?? "";
  return (
    <box flexDirection="row" flexShrink={0} paddingX={1} gap={2}>
      <text fg={ACCENT}>ideactl</text>
      <text>{model()}</text>
      <Show when={props.dryRun}>
        <text fg={TONE_COLORS.attention}>DRY_RUN: nothing will be changed</text>
      </Show>
    </box>
  );
}

function Footer(props: { readonly panel: Panel }) {
  const help = (): Line => ({
    text: props.panel.opened() ? DETAIL_HELP : OVERVIEW_HELP,
    tone: "muted",
  });
  return (
    <box flexShrink={0} paddingX={1}>
      <TextLine line={props.panel.message() ?? help()} />
    </box>
  );
}

function Overview(props: { readonly panel: Panel }) {
  const size = useTerminalDimensions();
  const wide = () => size().width >= TWO_COLUMNS_WIDTH;
  return (
    <box flexDirection={wide() ? "row" : "column"} width="100%">
      <For each={COLUMNS}>
        {(column) => (
          <box flexDirection="column" width={wide() ? "50%" : "100%"}>
            <For each={column}>{(block) => <Summary panel={props.panel} block={block} />}</For>
          </box>
        )}
      </For>
    </box>
  );
}

function Summary(props: { readonly panel: Panel; readonly block: BlockName }) {
  const selected = () => props.panel.selected() === props.block;
  return (
    <box
      id={props.block}
      title={` ${BLOCKS.indexOf(props.block) + 1} ${props.block} `}
      border
      borderStyle="rounded"
      borderColor={selected() ? ACCENT : TONE_COLORS.muted}
      paddingX={1}
      flexShrink={0}
      onMouseDown={() => props.panel.open(props.block)}
    >
      <Lines lines={summaryOf(props.block, props.panel.state())} />
    </box>
  );
}

function OpenBlock(props: { readonly panel: Panel }) {
  return (
    <box
      title={` ${props.panel.selected()} `}
      border
      borderStyle="rounded"
      borderColor={ACCENT}
      paddingX={1}
      width="100%"
      flexShrink={0}
    >
      <For each={props.panel.detail().options}>
        {(option, index) => <Choice panel={props.panel} option={option} index={index()} />}
      </For>
      <Show when={props.panel.detail().options.length > 0}>
        <text> </text>
      </Show>
      <Lines lines={props.panel.detail().lines} />
    </box>
  );
}

function Choice(props: { readonly panel: Panel; readonly option: Option; readonly index: number }) {
  const current = () => props.panel.cursor() === props.index;
  const mark = () => (props.option.active === null ? "" : props.option.active ? "● " : "○ ");
  return (
    <text
      fg={current() ? ACCENT : TONE_COLORS.normal}
      onMouseDown={() => props.panel.choose(props.index)}
    >
      {`${current() ? "›" : " "} ${mark()}${props.option.label}`}
    </text>
  );
}

function Lines(props: { readonly lines: readonly Line[] }) {
  return <For each={props.lines}>{(line) => <TextLine line={line} />}</For>;
}

function TextLine(props: { readonly line: Line }) {
  return <text fg={TONE_COLORS[props.line.tone]}>{props.line.text || " "}</text>;
}
