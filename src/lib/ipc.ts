//! Thin typed wrapper over the panel ↔ Rust IPC surface (spec §8.4).

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Locale = "en-US" | "zh-CN" | "zh-TW";
export type UiLanguage = "auto" | Locale;
export type Quality = "high" | "balanced" | "battery";
export type ActionName = "bury" | "clear" | "plow" | "snooze" | "wake";

export interface Settings {
  enabled: boolean;
  snowfall: number;
  accumulation: number;
  wind: number;
  plowIntervalMin: number;
  idleBoost: boolean;
  idleOnly: boolean;
  idleThresholdMin: number;
  backgroundSnow: boolean;
  frost: boolean;
  cursorInteraction: boolean;
  shakeToShed: boolean;
  quality: Quality;
  launchAtLogin: boolean;
  uiLanguage: UiLanguage;
}

export interface Runtime {
  snoozedUntil: number | null;
  nextPlowAt: number | null;
  firstRun: boolean;
  overlay: string;
  material: boolean;
}

export interface Stats {
  fps: number;
  flakes: number;
  maxDepth: number;
  plows: number;
  windows: number;
  cpuMs: number;
  gpuMs: number;
}

export interface FullState {
  settings: Settings;
  runtime: Runtime;
  systemLocale: Locale;
  version: string;
}

export interface StateChanged {
  settings: Settings;
  runtime: Runtime;
}

/** Setting keys the backend whitelist accepts. */
export type SettingKey = keyof Settings;

export const DEFAULT_SETTINGS: Settings = {
  enabled: true,
  snowfall: 0.42,
  accumulation: 0.5,
  wind: 0.3,
  plowIntervalMin: 60,
  idleBoost: true,
  idleOnly: false,
  idleThresholdMin: 2,
  backgroundSnow: true,
  frost: true,
  cursorInteraction: true,
  shakeToShed: true,
  quality: "balanced",
  launchAtLogin: false,
  uiLanguage: "auto",
};

export const DEFAULT_RUNTIME: Runtime = {
  snoozedUntil: null,
  nextPlowAt: null,
  firstRun: false,
  overlay: "starting",
  material: false,
};

export const EMPTY_STATS: Stats = {
  fps: 0,
  flakes: 0,
  maxDepth: 0,
  plows: 0,
  windows: 0,
  cpuMs: 0,
  gpuMs: 0,
};

export const PLOW_INTERVALS = [15, 30, 45, 60, 90, 120, 180] as const;
export const IDLE_THRESHOLDS = [1, 2, 5, 10] as const;

export const getState = () => invoke<FullState>("get_state");
export const getStats = () => invoke<Stats>("get_stats");

export const setSetting = (key: SettingKey, value: unknown) =>
  invoke<void>("set_setting", { key, value });

export const action = (name: ActionName, arg?: number | string) =>
  invoke<void>("action", { name, arg: arg ?? null });

export const hidePanel = () => invoke<void>("hide_panel");
export const quit = () => invoke<void>("quit");

export const onStateChanged = (cb: (state: StateChanged) => void): Promise<UnlistenFn> =>
  listen<StateChanged>("state-changed", (event) => cb(event.payload));
