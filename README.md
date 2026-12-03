<div align="center">
  <img src="docs/images/logo.svg" width="92" height="92" alt="SidePocket Logo" />
  <h1>SidePocket</h1>
  <p><strong>轻量、优雅、可扩展的 Windows 桌面侧栏收纳与快捷启动口袋</strong></p>
  <p>
    <a href="https://github.com/LectWolf/SidePocket/releases/latest">
      <img src="https://img.shields.io/github/v/release/LectWolf/SidePocket?style=flat-square&color=4B72F5&label=Release" alt="Latest Release" />
    </a>
    <a href="https://github.com/LectWolf/SidePocket/releases/latest">
      <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0ea5e9?style=flat-square" alt="Platform" />
    </a>
    <a href="https://tauri.app/">
      <img src="https://img.shields.io/badge/Tauri%202-Rust%20%2B%20Vue%203-24c8db?style=flat-square" alt="Tech Stack" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/github/license/LectWolf/SidePocket?style=flat-square&color=16a34a" alt="License" />
    </a>
  </p>
  <p>
    <a href="https://github.com/LectWolf/SidePocket/releases/latest">下载安装包</a>
    ·
    <a href="#功能亮点">功能亮点</a>
    ·
    <a href="#界面预览">界面预览</a>
    ·
    <a href="docs/PLUGIN_GUIDE.md">扩展卡片开发</a>
    ·
    <a href="#从源码构建">从源码构建</a>
  </p>
</div>

<br />

<div align="center">
  <img src="docs/images/hero-preview.png" alt="SidePocket 侧栏抽屉主界面预览" width="100%" />
</div>

---

## 简介

**SidePocket** 是一款专为 Windows 10 / 11 打造的桌面侧边口袋工具，基于 **Tauri 2 (Rust) + Vue 3** 构建。它将零散的桌面快捷方式、常用软件、实时目录映射与轻量小组件收纳至屏幕边缘的隐形胶囊中——平时悄然退隐，鼠标轻触屏幕边缘或按下 `Shift + Space` 即可零延迟呼出，让桌面始终保持整洁专注。

---

## 下载与安装

