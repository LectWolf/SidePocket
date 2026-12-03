# SidePocket — 侧栏桌面收纳工具 · 完整架构与开发规划

> **产品定位**：面向 Windows 的轻量、高颜值、可扩展侧栏桌面收纳与快捷空间工具。平时以极简半透明悬浮胶囊隐匿于屏幕边缘，用时一触即达，支持真实文件空间托管、外部目录映射、全屏智能避让、可靠数据存档与开放式卡片插件生态。

---

## 1. 技术栈选型与硬性约束

| 层级 | 选型 | 核心理由 |
| :--- | :--- | :--- |
| **桌面框架** | **Tauri 2** | 复用系统 WebView2，安装包小（~5–8 MB）、无 Electron 内存包袱，多窗口与系统权限控制完善 |
| **系统后端** | **Rust** (`windows` / `notify` / `trash` / `sha2`) | 原生零开销，直接调用 Win32 API 处理窗口置顶、全屏检测、高清 Shell 图标提取、文件监听与原子写盘 |
| **前端框架** | **Vue 3 (`<script setup>`) + TypeScript + Vite** | 细粒度响应式代理（高频拖拽、倒计时、实时文件监听不触发整树重绘），内置动效丝滑，体系成熟稳定 |
| **状态与样式** | **Pinia + Tailwind CSS v4 + CSS Design Tokens** | 语义化主题变量一键切换亮/暗模式；同时可将变量透传给外部插件保持视觉统一 |
| **系统毛玻璃** | `window-vibrancy` (Windows DWM Acrylic/Mica) | 原生 Windows 11 磨砂/云母材质，随系统亮暗主题同步更新窗口底层色调 |
| **包管理** | **pnpm** | 与本机环境 (`pnpm 11.8.0`, `Node 24`, `Rust 1.97`) 完全匹配 |

### 关键设计约束
- **无系统托盘 + 单实例唤醒**：应用不驻留系统托盘；通过侧栏顶部设置入口打开独立设置窗口管理退出、重启与开机自启。集成 `tauri-plugin-single-instance`（重复启动程序时自动唤出侧栏）与全局快捷键，杜绝“隐藏后找不回来”的死锁情况。
- **100% 零原生前端控件**：全局禁止原生 `<select>`、`<input type="checkbox">`、原生滑块、浏览器默认右键菜单、`alert/confirm/prompt`、原生 `title` 提示与原生滚动条，全部采用自研统一视觉组件。

---

## 2. 总体系统架构

```mermaid
flowchart TB
    subgraph WindowsOS["Windows 操作系统层"]
        Win32["Win32 API / DWM / Shell"]
        FS["本地文件系统 & Vault 托管空间目录"]
        Hotkey["全局快捷键 & 开机自启"]
    end

    subgraph RustCore["Rust 后端核心 (src-tauri)"]
        WinMgr["Window & Visibility Controller\n(三窗口管理 · 贴边吸附 · 全屏/桌面检测)"]
        SpaceSvc["Space & File Service\n(托管目录操作 · 映射目录监听 · 回收站安全删)"]
        IconSvc["Shell Icon Pipeline\n(IShellItemImageFactory · 本地 PNG 缓存)"]
        StorageSvc["Safe Storage & Backup Engine\n(原子写入 · 滚动快照 · SHA-256 校验与恢复)"]
        PluginHost["Plugin Manager & Bridge\n(plugins 目录扫描 · 清单校验 · 权限鉴权)"]
    end

    subgraph UIWindows["多窗口 Vue 3 前端"]
        HandleWin["Handle Window\n悬浮边缘胶囊 (34×96px)"]
        DrawerWin["Drawer Window\n侧栏抽屉主界面 (320~392px)"]
        SettingsWin["Settings Window\n独立居中设置窗口 (840×600px)"]
    end

    subgraph PluginSystem["统一卡片插件层"]
        Builtin["内置核心插件\n托管分组 / 文件夹映射 / 最近使用"]
        External["外部目录插件 (plugins/)\n倒计时示例 / 录音备忘示例 / 第三方插件"]
    end

    Win32 <--> WinMgr
    Win32 <--> IconSvc
    FS <--> SpaceSvc
    FS <--> StorageSvc
    FS <--> PluginHost
    Hotkey <--> WinMgr

    WinMgr <--> HandleWin
    WinMgr <--> DrawerWin
    WinMgr <--> SettingsWin

    DrawerWin --> PluginSystem
    PluginSystem <--> PluginHost
    DrawerWin <--> SpaceSvc
    DrawerWin <--> IconSvc
    SettingsWin <--> StorageSvc
    SettingsWin <--> PluginHost
```

---

## 3. 核心模块设计

### 3.1 多窗口架构与显示避让策略

