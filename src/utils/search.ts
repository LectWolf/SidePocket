import { pinyin } from 'pinyin-pro'

interface PinyinIndex {
  lower: string
  initials: string
  full: string
}

const indexCache = new Map<string, PinyinIndex>()

function getPinyinIndex(text: string): PinyinIndex {
  const cached = indexCache.get(text)
  if (cached) return cached

  const lower = text.toLowerCase()
  const syllables = pinyin(text, { toneType: 'none', type: 'array' })
  const initials = syllables
    .map((s) => s.charAt(0).toLowerCase())
    .join('')
  const full = syllables.join('').toLowerCase()

  const entry = { lower, initials, full }
  if (indexCache.size > 1200) {
    indexCache.clear()
  }
  indexCache.set(text, entry)
  return entry
}

export function matchPinyin(text: string, query: string): boolean {
  const q = query.trim().toLowerCase()
  if (!q) return true
  const idx = getPinyinIndex(text)
  return (
    idx.lower.includes(q) ||
    idx.initials.includes(q) ||
    idx.full.includes(q)
  )
}
