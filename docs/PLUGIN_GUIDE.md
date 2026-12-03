# SidePocket 插件开发指南

SidePocket 内置统一卡片插件引擎，所有外部插件均运行在独立的 **Shadow DOM** 样式沙箱与 **Error Boundary** 异常边界内，并通过权限受控的 `CardSDK` 与宿主及本地磁盘通信。

## 1. 目录结构

将插件文件夹放入插件目录（可在 **设置 → 插件管理 → 打开插件目录** 查看）：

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
  "icon": "timer",
  "entry": "index.js",
  "style": "style.css",
  "permissions": ["storage", "toast"]
}
```

### 字段说明

| 字段 | 说明 |
| :--- | :--- |
| `id` | 唯一插件标识（需与目录名一致，如 `author.plugin-name`） |
| `name` | 在「添加卡片」和「插件管理」中显示的名称 |
| `version` | 语义化版本号 |
| `icon` | 内置图标键：`"timer"`、`"mic"` 或默认 `"puzzle"` |
| `entry` | 相对入口脚本路径（拒绝 `..` 路径穿越或绝对路径） |
| `style` | 可选，相对 CSS 文件路径 |
| `permissions` | 权限白名单数组：`"storage"`、`"vault"`、`"toast"` |

---

## 3. ES Module 生命周期 (`index.js`)

插件需默认导出包含 `mount` 与可选 `unmount` 方法的对象：

```javascript
export default {
  async mount(container, sdk) {
    const saved = (await sdk.storage.get('note')) || ''
    container.innerHTML = `<div class="box">${saved}</div>`
  },
  unmount() {
    // 清理定时器、媒体流或事件监听
  },
}
```

---

## 4. `CardSDK` 接口参考

宿主会在 `mount(container, sdk)` 时注入当前卡片实例专属的 `sdk`：

### 卡片信息与主题
- `sdk.cardId: string` — 当前卡片实例唯一 ID（用于同一插件多开时的数据隔离）
- `sdk.pluginId: string` — 插件 ID
- `sdk.getTheme(): 'dark' | 'light'` — 获取当前生效主题
- `sdk.onThemeChange(cb): () => void` — 订阅主题切换，返回取消订阅函数

### `sdk.storage`（需声明 `"storage"` 权限）
数据按 `cardId` 隔离并经 Rust 后端原子写入 `plugin_data/<pluginId>.json`：
- `await sdk.storage.get<T>(key)`
- `await sdk.storage.set(key, value)`
- `await sdk.storage.delete(key)`

### `sdk.vault`（需声明 `"vault"` 权限）
向当前托管空间的 `_plugins/<pluginId>/` 目录安全读写二进制文件（自动校验单段文件名）：
- `await sdk.vault.writeBase64(fileName, base64Data): Promise<string>`
- `await sdk.vault.readBase64(fileName): Promise<string>`
- `await sdk.vault.delete(fileName): Promise<void>`

### `sdk.toast`（需声明 `"toast"` 权限）
- `sdk.toast.show(message, tone?)` — `tone` 可选 `'info' | 'success' | 'warning' | 'danger'`

---

## 5. 主题自适应 CSS 变量

Shadow DOM 内部可直接继承宿主 `:root` CSS 变量，无需额外适配即可完美跟随浅色 / 深色模式：

- 文本：`--sp-text-primary`、`--sp-text-secondary`、`--sp-text-muted`
- 表面：`--sp-surface-subtle`、`--sp-surface-subtle-hover`、`--sp-surface-elevated`
- 边框：`--sp-card-border`、`--sp-input-border`
- 强调与状态：`--sp-accent`、`--sp-accent-soft`、`--sp-accent-text`、`--sp-success`、`--sp-danger`、`--sp-danger-soft`

完整源码可参考仓库内的 [sample.countdown](../plugins-samples/sample.countdown/index.js) 与 [sample.voice-memo](../plugins-samples/sample.voice-memo/index.js)。
