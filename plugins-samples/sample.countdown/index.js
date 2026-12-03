const STORAGE_KEY = 'items'

function pad2(n) {
  return String(Math.max(0, Math.floor(n))).padStart(2, '0')
}

function formatRemaining(targetMs, nowMs) {
  const diff = targetMs - nowMs
  if (diff <= 0) {
    return { text: '已到期 · 00:00', done: true }
  }
  const totalSec = Math.ceil(diff / 1000)
  const days = Math.floor(totalSec / 86400)
  const hours = Math.floor((totalSec % 86400) / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  if (days > 0) {
    return { text: `${days}天 ${pad2(hours)}:${pad2(mins)}:${pad2(secs)}`, done: false }
  }
  if (hours > 0) {
    return { text: `${pad2(hours)}:${pad2(mins)}:${pad2(secs)}`, done: false }
  }
  return { text: `${pad2(mins)}:${pad2(secs)}`, done: false }
}

export default {
  async mount(container, sdk) {
    let items = []
    let showForm = false
    let draftTitle = ''
    let draftAmount = '25'
    let draftUnit = 'min'
    let armedDeleteId = null
    let armTimer = null
    let tickTimer = null
    let disposed = false

    const loaded = await sdk.storage.get(STORAGE_KEY)
    if (Array.isArray(loaded)) {
      items = loaded
    }
    if (disposed) return

    async function persist() {
      await sdk.storage.set(STORAGE_KEY, items)
    }

    async function addCountdown(title, durationMs) {
      const cleanTitle = (title || '').trim() || '专注倒计时'
      const nextItem = {
        id: `cd-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        title: cleanTitle,
        durationMs,
        targetAt: Date.now() + durationMs,
        createdAt: Date.now(),
      }
      items = [nextItem, ...items]
      await persist()
      render()
      sdk.toast.show(`已开始「${cleanTitle}」`, 'success')
    }

    async function resetCountdown(id) {
      items = items.map((it) =>
        it.id === id ? { ...it, targetAt: Date.now() + (it.durationMs || 1500000) } : it,
      )
      await persist()
      render()
      sdk.toast.show('已重新计时')
    }

    async function removeCountdown(id) {
      if (armedDeleteId !== id) {
        armedDeleteId = id
        clearTimeout(armTimer)
        armTimer = setTimeout(() => {
          armedDeleteId = null
          render()
        }, 3000)
        render()
        return
      }
      clearTimeout(armTimer)
      armedDeleteId = null
      items = items.filter((it) => it.id !== id)
      await persist()
      render()
      sdk.toast.show('已移除倒计时', 'danger')
    }

    function updateTicksOnly() {
      const now = Date.now()
      const els = container.querySelectorAll('[data-cd-id]')
      els.forEach((el) => {
        const id = el.getAttribute('data-cd-id')
        const item = items.find((i) => i.id === id)
        if (!item) return
        const { text, done } = formatRemaining(item.targetAt, now)
        const timeEl = el.querySelector('.sp-cd-time')
        if (timeEl) timeEl.textContent = text
        el.classList.toggle('is-done', done)
      })
    }

    function render() {
      if (disposed) return
      container.innerHTML = ''

      const root = document.createElement('div')
      root.className = 'sp-cd-root'

      const toolbar = document.createElement('div')
      toolbar.className = 'sp-cd-toolbar'

      const presets = [
        { label: '+5 分钟', title: '小憩 5 分钟', ms: 5 * 60 * 1000 },
        { label: '+25 分钟番茄', title: '番茄专注', ms: 25 * 60 * 1000 },
        { label: '+1 小时', title: '1 小时冲刺', ms: 60 * 60 * 1000 },
      ]
      presets.forEach((p) => {
        const btn = document.createElement('button')
        btn.type = 'button'
        btn.className = 'sp-cd-pill'
        btn.textContent = p.label
        btn.addEventListener('click', () => {
          void addCountdown(p.title, p.ms)
        })
        toolbar.appendChild(btn)
      })

      const customToggle = document.createElement('button')
      customToggle.type = 'button'
      customToggle.className = `sp-cd-pill ${showForm ? 'is-primary' : ''}`
      customToggle.textContent = showForm ? '收起' : '+ 自定义'
      customToggle.addEventListener('click', () => {
        showForm = !showForm
        render()
      })
      toolbar.appendChild(customToggle)
      root.appendChild(toolbar)

      if (showForm) {
        const form = document.createElement('div')
        form.className = 'sp-cd-form'

        const titleInput = document.createElement('input')
        titleInput.type = 'text'
        titleInput.className = 'sp-cd-input'
        titleInput.placeholder = '输入事项名称，如：版本发布、休息一下...'
        titleInput.value = draftTitle
        titleInput.addEventListener('input', (e) => {
          draftTitle = e.target.value
        })
        form.appendChild(titleInput)

        const row = document.createElement('div')
        row.className = 'sp-cd-form-row'

        const numInput = document.createElement('input')
        numInput.type = 'number'
        numInput.min = '1'
        numInput.max = '9999'
        numInput.className = 'sp-cd-input sp-cd-num'
        numInput.value = draftAmount
        numInput.addEventListener('input', (e) => {
          draftAmount = e.target.value
        })
        row.appendChild(numInput)

        const unitGroup = document.createElement('div')
        unitGroup.className = 'sp-cd-unit-group'
        ;[
          { id: 'min', label: '分' },
          { id: 'hour', label: '时' },
          { id: 'day', label: '天' },
        ].forEach((u) => {
          const uBtn = document.createElement('button')
          uBtn.type = 'button'
          uBtn.className = `sp-cd-unit-btn ${draftUnit === u.id ? 'is-active' : ''}`
          uBtn.textContent = u.label
          uBtn.addEventListener('click', () => {
            draftUnit = u.id
            render()
          })
          unitGroup.appendChild(uBtn)
        })
        row.appendChild(unitGroup)

        const submitBtn = document.createElement('button')
        submitBtn.type = 'button'
        submitBtn.className = 'sp-cd-pill is-primary'
        submitBtn.style.marginLeft = 'auto'
        submitBtn.textContent = '开始'
        submitBtn.addEventListener('click', () => {
          const n = Math.max(1, Number(draftAmount) || 1)
          const mult =
            draftUnit === 'day'
              ? 86400 * 1000
              : draftUnit === 'hour'
                ? 3600 * 1000
                : 60 * 1000
          showForm = false
          const t = draftTitle
          draftTitle = ''
          void addCountdown(t, n * mult)
        })
        row.appendChild(submitBtn)

        form.appendChild(row)
        root.appendChild(form)
      }

      if (items.length === 0) {
        const empty = document.createElement('div')
        empty.className = 'sp-cd-empty'
        empty.textContent = '点击上方快捷时长或「+ 自定义」添加倒计时'
        root.appendChild(empty)
      } else {
        const list = document.createElement('div')
        list.className = 'sp-cd-list'
        const now = Date.now()
        items.forEach((item) => {
          const { text, done } = formatRemaining(item.targetAt, now)
          const row = document.createElement('div')
          row.className = `sp-cd-item ${done ? 'is-done' : ''}`
          row.setAttribute('data-cd-id', item.id)

          const left = document.createElement('div')
          left.className = 'sp-cd-item-left'
          const title = document.createElement('div')
          title.className = 'sp-cd-title'
          title.textContent = item.title
          const time = document.createElement('div')
          time.className = 'sp-cd-time'
          time.textContent = text
          left.appendChild(title)
          left.appendChild(time)
          row.appendChild(left)

          const actions = document.createElement('div')
          actions.className = 'sp-cd-actions'

          const resetBtn = document.createElement('button')
          resetBtn.type = 'button'
          resetBtn.className = 'sp-cd-act-btn'
          resetBtn.textContent = '重置'
          resetBtn.addEventListener('click', () => {
            void resetCountdown(item.id)
          })
          actions.appendChild(resetBtn)

          const delBtn = document.createElement('button')
          delBtn.type = 'button'
          const isArmed = armedDeleteId === item.id
          delBtn.className = `sp-cd-act-btn ${isArmed ? 'is-danger-arm' : ''}`
          delBtn.textContent = isArmed ? '确认' : '移除'
          delBtn.addEventListener('click', () => {
            void removeCountdown(item.id)
          })
          actions.appendChild(delBtn)

          row.appendChild(actions)
          list.appendChild(row)
        })
        root.appendChild(list)
      }

      container.appendChild(root)
    }

    render()
    tickTimer = setInterval(updateTicksOnly, 1000)

    this._cleanup = () => {
      disposed = true
      clearInterval(tickTimer)
      clearTimeout(armTimer)
    }
  },
  unmount() {
    if (typeof this._cleanup === 'function') {
      this._cleanup()
    }
  },
}
