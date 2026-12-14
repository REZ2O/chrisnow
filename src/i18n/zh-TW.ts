import type { DictKey } from "./en-US";

export const zhTW = {
  "app.status.on": "雪正在飄落",
  "app.status.paused": "雪已暫停",
  "app.status.snoozed": "已暫停下雪",
  "app.status.starting": "正在喚醒雪…",
  "app.status.failed": "覆蓋層無法使用",
  "app.status.blizzard": "暴風雪！",
  "app.master": "下雪",

  "tab.weather": "天氣",
  "tab.settings": "設定",

  "weather.hero.title": "讓桌面被雪埋住",
  "weather.hero.hint": "持續 22 秒的暴風雪",
  "weather.hero.busy": "白茫茫一片…",

  "weather.plow.title": "叫鏟雪車",
  "weather.plow.hint": "清空所有窗沿",
  "weather.clear.title": "立即清雪",
  "weather.clear.hint": "讓積雪全部融化",
  "weather.snooze.title": "暫停下雪",
  "weather.snooze.hint": "暫時停止飄雪",

  "weather.snooze.15": "15 分鐘",
  "weather.snooze.60": "1 小時",
  "weather.snooze.tomorrow": "到明天",
  "weather.snooze.wake": "恢復下雪",
  "weather.snooze.until": "{time} 恢復",

  "weather.slider.snowfall": "降雪量",
  "weather.slider.accumulation": "積雪速度",
  "weather.slider.wind": "風力",
  "weather.slider.plow": "鏟雪車每",
  "weather.slider.minutes": "{n} 分鐘",
  "weather.slider.percent": "{n}%",

  "weather.value.off": "關閉",
  "weather.value.snowfall.light": "小雪",
  "weather.value.snowfall.steady": "中雪",
  "weather.value.snowfall.heavy": "大雪",
  "weather.value.pile.slow": "緩慢",
  "weather.value.pile.natural": "自然",
  "weather.value.pile.fast": "快速",
  "weather.value.wind.calm": "無風",
  "weather.value.wind.breezy": "微風",
  "weather.value.wind.gusty": "勁風",

  "chip.drift": "最深積雪",
  "chip.flakes": "空中雪花",
  "chip.next": "下次鏟雪",
  "chip.off": "關閉",

  "settings.toggle.idleBoost.title": "閒置時加雪",
  "settings.toggle.idleBoost.hint": "你離開時雪下得更大",
  "settings.toggle.idleOnly.title": "僅閒置時下雪",
  "settings.toggle.idleOnly.hint": "工作時自動暫停",
  "settings.toggle.backgroundSnow.title": "視窗後方也下雪",
  "settings.toggle.backgroundSnow.hint": "雪會飄到其他應用程式背後",
  "settings.toggle.frost.title": "螢幕結霜",
  "settings.toggle.frost.hint": "冰霜從螢幕邊緣蔓延",
  "settings.toggle.cursorInteraction.title": "游標攪動積雪",
  "settings.toggle.cursorInteraction.hint": "劃過積雪會帶起雪花",
  "settings.toggle.shakeToShed.title": "晃動視窗抖雪",
  "settings.toggle.shakeToShed.hint": "拖動視窗時積雪會掉落",

  "settings.seg.idle": "閒置判定",
  "settings.seg.idle.1": "1 分鐘",
  "settings.seg.idle.2": "2 分鐘",
  "settings.seg.idle.5": "5 分鐘",
  "settings.seg.idle.10": "10 分鐘",

  "settings.seg.quality": "畫質",
  "settings.quality.high": "極清",
  "settings.quality.balanced": "均衡",
  "settings.quality.battery": "省電",

  "settings.seg.language": "語言",
  "settings.language.auto": "跟隨系統",

  "settings.toggle.launch.title": "開機自啟",
  "settings.toggle.launch.hint": "隨 Windows 啟動",
  "settings.launch.note": "由系統管理；若被群組原則停用可能無效。",

  "footer.quit": "結束 chrisnow",
  "footer.version": "v{v}",
} satisfies Record<DictKey, string>;
