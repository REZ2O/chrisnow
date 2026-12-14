import type { DictKey } from "./en-US";

export const zhCN = {
  "app.status.on": "雪正飘落",
  "app.status.paused": "雪暂停了",
  "app.status.snoozed": "已暂停下雪",
  "app.status.starting": "正在唤醒雪…",
  "app.status.failed": "覆盖层不可用",
  "app.status.blizzard": "暴风雪！",
  "app.master": "下雪",

  "tab.weather": "天气",
  "tab.settings": "设置",

  "weather.hero.title": "让桌面被雪埋住",
  "weather.hero.hint": "持续 22 秒的暴风雪",
  "weather.hero.busy": "白茫茫一片…",

  "weather.plow.title": "叫铲雪车",
  "weather.plow.hint": "清空所有窗沿",
  "weather.clear.title": "立即清雪",
  "weather.clear.hint": "让积雪全部融化",
  "weather.snooze.title": "暂停下雪",
  "weather.snooze.hint": "暂时停止飘雪",

  "weather.snooze.15": "15 分钟",
  "weather.snooze.60": "1 小时",
  "weather.snooze.tomorrow": "到明天",
  "weather.snooze.wake": "恢复下雪",
  "weather.snooze.until": "{time} 恢复",

  "weather.slider.snowfall": "降雪量",
  "weather.slider.accumulation": "积雪速度",
  "weather.slider.wind": "风力",
  "weather.slider.plow": "铲雪车每",
  "weather.slider.minutes": "{n} 分钟",
  "weather.slider.percent": "{n}%",

  "weather.value.off": "关闭",
  "weather.value.snowfall.light": "小雪",
  "weather.value.snowfall.steady": "中雪",
  "weather.value.snowfall.heavy": "大雪",
  "weather.value.pile.slow": "缓慢",
  "weather.value.pile.natural": "自然",
  "weather.value.pile.fast": "快速",
  "weather.value.wind.calm": "无风",
  "weather.value.wind.breezy": "微风",
  "weather.value.wind.gusty": "劲风",

  "chip.drift": "最深积雪",
  "chip.flakes": "空中雪花",
  "chip.next": "下次铲雪",
  "chip.off": "关闭",

  "settings.toggle.idleBoost.title": "空闲时加雪",
  "settings.toggle.idleBoost.hint": "你离开时雪下得更大",
  "settings.toggle.idleOnly.title": "仅空闲时下雪",
  "settings.toggle.idleOnly.hint": "工作时自动暂停",
  "settings.toggle.backgroundSnow.title": "窗口后方也下雪",
  "settings.toggle.backgroundSnow.hint": "雪会飘到其他应用背后",
  "settings.toggle.frost.title": "屏幕结霜",
  "settings.toggle.frost.hint": "冰霜从屏幕边缘蔓延",
  "settings.toggle.cursorInteraction.title": "光标搅动积雪",
  "settings.toggle.cursorInteraction.hint": "划过积雪会带起雪花",
  "settings.toggle.shakeToShed.title": "晃动窗口抖雪",
  "settings.toggle.shakeToShed.hint": "拖动窗口时积雪会掉落",

  "settings.seg.idle": "空闲判定",
  "settings.seg.idle.1": "1 分钟",
  "settings.seg.idle.2": "2 分钟",
  "settings.seg.idle.5": "5 分钟",
  "settings.seg.idle.10": "10 分钟",

  "settings.seg.quality": "画质",
  "settings.quality.high": "极清",
  "settings.quality.balanced": "均衡",
  "settings.quality.battery": "省电",

  "settings.seg.language": "语言",
  "settings.language.auto": "跟随系统",

  "settings.toggle.launch.title": "开机自启",
  "settings.toggle.launch.hint": "随 Windows 启动",
  "settings.launch.note": "由系统管理；若被组策略禁用可能无效。",

  "footer.quit": "退出 chrisnow",
  "footer.version": "v{v}",
} satisfies Record<DictKey, string>;