应用由 **3 个无边框透明窗口** 协同工作，均采用自绘控件；`handle` 与 `drawer` 设置 `WS_EX_TOOLWINDOW`（不在任务栏与 `Alt+Tab` 中出现）：

1. **悬浮胶囊窗口 (`handle`)**
   - 贴靠屏幕右侧（支持拖到左侧自动换边），平时低透明度半隐身，悬停时平滑淡入并微微弹出。
   - 支持按住底部 6 点握把上下自由拖动停靠高度并记忆位置。
   - 拖拽文件悬停在胶囊上 `250ms` 自动触发展开侧栏。
2. **侧栏抽屉窗口 (`drawer`)**
   - 展开时动态读取当前屏幕工作区（`SPI_GETWORKAREA`），**精准避让任务栏**，以 `180ms` 缓动动画贴边展开。
   - 失焦自动收起（支持顶部「钉住 Pin」按钮锁定常驻）。
3. **独立设置窗口 (`settings`)**
   - 点击侧栏设置图标居中打开，常规任务栏可见（方便切换），左侧导航栏 + 右侧配置区，涵盖：常规与自启、外观主题、显示与停靠策略、空间与存档管理、插件管理、退出应用。

**胶囊显示避让引擎（Visibility Policy）**：
Rust 侧结合 Windows `SetWinEventHook`（监听前台窗口切换）与状态校验，支持三档策略：
- **非全屏显示（默认）**：常规桌面与窗口状态下显示；一旦检测到全屏游戏/全屏视频（`SHQueryUserNotificationState` + 前台窗口覆盖屏幕尺寸校验，排除桌面本身），立即隐藏胶囊，退出全屏后自动恢复。
- **仅在桌面显示**：仅当前台窗口为桌面（`Progman` / `WorkerW`）或所有普通窗口最小化时显示胶囊，工作窗口覆盖时自动隐退。
- **仅快捷键唤出（隐藏胶囊）**：完全隐藏胶囊，通过全局快捷键（如 `Alt + Space`）随时唤出侧栏。
- **扩展能力**：支持应用黑名单（指定软件在前台时自动隐藏）。

---

### 3.2 「真实本地空间」托管与文件夹映射机制

SidePocket 将「空间」直接锚定在真实本地目录，让文件天然安全、可跨工具访问且永不锁死在私有格式中：

1. **托管空间根目录（Space Vault）**
   - 默认路径 `%USERPROFILE%\SidePocket\Vault`（可在设置中自定义并一键迁移）。
   - 每个「托管分组卡片」在 Vault 下对应独立子目录（如 `Vault/<space-slug>/<card-id>/`），支持在侧栏网格/列表中直接浏览、重命名、新建子文件夹、内联进入下级目录、打开文件及在资源管理器中定位。
2. **拖入行为与安全护栏**
   - **普通文件 / 文件夹 / `.lnk` 快捷方式**：拖入托管分组卡片默认**移动**到该卡片对应的真实目录（按住 `Ctrl` 拖入为**复制**；设置中可切换默认行为）。
   - **`.exe` 智能防破坏保护**：若从 `Program Files`、`AppData` 等程序安装目录直接拖入 `.exe` 可执行文件，系统自动识别并在托管目录中**生成 `.lnk` 快捷方式**（伴随轻提示），避免挪走主程序导致依赖 DLL 缺失崩溃。
   - **冲突与安全删除**：同名文件拖入弹出自定义冲突处理对话框（重命名保留 / 替换 / 取消）；在侧栏删除默认移入 **Windows 回收站**（`trash` crate）。
3. **外部文件夹映射卡片（Folder Mirror）**
   - 可将本机任意目录（如 `下载`、`桌面`、`项目目录`）映射为一张实时卡片，通过 `notify` crate 监听目录增删改，秒级同步到侧栏。
4. **高清图标与预览管线**
   - 统一通过 Windows `IShellItemImageFactory` 提取 `.exe` / `.lnk` / `.url` / 文件夹 / 文档的高清带透明通道图标（64×64 / 128×128），按 `路径 + 修改时间` 缓存为本地 PNG。

---

### 3.3 四层数据安全与防丢失存档机制

