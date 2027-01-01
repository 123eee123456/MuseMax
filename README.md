# MuseMax v0.11.3 更新说明（二创版）

基于 [ldjx7/multi-agent-account-manager](https://github.com/ldjx7/multi-agent-account-manager) v0.10.1 二创。
v0.11.3 在 0.11.2（更名 MuseMax + 新图标 + 右键菜单）基础上，按参考图重做账号卡片额度区，修复右键菜单层级，并把仓库迁移到新地址。

## 一、账号卡片额度区（按参考图）

```
周额 100% · 1月4日刷新  🎬 0        剩余词元 1B
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━（蓝色额度条，与百分比同步）
```

- **周额百分比**：读取账号真实额度（`quotaDetail.planUsedPercent` → 剩余百分比 = 100 - 已用；无则用 `quotaPercent`）。
- **刷新日期**：来自额度里的重置时间，文案按参考图改为「刷新」（如 `1月4日刷新`）。
- **视频图标**：恢复为原来的图标标签（`🎬 0` / `🎬 24h:N` / `🎬 剩x/y`），放在刷新日期后面。
- **剩余词元**：从额度文案解析「剩余 X 亿个词元」，按参考图用 B 为单位（10 亿 = 1B，`formatTokenBillions`）；接口未返回时显示 `--`。
  - 实测：账号「1」的额度文案含「已使用 0%（剩余 10 亿个词元）」→ 显示 `剩余词元 1B`；
  - 另两个免费账号 Muse 接口只返回「已使用 0%」，没有词元数据 → 显示 `剩余词元 --`（不是没读取，是接口未返回；悬浮卡片可看完整额度文案）。
- **额度条**：蓝色 `#2f6bff`（额度偏低转琥珀、已限额转红），宽度 = 剩余百分比，与文字同步；全宽、5px 高。
- 文案用「周额」；空间不足时优先保证百分比、刷新日期、视频标签、剩余词元完整显示（字号 10.5px、间距 4px）。

## 二、右键菜单置顶

- 菜单宿主改为 `popover="manual"` 并在渲染后 `showPopover()`，进入浏览器 **top layer**，任何侧栏/工具栏/详情面板的 z-index 都盖不住。
- 新增 `positionAccountContextMenu`：按菜单真实宽高在视口内收拢——右边放不下就左移，下面放不下就向上展开，菜单最大高度 `calc(100vh - 16px)` 可滚动。
- 实测：右键账号行后菜单 `acc-ctx-menu` 完整显示在窗口内（bounds 280,261,295,380，窗口 2561 宽）。

## 三、仓库迁移

- 新仓库：https://github.com/123eee123456/MuseMax （源码已推送 main 分支）
- `src/main.ts`：`PROJECT_GITHUB_URL` 与「我」页仓库文案 → 新仓库。
- `src-tauri/src/updater.rs`：5 个更新源地址（latest.json / latest-community.json / GitHub API / releases 页）全部 → 新仓库。
- 旧仓库 `123eee123456/multi-agent-account-manager` 同步发布 v0.11.3，让 0.11.2 客户端能自动升级到 0.11.3 并切换到新仓库。

## 四、Android 瘦身

- Rust 库构建时启用：`opt-level = "z"`、`lto = true`、`codegen-units = 1`、`panic = "abort"`、`strip = "symbols"`（通过环境变量 `CARGO_PROFILE_RELEASE_*` 传入，不写进 Cargo.toml）。
- `libmulti_agent_account_manager_lib.so`：50.6 MB → 15.19 MB；`libdiehao_sing_box.so` 25.61 MB（已 `-s -w -trimpath`）。
- APK：82,206,225 字节（0.11.2）→ **45,063,697 字节**（0.11.3，42.98 MB），减少约 45%。
- 注意：不要把优化 profile 写进 Cargo.toml，Windows GNU 链接 cdylib 会报 `export ordinal too large`。

## 五、构建产物（v0.11.3）

| 端 | 文件 | 大小 | SHA-256 |
| --- | --- | --- | --- |
| Windows x64 | `MuseMax-v0.11.3-Windows安装包.exe`（GitHub 附件名 `community-windows-x64-setup.exe`） | 38.83 MB（40,711,564 字节） | `5897440573aafaf6e84b86c8f20ea68f96fc99e1730e343ff026fda9e6bbb415` |
| Android arm64 | `MuseMax-v0.11.3-Android安装包.apk`（GitHub 附件名 `community-android-universal-release.apk`） | 42.98 MB（45,063,697 字节） | `efff8d81142b753f3f77471ce9c2ee01a9ab420f90c72969f5ec2c2d2511973d` |

- Windows：轻量 NSIS 安装器，静默覆盖安装 `/S /D=D:\Diehao`，taskkill 旧进程、自动重启、删除旧叠号快捷方式。安装器需从简单路径运行。
- Android：universal/release 仅 arm64-v8a；zipalign 16KB 对齐 + apksigner v2/v3 签名通过；`aapt2 dump badging`：package `com.ldjx.accountmanager`、versionCode 11003、versionName 0.11.3、application-label `MuseMax`。
- 签名证书：`CN=Diehao Fork`，SHA-256 `8f3dd12705ca026b72a0b3fe4006d0bf0e087fe40a6743dee900bd660b8631d7`。

## 六、验证记录（v0.11.3）

| 检查 | 结果 |
| --- | --- |
| `tsc --noEmit` / `vite build` | 通过 |
| Windows Rust release 编译（默认 profile） | 通过；exe VersionInfo：ProductName=MuseMax、FileVersion 0.11.3 |
| 轻量 NSIS 编译 + 静默安装 `/S /D=D:\Diehao` | 通过（exit 0）；卸载项显示 MuseMax 0.11.3 / D:\Diehao |
| 安装后启动 + 可访问性树/截图 | 通过：卡片显示「周额 100% · 1月7日刷新 🎬 0 剩余词元 --」「周额 100% · 1月4日刷新 🎬 0 剩余词元 1B」「周额 100% · 1月8日刷新 🎬 0 剩余词元 --」，蓝色额度条满格；右键菜单 bounds 在窗口内 |
| Android Rust 交叉编译（体积优化环境变量）+ Gradle | 通过；.so 15.19MB；APK 42.91MB 未签名 |
| APK 签名/对齐/badging | 通过；42.98MB；versionCode 11003 / versionName 0.11.3 / label MuseMax |
| GitHub Release（新仓库） | v0.11.3-fork 已发布 Latest，4 个附件 uploaded；latest-community.json 在线 HTTP 200，version=0.11.3，size/sha256 一致 |
| GitHub Release（旧仓库过渡） | v0.11.3-fork 已发布 Latest，4 个附件 uploaded；清单指向新仓库 |

## 七、许可与声明

沿用上游 Apache-2.0 与 muse-launcher 的 MIT 实现；本项目为个人二创，与上游作者及 muse.ai / Meta 无从属关系。
