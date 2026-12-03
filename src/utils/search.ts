import { pinyin } from 'pinyin-pro'

interface SearchIndex {
  lower: string
  words: string[]
  initials: string
  full: string
}

const indexCache = new Map<string, SearchIndex>()

// 轻量化常用桌面双语同义词组（零额外依赖、毫秒级检索，替代笨重语义模型）
const DESKTOP_SYNONYMS: string[][] = [
  ['浏览器', '网页', 'chrome', 'edge', 'firefox', 'brave', 'arc', 'browser'],
  ['终端', '命令行', '控制台', 'terminal', 'cmd', 'powershell', 'pwsh', 'wt', 'xterminal', 'gitbash'],
  ['编辑器', '代码', '开发', '编程', 'ide', 'code', 'vscode', 'cursor', 'idea', 'sublime', 'notepad'],
  ['文档', '笔记', '文字', 'document', 'doc', 'docx', 'pdf', 'md', 'markdown', 'txt', 'word', 'wps'],
  ['表格', '电子表格', 'excel', 'xls', 'xlsx', 'csv', 'sheet'],
  ['幻灯片', '演示', 'ppt', 'pptx', 'slides', 'keynote'],
  ['图片', '图像', '照片', '截图', 'photo', 'image', 'png', 'jpg', 'jpeg', 'webp', 'svg', 'gif'],
  ['压缩', '解压', '归档', 'zip', 'rar', '7z', 'tar', 'gz'],
  ['音乐', '音频', '歌曲', '播放器', 'music', 'audio', 'mp3', 'flac', 'wav', 'spotify', 'cloudmusic'],
  ['视频', '影视', '剪辑', 'video', 'mp4', 'mkv', 'mov', 'potplayer', 'vlc'],
  ['聊天', '通讯', '社交', '微信', 'wechat', 'qq', 'tim', 'telegram', 'discord', 'slack', 'feishu'],
  ['下载', 'downloads', 'download'],
  ['桌面', 'desktop', 'win+d', 'showdesktop'],
  ['设置', '配置', '偏好', 'settings', 'config', 'preferences'],
  ['数据库', 'database', 'sql', 'navicat', 'sqlite', 'mysql', 'redis', 'dbeaver'],
  ['工具', '传输', 'ftp', 'ssh', 'winscp', 'mobaxterm', 'putty'],
]

const synonymMap = new Map<string, string[]>()
for (const group of DESKTOP_SYNONYMS) {
  for (const term of group) {
    synonymMap.set(term, group)
  }
}

function getSearchIndex(text: string): SearchIndex {
  const cached = indexCache.get(text)
  if (cached) return cached

  const lower = text.toLowerCase()
  const words = lower
    .split(/[\s\-_./\\·()（）[\]【】]+/)
    .filter(Boolean)
  const syllables = pinyin(text, { toneType: 'none', type: 'array' })
  const initials = syllables.map((s) => s.charAt(0).toLowerCase()).join('')
  const full = syllables.join('').toLowerCase()

  const entry: SearchIndex = { lower, words, initials, full }
  if (indexCache.size > 1200) {
    indexCache.clear()
  }
  indexCache.set(text, entry)
  return entry
}

/** 有界 Damerau-Levenshtein 编辑距离（支持增删改与相邻字母错位，带早停剪枝） */
function boundedDamerauDistance(a: string, b: string, maxDist: number): number {
  const m = a.length
  const n = b.length
  if (Math.abs(m - n) > maxDist) return maxDist + 1
  if (a === b) return 0

  const dp: number[][] = Array.from({ length: m + 1 }, () => new Array<number>(n + 1).fill(0))
  for (let i = 0; i <= m; i++) dp[i][0] = i
  for (let j = 0; j <= n; j++) dp[0][j] = j

  for (let i = 1; i <= m; i++) {
    let rowMin = maxDist + 1
    const ai = a.charCodeAt(i - 1)
    for (let j = 1; j <= n; j++) {
      const bj = b.charCodeAt(j - 1)
      const cost = ai === bj ? 0 : 1
      let val = Math.min(dp[i - 1][j] + 1, dp[i][j - 1] + 1, dp[i - 1][j - 1] + cost)
      if (i > 1 && j > 1 && ai === b.charCodeAt(j - 2) && a.charCodeAt(i - 2) === bj) {
        val = Math.min(val, dp[i - 2][j - 2] + 1)
      }
      dp[i][j] = val
      if (val < rowMin) rowMin = val
    }
    if (rowMin > maxDist) return maxDist + 1
  }
  return dp[m][n]
}

