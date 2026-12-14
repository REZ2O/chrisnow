import { For, type JSX } from "solid-js";

export function Switch(props: {
  checked: boolean;
  onChange: (value: boolean) => void;
  label?: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      class="switch shrink-0"
      classList={{ "switch-on": props.checked }}
      onClick={(event) => {
        event.stopPropagation();
        props.onChange(!props.checked);
      }}
    >
      <span class="switch-knob" />
    </button>
  );
}

export function Slider(props: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  format: (value: number) => string;
  onInput: (value: number) => void;
}) {
  const pct = () =>
    Math.max(0, Math.min(100, ((props.value - props.min) / (props.max - props.min)) * 100));
  return (
    <label class="block">
      <span class="lbl mb-2.5">
        <span>{props.label}</span>
        <span class="font-600 tabular-nums text-[#5d4a38]">{props.format(props.value)}</span>
      </span>
      <input
        type="range"
        class="slider"
        min={props.min}
        max={props.max}
        step={props.step ?? 0.01}
        value={props.value}
        style={`--fill:${pct()}%`}
        onInput={(event) => props.onInput(Number(event.currentTarget.value))}
      />
    </label>
  );
}

export function Segmented<T extends string | number>(props: {
  value: T;
  options: ReadonlyArray<{ value: T; label: string }>;
  label?: string;
  onChange: (value: T) => void;
}) {
  return (
    <div class="flex flex-col gap-2">
      {props.label ? <span class="lbl">{props.label}</span> : null}
      <div class="seg" role="group">
        <For each={props.options}>
          {(option) => (
            <button
              type="button"
              class="seg-btn truncate"
              classList={{ "seg-btn-on": option.value === props.value }}
              aria-pressed={option.value === props.value}
              onClick={() => props.onChange(option.value)}
            >
              {option.label}
            </button>
          )}
        </For>
      </div>
    </div>
  );
}

export function Tile(props: {
  icon: JSX.Element;
  title: string;
  hint: string;
  accent: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      class="flex min-h-[110px] select-none flex-col items-start gap-2.5 rounded-[12px] border border-[#e4d2b3] bg-[#fdf5e6] p-3 text-left transition-colors hover:bg-[#f9ead1]"
      onClick={props.onClick}
    >
      <span
        class={`flex h-8 w-8 items-center justify-center rounded-[10px] ${props.accent}`}
      >
        {props.icon}
      </span>
      <span class="flex min-w-0 flex-col gap-0.5">
        <span class="text-[12.5px] font-500 leading-tight text-[#44322a]">{props.title}</span>
        <span class="text-[10.5px] leading-snug text-[#a08d77]">{props.hint}</span>
      </span>
    </button>
  );
}

export function Chip(props: { label: string; value: string; title?: string }) {
  return (
    <div class="chip min-w-0 flex-1" title={props.title}>
      <div class="flex min-w-0 flex-col">
        <span class="truncate text-[10.5px] leading-tight text-[#a08d77]">{props.label}</span>
        <span class="mt-0.5 truncate text-[13px] leading-tight tabular-nums text-[#44322a]">
          {props.value}
        </span>
      </div>
    </div>
  );
}

export function ToggleRow(props: {
  title: string;
  hint: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <div class="flex items-center justify-between gap-3 py-2">
      <div class="flex min-w-0 flex-col">
        <span class="text-[12.5px] text-[#44322a]">{props.title}</span>
        <span class="text-[10.5px] text-[#a08d77]">{props.hint}</span>
      </div>
      <Switch checked={props.checked} onChange={props.onChange} label={props.title} />
    </div>
  );
}
