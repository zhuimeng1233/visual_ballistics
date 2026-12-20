# Visual Ballistics（可视化弹道）— Horizon Rust `.hmod`

专为 **Horizon（Rust Minecraft 26.3）** 打造的纯客户端原版弓 / 弩弹道落点指示模组，仅依赖 `horizon-mod-api`，支持中英双语（`zh_cn` / `en_us`）。

- **对齐版本**：Horizon **Nightly 2026-12-20 · `c666da0`**（`sdk-c666da0ce8ba97d5542e9d321d40f9df10455e29`）
- **适用范围**：纯客户端（`side = "client"`），无需服务端安装
- **开源协议**：MIT（见 [LICENSE](LICENSE)）

> **联机提示 / Multiplayer Notice**：本模组仅在客户端读取当前玩家与已同步实体状态以绘制弹道预测与测距 HUD，不会发送额外数据包或修改玩家操作；但部分服务器可能限制轨迹/落点指示类辅助功能，联机使用前请先确认服务器规则。

## 功能特性 / Features

- **原版物理逐 Tick 模拟**：
  - 弓（`minecraft:bow`）：使用客户端 `host.local_item_use()` 读取蓄力进度并按原版曲线计算初速（`power * 3.0`），含空气阻力 `0.99`、水中阻力 `0.60`、重力 `-0.05` 及玩家移动速度继承。
  - 弩（`minecraft:crossbow`）：主/副手持有已上膛的弩时自动激活；通过 `minecraft:charged_projectiles` 组件区分普通箭矢（初速 `3.15`）与烟花火箭（初速 `1.6`、无重力）。
- **3D 抛物线轨迹 + 落点方框准星**：
  - 使用 `WorldDrawContext::lines` 绘制半透明抛物线弧线与朝向摄像机的黄色方框准星。
  - 预测命中生物时自动变橙色，命中头部区域高亮为红色。
- **狙击镜风格测距 HUD**：
  - 在准星右上方显示黄色 `093 M` 格式测距、预计飞行时间（秒）以及双语命中目标名（`命中: ...` / `HIT: ...`）。
- **游戏内设置与快捷键**：
  - `Options > Mods > Visual Ballistics` 中可独立开关总功能、抛物线轨迹、落点方框、HUD 测距。
  - `Options > Controls` 中注册快捷键（默认 `V` 键）一键开关弹道指示。

## 已知限制 / Known Limitations

- 当前 Horizon `c666da0` SDK 中 `entity.on_ground` 与 `entity.spectator` 仅服务端可读，客户端会分别回退到 `true` 与 `false`；跳射时的垂直速度继承可能存在轻微偏差。

## 本地编译 / Build Locally

### 1. 安装 `cargo-horizon-mod`（如尚未安装）
```bash
cargo install --locked --git https://github.com/horizon-rust/horizon --rev c666da0ce8ba97d5542e9d321d40f9df10455e29 cargo-horizon-mod
```

### 2. 构建沙箱 WebAssembly `.hmod`（推荐）
> `cargo horizon-mod build --wasm` 会自动拉取 `Cargo.toml` 锁定的签名 SDK（`.horizon/sdk/`），并按需安装 Horizon 要求的 Rust 工具链（`1.99.1` + `rust-src` + `wasm32-unknown-unknown`）。
```bash
cargo horizon-mod build --wasm
```

### 3. 运行单元测试与校验打包产物
```bash
cargo +1.99.1 test
cargo horizon-mod check target/horizon-mod/visual_ballistics.hmod
```

将生成的 `target/horizon-mod/visual_ballistics.hmod` 放入实例的 `horizon-mods/` 目录，并在 `horizon-mods.txt` 中加入：
```text
mod.visual_ballistics:true
```
