# SidePocket 插件开发指南

SidePocket 内置统一卡片插件引擎，所有外部插件均运行在独立的 **Shadow DOM** 样式沙箱与 **Error Boundary** 异常边界内，并通过权限受控的 `CardSDK` 与宿主及本地系统通信。导入扩展时，宿主会展示完整权限清单并在含网络/磁盘/命令权限时发出安全提示。

## 1. 目录结构

将插件文件夹放入插件目录（可在 **设置 → 扩展卡片 → 打开目录** 查看）：

```text
my.awesome-plugin/
├── manifest.json   # 必填：插件清单与权限声明
├── index.js        # 必填：框架无关的 ES Module 入口
└── style.css       # 可选：Shadow DOM 局部样式表
```

> 插件文件夹名称必须与 `manifest.json` 中的 `id` 完全一致，且仅允许包含 ASCII 字母、数字、`.`、`-`、`_`。

---

## 2. `manifest.json` 规范

```json
{
  "id": "example.hello",
  "name": "示例卡片",
  "version": "1.0.0",
  "author": "YourName",
  "description": "一句话描述插件用途",
  "icon": "server",
  "entry": "index.js",
  "style": "style.css",
  "permissions": ["storage", "net", "toast"]
}
```

### 权限白名单 (`permissions`)

| 权限键 | 中文名称 | 能力说明 |
| :--- | :--- | :--- |
| `storage` | 扩展存储 | 按卡片隔离的原子 KV JSON 存储 |
| `vault` | 收纳空间 | 在当前空间 `_plugins/<pluginId>/` 安全托管媒体与文件，支持 `spvault://` 流式访问 |
| `clipboard` | 剪贴板 | 读写系统剪贴板文本、富文本 (`CF_HTML`)、图片与文件列表 |
| `drag` | 拖拽交互 | 接收外部富媒体/文件拖入，并发起系统 OLE 拖出 |
| `toast` | 消息提示 | 显示宿主通知气泡与可撤回操作按钮 |
| `notify` | 系统通知 | 发送自绘悬浮通知或降级 Windows 系统通知（支持富文本、图片、进度条与交互按钮） |
| `net` | 网络访问 | 原生 Win32 DNS（`SRV`/`A`/`AAAA`/`TXT`）、原始 TCP 会话、UDP 收发与 HTTP 请求 |
| `fs` | 磁盘读写 | 读取或写入指定文本文件、读取目录条目与存在性检测 |
| `shell` | 执行命令 | 以无窗口方式启动命令行工具或使用系统默认方式打开目标 |

---

## 3. 通用扩展 `CardSDK` 接口

宿主会在 `mount(container, sdk)` 时注入当前卡片实例专属的 `sdk`：

### 卡片状态与通用菜单/弹窗
- `sdk.cardId` / `sdk.pluginId`
- `sdk.getTheme()` / `sdk.onThemeChange(cb)`
- `sdk.isVisible()` / `sdk.onVisibilityChange(cb)` — 侧栏收起或卡片折叠时为 `false`，用于暂停后台轮询与动画
- `sdk.getConfig()` / `sdk.onConfigChange(cb)` / `sdk.updateConfig(patch)`
- `sdk.onCardAction(cb)` — 接收卡片右键菜单触发的动作 ID
- `sdk.contextMenu.setItems(items)` — 动态声明卡片标题栏/右键菜单扩展项（支持 `icon`、`header`、`divider`、`checked`、`danger`、`confirmLabel`）
- `sdk.contextMenu.open(x, y, items, onSelect)` — 在卡片内部任意条目上弹出宿主原生右键菜单
- `sdk.ui.openForm({ title, description?, submitLabel?, fields })` — 调起宿主通用表单弹窗，返回 `Record<string, string> | null`
- `await sdk.ui.openPreview({ kind, title, subtitle?, mediaUrl?, text?, html?, filePath?, mime? })` — 打开宿主独立高清全屏预览窗口查看图片、动图、视频、音频或文本/富文本（支持缩放、旋转、全屏及纯自绘媒体播放控制）

### 全局快捷搜索 (`Shift+Space`) 与系统级通知 (`notify`)
- `sdk.search.setItems(items)` — 向 `Shift+Space` 启动器注册可搜索条目（支持 `id`、`title`、`subtitle`、`tag`、`keywords`、`icon`、`iconUrl`）
- `sdk.search.onExecute(cb)` — 接收用户在启动器中点击或回车触发的条目 ID（例如执行复制、跳转或运行指令）
- `await sdk.notify.send(payload)` — 发送系统级消息提示（需声明 `notify` 权限；支持 `id` 去重/更新、`title`、`subtitle`、`body`、`tone`、`iconUrl`、`imageUrl`、`badges`、`fields`、`progress`、`richHtml`、`actions`、`durationMs`、`sound`），根据用户设置自动使用自绘无焦点浮窗或降级为 Windows 原生通知
- `await sdk.notify.dismiss(id)` / `sdk.notify.onAction(cb)` — 主动关闭通知或监听交互按钮点击

### 网络 (`net`)、命令 (`shell`) 与文件系统 (`fs`)
- `await sdk.net.resolveDns(name, 'SRV' | 'A' | 'AAAA' | 'TXT')`
- `await sdk.net.tcpConnect(host, port, timeoutMs?)` / `tcpWrite(connId, data)` / `tcpRead(connId, maxBytes?, timeoutMs?)` / `tcpClose(connId)`
- `await sdk.net.udpExchange(host, port, data, timeoutMs?, maxBytes?)`
- `await sdk.net.httpRequest({ url, method?, headers?, body?, timeoutMs? })`
- `await sdk.shell.exec(program, args?, { cwd?, env?, timeoutMs? })` / `sdk.shell.open(target)`
- `await sdk.fs.readText(path)` / `writeText(path, content)` / `readDir(path)` / `exists(path)`

---

## 4. 主题自适应 CSS 变量

Shadow DOM 内部可直接继承宿主 `:root` CSS 变量，无需额外适配即可完美跟随浅色 / 深色模式：

- 文本：`--sp-text-primary`、`--sp-text-secondary`、`--sp-text-muted`
- 表面：`--sp-surface-subtle`、`--sp-surface-subtle-hover`、`--sp-surface-elevated`
- 边框：`--sp-card-border`、`--sp-input-border`
- 强调与状态：`--sp-accent`、`--sp-accent-soft`、`--sp-accent-text`、`--sp-success`、`--sp-danger`、`--sp-danger-soft`

## 5. ZIP 导入与打包规范

SidePocket 支持直接从 `.zip` 压缩包或文件夹导入扩展，也支持在 **设置 → 扩展卡片** 或 **侧栏插件卡片右键菜单** 中导出 `.zip` 插件包。打包时，`manifest.json` 可直接位于 ZIP 根目录，或位于唯一的一级子目录中（如 `example.hello/manifest.json`）。

完整示例可参考仓库内的 [sample.stash](../plugins-samples/sample.stash/index.js)。
