# SidePocket

轻量、高颜值、可扩展的 Windows 侧栏桌面收纳与快捷空间工具（基于 **Tauri 2 + Rust + Vue 3 + Tailwind CSS v4**）。

## 核心特性

- **无感贴边，一触即达**：边缘半透明悬浮胶囊 + 平滑避让任务栏的侧栏抽屉，无系统托盘占用，支持单实例唤醒与全局快捷键。
- **真实本地空间托管**：拖入文件直接归档到可控的本地 `Vault` 目录（`.exe` 自动创建快捷方式防破坏），支持外部目录实时映射与安全回收站删除。
- **四层防丢失存档**：原子写入、10 份滚动快照、启动 SHA-256 校验与异常恢复提示、手动导入导出。
- **100% 非原生精美 UI**：全自研视觉控件 + Windows DWM Acrylic 毛玻璃，完美适配系统亮/暗模式。
- **统一卡片插件架构**：内置分组空间、文件夹映射、最近使用卡片，并原生支持本地外部插件扩展。

详细架构与分阶段开发规划请见 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 开发命令

```bash
# 安装依赖
pnpm install

# 启动开发模式（Tauri + Vite）
pnpm tauri dev

# 前端类型检查与构建
pnpm typecheck
pnpm build

# 打包 Windows 安装包
pnpm tauri build
```
