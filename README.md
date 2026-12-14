# chrisnow

**Snow on your Windows desktop — flakes settle on the tops of real windows, drift up, get plowed, and melt away.**
**桌面下雪 — 雪花会落在真实窗口的檐口上、慢慢堆成雪檐，再由小铲雪车清走、最后融化。**

<a id="english"></a>
## English

chrisnow is a Windows desktop snowfall toy. A transparent, click-through overlay sits on every monitor: GPU-simulated flakes fall in front of your windows, land on their top edges, pile into lumpy drifts, and are cleared by a little red plow. A small control panel (opened on launch, or from the tray) drives intensity, accumulation, wind, plow interval, idle behaviour, quality and language.

- **Overlay**: Rust + winit + wgpu. Flake integration runs in GPU compute passes; the snow height field, angle-of-repose relaxation, plows and cursor/shake interaction run on the CPU.
- **Panel**: Tauri v2 + SolidJS + UnoCSS, a normal window with a title bar. UI in `zh-CN` / `zh-TW` / `en-US` with system-language auto-detection.
- **Requirements**: Windows 10 1809+ / Windows 11, x64, a DirectX 12 or Vulkan GPU, WebView2 (preinstalled on Windows 11).

### Commands

```bash
# 0. Prerequisites: Node.js 20+, pnpm, Rust stable (rustup), MSVC build tools, WebView2

# 1. Install / restore JavaScript dependencies
pnpm install

# 2. Run in development (vite + overlay + panel; the panel opens on launch)
pnpm tauri dev

# 3. Frontend only, in a browser (no overlay, no tray)
pnpm dev

# 4. Build an installer
pnpm tauri build
# → src-tauri/target/release/bundle/ (msi / nsis)

# 5. Portable build: one self-contained .exe, nothing to install
pnpm tauri build --no-bundle
# → src-tauri/target/release/chrisnow.exe
#    copy it anywhere and run it; only the WebView2 runtime is required
#    (part of Windows 11, normally already present on Windows 10 via Edge)

# 6. Rust checks and tests
cd src-tauri
cargo check --all-targets
cargo test --lib
```

### Smoke test without the panel

```bash
cd src-tauri
CHRISNOW_SPIKE_SECS=10 CHRISNOW_DEBUG=1 cargo run --example spike_transparent
```

It opens the overlay for a few seconds and prints fps, live flake count, deepest drift and deposit counts.

Settings live in `%APPDATA%\tech.rez2o.chrisnow\settings.json` (`state.json` next to it).

<a id="中文"></a>
## 中文

chrisnow 是一个 Windows 桌面飘雪玩具。每块显示器上铺一层可点击穿透的透明覆盖层：雪花在窗口前方飘落，落到窗口顶边后堆成起伏的雪檐，再由一辆小红铲雪车犁走。托盘菜单（或首次运行时自动弹出的）小面板用于调整降雪量、积雪速度、风力、铲雪间隔、空闲行为、画质与界面语言。

- **覆盖层**：Rust + winit + wgpu。粒子积分在 GPU compute pass 中完成；高度场、休止角松弛、铲雪车、光标扫雪与窗口抖雪在 CPU 侧运行。
- **控制面板**：Tauri v2 + SolidJS + UnoCSS，普通带标题栏窗口。支持 `zh-CN` / `zh-TW` / `en-US`，默认跟随系统语言。
- **环境要求**：Windows 10 1809+ / Windows 11，x64，支持 DirectX 12 或 Vulkan 的显卡，WebView2（Windows 11 自带）。

### 命令

```bash
# 0. 前置：Node.js 20+、pnpm、Rust stable（rustup）、MSVC 构建工具、WebView2

# 1. 安装 / 还原 JavaScript 依赖
pnpm install

# 2. 开发运行（vite + 覆盖层 + 面板，启动时自动弹出面板）
pnpm tauri dev

# 3. 只跑前端（浏览器里调试面板，无覆盖层与托盘）
pnpm dev

# 4. 打包
pnpm tauri build
# → 产物在 src-tauri/target/release/bundle/（msi / nsis）

# 5. 打包便携版：单个自包含 exe，免安装
pnpm tauri build --no-bundle
# → src-tauri/target/release/chrisnow.exe
#    拷到任意目录双击即可运行；只依赖 WebView2 运行时
#    （Windows 11 自带；Windows 10 通常随 Edge 已安装）

# 6. Rust 检查与测试
cd src-tauri
cargo check --all-targets
cargo test --lib
```

### 不启动面板的冒烟测试

```bash
cd src-tauri
CHRISNOW_SPIKE_SECS=10 CHRISNOW_DEBUG=1 cargo run --example spike_transparent
```

会打开几秒覆盖层，并打印帧率、实时雪花数、最深积雪与沉积事件数。

配置文件位于 `%APPDATA%\tech.rez2o.chrisnow\settings.json`（同目录下还有 `state.json`）。

## Layout / 目录

| Path | Purpose / 用途 |
| --- | --- |
| `src/` | Panel (SolidJS): `App.tsx`, `components/`, `i18n/`, `lib/ipc.ts` / 控制面板前端 |
| `src-tauri/src/app/` | Settings, store, tray, autostart, IPC commands / 设置、存储、托盘、自启、命令 |
| `src-tauri/src/overlay/` | winit loop, transparent windows, wgpu renderer, simulation / 覆盖层与渲染/模拟 |
| `src-tauri/src/overlay/sim/` | Height field (`roof`), ledges, plows, clock, spawn requests / 高度场、檐口、铲雪车 |
| `src-tauri/src/overlay/renderer/shaders/` | WGSL: particles, sprites, piles, occluders, frost / 着色器 |
| `src-tauri/examples/spike_transparent.rs` | Standalone transparency + GPU smoke test / 独立冒烟测试 |
| `doc/spec.md` | The implementation spec this project follows / 实现规格书 |
| `doc/Frostline/` | Vendored original Frostline source, for reference / 原版源码副本（参考用） |

## Credits / 致谢

This project is a from-scratch Rust/Tauri reimplementation of **Frostline** — the original snow-on-your-windows desktop toy by **Yorben Vander Sleyen** (MIT). The particle constants, height-field behaviour, plow state machine, snowflake atlas and overall feel are ported from it; everything here is an homage to that work.

本项目是对 **Frostline** 的 Rust/Tauri 重写。原版由 **Yorben Vander Sleyen** 创作并以 MIT 许可发布：雪檐的休止角松弛、铲雪车状态机、粒子参数与雪花图集都参考自它。感谢原作者做出这么可爱的东西。

- Original / 原版: <https://yorben.me/frostline/> · <https://github.com/Yvsleyen00941/Frostline>
- Original license / 原版许可: MIT (see `doc/Frostline/LICENSE`)

## License / 许可证

This project is licensed under the MIT License. See [`LICENSE`](LICENSE).
本项目采用 MIT 许可证，详见 [`LICENSE`](LICENSE)。