严格区分 **用户真实文件（Vault 目录）** 与 **应用配置/元数据（`%AppData%\SidePocket\meta\`）**：

```text
%AppData%\SidePocket\
├── meta/
│   ├── settings.json        # 外观、显示策略、快捷键、空间根路径、自启配置
│   ├── workspace.json       # 空间标签、卡片实例列表、布局排序、折叠状态
│   ├── recent.json          # 最近使用记录
│   ├── manifest.lock.json   # 各数据文件的 SHA-256 校验和与版本号
│   └── plugin-data/         # 各插件独立存储 (<plugin-id>.json)
├── backups/                 # 自动滚动存档（默认保留最近 10 份时间戳快照）
├── corrupted/               # 异常现场留存目录
├── cache/icons/             # 图标缓存（可随时安全清空重建）
└── plugins/                 # 外部插件安装目录
```

1. **原子写入**：先写 `*.tmp` → `sync_all()` 刷盘 → JSON 校验 → 原子替换目标文件，杜绝断电或强杀写坏原文件。
2. **滚动自动快照**：结构变更自动节流生成快照，保留最近 **10 份**完整元数据与 SHA-256 清单。
3. **启动自检与异常恢复弹窗**：启动校验 Schema 与哈希；如检测到损坏或丢失，留存现场至 `corrupted/` 并弹出**自定义恢复向导**，展示损坏项与最近完好快照时间，由用户选择「一键恢复最近存档」「选择历史快照」或「重置」，绝不静默丢数据。若映射目录或 Vault 失效，卡片给出醒目失效标记与重定位操作。
4. **手动导出/导入**：支持导出完整 `.spbackup.zip`（可选含 Vault 文件）及一键恢复。

---

### 3.4 零原生 UI 组件体系与亮暗主题系统

- **自研组件库 (`src/components/ui/`)**：`SpButton`、`SpIconButton`、`SpInput`、`SpSwitch`、`SpSegmented`、`SpSelect`、`SpTooltip`、`SpContextMenu`、`SpModal`、`SpScrollArea`、`SpWindowBar`、`SpToastHost`。
- **亮暗双模式与 DWM 同步**：支持 `跟随系统 / 深色模式 / 浅色模式` 三态切换，Semantic CSS Tokens 与 Windows DWM 深浅标志及 Acrylic 底色实时同步，并广播 `theme-change` 事件给所有插件。

---

### 3.5 底层统一插件引擎（内置与外部同构）

每一张卡片都是一个插件实例——内置卡片与 `%AppData%\SidePocket\plugins/<plugin-id>/` 下的外部插件共用同一套注册表、生命周期、布局容器与权限协议。

- **外部插件规范**：包含 `manifest.json`（`id`、`name`、`version`、`entry`、`style`、`permissions`、`configSchema`）、`index.js`（框架无关 ES Module，导出 `mount(container, sdk)` / `unmount()`）、`style.css`（可直接使用 `--sp-*` 主题变量）。
- **受控 `CardSDK`**：按声明权限提供独立存储（享原子写入与备份保护）、主题订阅、系统通知、Vault 写入、麦克风录音及安全打开外部资源能力；外部插件运行在独立 Error Boundary 内，报错仅影响自身卡片。
- **内置核心插件**：`core.pocket-group`（托管分组）、`core.folder-mirror`（文件夹映射）、`core.recent`（最近使用）。
- **外部示例插件**：`sample.countdown`（倒计时/番茄钟）、`sample.voice-memo`（录音备忘并归档至空间）。

---

## 4. 分阶段开发路线图

| 阶段 | 核心交付目标 | 验收标准 |
| :--- | :--- | :--- |
| **Phase 1：骨架、多窗口与非原生 UI 基座** | Tauri 2 + Vue 3 + Tailwind v4；无托盘三窗口（胶囊 / 抽屉 / 设置）、DWM 毛玻璃与亮暗同步、单实例唤醒、`WS_EX_TOOLWINDOW` 避让任务栏、自研 UI 基础组件库 | 胶囊贴边可上下拖动与左右换边；点击/悬停平滑滑出避让任务栏的侧栏；设置窗可独立打开切换亮暗主题与退出应用；零原生控件 |
| **Phase 2：显示避让、数据存档与开机自启** | 全屏检测避让、三档显示策略、全局热键、开机自启；原子写入 + 10 份滚动备份 + 启动校验恢复弹窗 + 手动备份导入导出 | 全屏游戏/视频时胶囊自动隐藏；人为破坏配置重启弹出恢复弹窗可一键回滚；开机自启可用 |
| **Phase 3：真实托管空间、文件夹映射与核心卡片** | Vault 目录管理、拖入移动/复制、`.exe` 快捷方式保护、回收站删除、高清图标缓存、`notify` 实时监听；落地 3 张内置核心卡片与拼音模糊搜索 | 拖入桌面文件自动归档并展示高清图标；映射「下载」实时同步；卡片支持子目录浏览与快捷打开 |
| **Phase 4：统一插件引擎与示例外部插件** | 插件注册表、本地 `plugins/` 扫描热加载、权限校验、Error Boundary 隔离与设置页插件管理；交付「倒计时」「录音备忘」2 个外部示例插件 | 设置页可启用/禁用/导入本地插件并添加到侧栏；倒计时与录音适配亮暗模式，录音文件自动归档至空间 |
| **Phase 5：细节打磨与打包发布** | 拖拽排序动效优化、多显示器/高 DPI 边界测试、常驻内存调优、NSIS/MSI 安装包构建 | 动画流畅无闪烁，轻量低占用，全流程无原生控件残留 |
