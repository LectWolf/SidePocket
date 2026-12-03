# SidePocket

轻量、高颜值、可扩展的 Windows 侧栏桌面收纳与快捷空间工具（基于 **Tauri 2 + Rust + Vue 3 + Tailwind CSS v4**）。

## 核心特性

- **无感贴边，一触即达**：边缘半透明悬浮胶囊（图标区悬停/点击展开，底部六点手柄支持抓取拖动上下调位）+ 自动避让任务栏的侧栏抽屉；无系统托盘常驻，支持单实例唤醒。
- **居中快捷搜索启动器**：默认 `Ctrl+Space`（支持自定义全局热键）唤出居中 Spotlight 风格搜索面板，展示最近使用记录并实时检索所有空间与托管文件（支持中文拼音首字母与全拼模糊匹配）。
- **真实本地空间与目录映射**：
  - 支持多空间标签页（新建、重命名、原地二次确认删除与撤回）。
  - 拖入桌面文件/程序自动归档至可控的本地 `Vault` 目录（从程序安装目录拖入 `.exe` 自动创建 `.lnk` 快捷方式保护原程序），长按卡片标题或内部文件可直观拖拽排序。
  - 支持外部文件夹实时映射（`notify` 监听）、最近使用列表与网格视图切换、以及安全移入系统回收站（支持撤回还原）。
- **四层防丢失存档**：原子写入、10 份滚动快照、启动 SHA-256 校验与异常恢复弹窗、手动 `.spbackup.json` 导入导出。
- **100% 非原生精美 UI**：全自研视觉组件与自定义菜单/提示（无原生 `<select>`、系统弹窗及原生滚动条），结合 Windows 11 DWM Acrylic 毛玻璃自适应系统浅/深色模式。
- **统一外部插件引擎**：内置「倒计时」「语音备忘」两款外部样例插件，支持 Shadow DOM 样式隔离、权限声明校验与设置页一键导入/启停/卸载；详见 [插件开发指南](./docs/PLUGIN_GUIDE.md)。

详细架构与路线图见 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 开发与打包命令

```bash
# 安装前端依赖
pnpm install

# 启动开发模式（Tauri + Vite）
pnpm tauri dev

# 前端类型检查与生产构建
pnpm typecheck
pnpm build

# 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 打包 Windows NSIS 安装包
pnpm tauri build --bundles nsis
```