前往 [**GitHub Releases**](https://github.com/LectWolf/SidePocket/releases/latest) 获取最新构建版本：

| 分发形式 | 文件名 | 适用场景 | 说明 |
| :--- | :--- | :--- | :--- |
| **自制安装向导（推荐）** | `SidePocket-Setup-0.1.2-x64.exe` | 日常长期使用 | 自主开发的亚克力毛玻璃安装器，支持自定义路径、快捷方式、零延迟开机自启、覆盖升级与干净卸载 |
| **绿色便携版** | `SidePocket-0.1.2-win-x64-portable.zip` | U 盘随身 / 免安装试用 | 解压即运行 `SidePocket.exe`，不修改系统安装项 |

### 自制毛玻璃安装器特点
- 与主程序一致的无边框 Acrylic 亚克力视觉语言，轻巧独立，无冗余捆绑与传统向导广告。
- 自动识别旧版本安装路径，支持无损覆盖升级并完整保留个人收纳空间与设置数据。
- 内置自卸载能力（`SidePocket.exe --uninstall`），支持分别勾选保留或清理个人配置目录与收纳盒文件。

> **关于 Windows SmartScreen 提示**：在尚未接入代码签名或新版本刚发布时，Windows Defender SmartScreen 可能提示“Windows 已保护你的电脑（发布者未知）”。若已从本仓库 [GitHub Releases](https://github.com/LectWolf/SidePocket/releases) 核对过发布页提供的 `SHA-256` 校验值无误，可点击 **“更多信息” → “仍要运行”** 继续安装；仓库已配置 SignPath 开源代码签名流水线以逐步消除该提示。

---

## 功能亮点

- **极速冷启动 & 进桌面即开机**：启动时优先加载轻量边缘感应胶囊并后台错峰预热抽屉与启动台，设置窗口按需懒加载；开机自启优先采用 Windows 任务计划程序当前用户登录触发器（无管理员弹窗），告别系统常规自启的 ~10 秒等待，进桌面瞬间待命。
- **贴边胶囊与零残影抽屉**：屏幕左/右边缘细长透明感应胶囊，支持拖拽调节上下停靠位置；全屏游戏、视频或演示时智能自动避让隐藏。
- **多空间分组管理**：支持创建多个独立空间标签页（如“工作区”、“设计素材”、“常用工具”），支持自由拖拽排序、双击/单击打开模式切换，以及专属“编辑模式”避免日常误触。
- **实时文件夹映射**：直接将本地文件夹映射为动态目录卡片，支持抽屉内原位浏览子目录、右侧一键返回上一级与点击标题图标折叠收纳，目录变更即时同步。
- **中心启动台（`Shift + Space`）**：自适应高频网格布局，全面支持 `↑↓←→` 与 `Tab + WASD` 键盘导航及自动跟随滚动；内置针对桌面文件名、目录映射的**精确匹配、分词匹配与拼写容错模糊搜索**，右上角一键按当前屏幕独立显示桌面或呼出侧栏。
- **多屏独立“显示桌面”**：针对多显示器环境精准识别屏幕范围，支持仅最小化或还原指定屏幕上的窗口，各显示器互不干扰。
- **可扩展 HTML 卡片插件**：支持通过标准化 `manifest.json` 编写轻量桌面扩展卡片（如倒计时、随手语音便签等），开箱提供示例插件模板。
- **本地安全备份与容错**：基于 SHA-256 校验与原子写入保护配置，内置滚动历史快照支持随时一键恢复。

---

## 界面预览

### 1. 中心快捷搜索与最近使用 (`Shift + Space`)
支持文件名、目录映射跨空间模糊容错检索，`↑↓←→` / `Tab + WASD` 选取直达，右上角提供独立显示桌面、展开侧栏与进入设置：

<div align="center">
  <img src="docs/images/launcher-preview.png" alt="SidePocket 中心快捷搜索真实界面预览" width="92%" />
</div>

### 2. 清晰简洁的偏好设置
涵盖常规、外观、停靠与避让、文件与备份及扩展卡片五大分组管理：

<div align="center">
  <img src="docs/images/settings-preview.png" alt="SidePocket 偏好设置真实界面预览" width="92%" />
</div>

### 3. 自制毛玻璃 Windows 安装程序
专为 SidePocket 打造的轻量化独立安装包，包含安装、覆盖升级与一键卸载体验：

<div align="center">
  <img src="docs/images/installer-preview.png" alt="SidePocket 自制毛玻璃安装器真实界面预览" width="84%" />
</div>

---

## 默认快捷键与手势

| 操作 | 默认交互 / 快捷键 | 说明 |
| :--- | :--- | :--- |
| 呼出 / 收起中心启动台 | `Shift + Space` | 全局生效，可在设置中自由修改 |
| 呼出侧边抽屉 | 鼠标移至屏幕侧边胶囊 | 支持自定义边缘停留延时与灵敏度 |
| 启动台网格选择 | `↑` `↓` `←` `→` 或 `Tab` + `W` `A` `S` `D` | 支持可视区域自动跟随滚动 |
| 打开选中项 | `Enter` 或 `双击` / `单击` | 默认双击打开卡片，可在设置中改为单击 |
| 调整边缘胶囊高度 | 按住胶囊上下边缘拖拽 | 实时保存停靠位置与跨屏边界 |

---

## 扩展卡片开发

SidePocket 允许在本地通过 HTML/CSS/JS 创建自己的微件卡片并挂载到侧边栏空间中，示例扩展位于 [`plugins-samples/`](plugins-samples)。详细接口规范、权限声明与沙箱通讯说明请查阅：

- [扩展卡片开发指南 (`docs/PLUGIN_GUIDE.md`)](docs/PLUGIN_GUIDE.md)
- [系统架构说明 (`docs/ARCHITECTURE.md`)](docs/ARCHITECTURE.md)

---

## 从源码构建

### 环境要求
- Windows 10 / 11 (x64)
- [Node.js](https://nodejs.org/) >= 20 & [pnpm](https://pnpm.io/) >= 10
- [Rust Toolchain](https://rustup.rs/) (MSVC target)
- WebView2 Runtime（Windows 11 默认内置）

### 构建步骤

```powershell
# 1. 克隆仓库并安装前端依赖
git clone https://github.com/LectWolf/SidePocket.git
cd SidePocket
pnpm install

# 2. 构建正式版主程序（产出位于 src-tauri/target/release/sidepocket.exe）
pnpm tauri build --no-bundle

# 3. 构建自制毛玻璃安装程序（将自动压缩打包最新 sidepocket.exe）
cargo build --release --manifest-path installer/src-tauri/Cargo.toml
# 安装器输出位于: installer/src-tauri/target/release/sidepocket-setup.exe
```

---

## 代码签名与隐私政策

Windows 正式构建版本的免费开源代码签名由 [SignPath.io](https://signpath.io/) 提供，代码签名证书由 [SignPath Foundation](https://signpath.org/) 颁发。相关签名范围、审批流程与隐私边界请参阅 [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)。

> Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/). See [Code Signing Policy](CODE_SIGNING_POLICY.md) for details.

---

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