/** 有序模糊子序列匹配，偏好连续命中与短间隔 */
function fuzzySubsequenceScore(haystack: string, needle: string): number {
  if (!needle || needle.length < 2 || needle.length > haystack.length) return 0
  let qi = 0
  let firstHit = -1
  let lastHit = -1
  let contiguousBonus = 0

  for (let hi = 0; hi < haystack.length && qi < needle.length; hi++) {
    if (haystack.charCodeAt(hi) === needle.charCodeAt(qi)) {
      if (firstHit === -1) firstHit = hi
      if (lastHit !== -1 && hi === lastHit + 1) contiguousBonus += 14
      if (hi === 0 || ' -_./\\'.includes(haystack[hi - 1])) contiguousBonus += 10
      lastHit = hi
      qi++
    }
  }

  if (qi < needle.length) return 0
  const span = Math.max(needle.length, lastHit - firstHit + 1)
  const density = Math.round((needle.length / span) * 100)
  return Math.min(560, 400 + density + Math.min(60, contiguousBonus))
}

function synonymMatchScore(idx: SearchIndex, token: string): number {
  const aliases = synonymMap.get(token)
  if (!aliases) return 0
  for (const alias of aliases) {
    if (alias === token) continue
    if (idx.lower.includes(alias) || idx.full.includes(alias)) {
      return 300
    }
  }
  return 0
}

function scoreToken(idx: SearchIndex, token: string): number {
  if (!token) return 0

  // 1. 完全精确匹配 / 词精确匹配
  if (idx.lower === token || idx.full === token) return 1000
  if (idx.words.includes(token)) return 920

  // 2. 前缀匹配
  if (idx.lower.startsWith(token)) return 860
  if (idx.words.some((w) => w.startsWith(token))) return 820
  if (idx.full.startsWith(token)) return 800
  if (idx.initials.startsWith(token)) return 780

  // 3. 子串 / 全拼 / 首字母包含
  if (idx.lower.includes(token)) return 720
  if (idx.full.includes(token)) return 640
  if (idx.initials.includes(token)) return 620

  // 4. 有序模糊子序列（跳过部分字符也能搜到，如 "vscd" -> "VS Code"）
  const seqScore = Math.max(
    fuzzySubsequenceScore(idx.lower, token),
    fuzzySubsequenceScore(idx.full, token),
  )
  if (seqScore > 0) return seqScore

  // 5. 轻量有界编辑距离容错（仅对长度 >= 3 的词做容错拼写，如 "vscdoe" -> "vscode"）
  if (token.length >= 3 && token.length <= 24) {
    const maxDist = token.length >= 6 ? 2 : 1
    let bestEdit = 0
    for (const w of idx.words) {
      if (w.length < 3 || w.length > 32) continue
      const d = boundedDamerauDistance(token, w, maxDist)
      if (d <= maxDist) {
        bestEdit = Math.max(bestEdit, d === 1 ? 410 : 340)
      }
    }
    if (bestEdit === 0 && idx.full.length >= 3 && idx.full.length <= 28) {
      const d = boundedDamerauDistance(token, idx.full, maxDist)
      if (d <= maxDist) {
        bestEdit = d === 1 ? 370 : 310
      }
    }
    if (bestEdit > 0) return bestEdit
  }

  // 6. 轻量化中英同义词别名（如搜"浏览器"匹配 Edge/Chrome）
  return synonymMatchScore(idx, token)
}

/** 多维度容错打分：返回 0 表示不匹配，数值越高相关度越强 */
export function scoreSearchMatch(
  primaryText: string,
  query: string,
  secondaryText?: string,
): number {
  const q = query.trim().toLowerCase()
  if (!q) return 1

  const primaryIdx = getSearchIndex(primaryText)
  const secondaryIdx = secondaryText ? getSearchIndex(secondaryText) : null

  const tokens = q.split(/\s+/).filter(Boolean)
  if (tokens.length === 1) {
    const t = tokens[0]
    const pScore = scoreToken(primaryIdx, t)
    const sScore = secondaryIdx ? Math.round(scoreToken(secondaryIdx, t) * 0.65) : 0
    return Math.max(pScore, sScore)
  }

  let total = 0
  for (const t of tokens) {
    const pScore = scoreToken(primaryIdx, t)
    const sScore = secondaryIdx ? Math.round(scoreToken(secondaryIdx, t) * 0.65) : 0
    const best = Math.max(pScore, sScore)
    if (best === 0) return 0
    total += best
  }
  return Math.round(total / tokens.length) + 40
}

export function matchPinyin(text: string, query: string): boolean {
  return scoreSearchMatch(text, query) > 0
}
