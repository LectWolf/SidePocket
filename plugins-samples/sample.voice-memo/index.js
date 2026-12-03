const STORAGE_KEY = 'memos'

function formatDuration(sec) {
  const s = Math.max(0, Math.round(sec || 0))
  const m = Math.floor(s / 60)
  const r = s % 60
  return `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`
}

function formatClock(ms) {
  const d = new Date(ms)
  return `${String(d.getMonth() + 1).padStart(2, '0')}/${String(d.getDate()).padStart(2, '0')} ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

function blobToBase64(blob) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onloadend = () => {
      const res = String(reader.result || '')
      const comma = res.indexOf(',')
      resolve(comma >= 0 ? res.slice(comma + 1) : res)
    }
    reader.onerror = () => reject(reader.error || new Error('读取录音数据失败'))
    reader.readAsDataURL(blob)
  })
}

function base64ToBlob(b64, mimeType) {
  const raw = atob(b64)
  const bytes = new Uint8Array(raw.length)
  for (let i = 0; i < raw.length; i++) {
    bytes[i] = raw.charCodeAt(i)
  }
  return new Blob([bytes], { type: mimeType })
}

export default {
  async mount(container, sdk) {
    let memos = []
    let recording = false
    let recordStartMs = 0
    let recordSec = 0
    let recordTimer = null
    let mediaRecorder = null
    let mediaStream = null
    let chunks = []

    let playingId = null
    let currentAudio = null
    let currentAudioUrl = null

    let armedDeleteId = null
    let armTimer = null
    let disposed = false

    const loaded = await sdk.storage.get(STORAGE_KEY)
    if (Array.isArray(loaded)) {
      memos = loaded
    }
    if (disposed) return

    async function persist() {
      await sdk.storage.set(STORAGE_KEY, memos)
    }

    function stopAudioPlayback() {
      if (currentAudio) {
        currentAudio.pause()
        currentAudio.src = ''
        currentAudio = null
      }
      if (currentAudioUrl) {
        URL.revokeObjectURL(currentAudioUrl)
        currentAudioUrl = null
      }
      playingId = null
    }

    async function startRecording() {
      if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
        sdk.toast.show('当前环境不支持麦克风录音', 'danger')
        return
      }
      try {
        stopAudioPlayback()
        mediaStream = await navigator.mediaDevices.getUserMedia({ audio: true })
        chunks = []
        const mime = MediaRecorder.isTypeSupported('audio/webm;codecs=opus')
          ? 'audio/webm;codecs=opus'
          : 'audio/webm'
        mediaRecorder = new MediaRecorder(mediaStream, { mimeType: mime })
        mediaRecorder.ondataavailable = (ev) => {
          if (ev.data && ev.data.size > 0) chunks.push(ev.data)
        }
        mediaRecorder.onstop = async () => {
          const durationSec = Math.max(1, Math.round((Date.now() - recordStartMs) / 1000))
          const blob = new Blob(chunks, { type: mime })
          const fileName = `memo-${Date.now()}.webm`
          try {
            const b64 = await blobToBase64(blob)
            await sdk.vault.writeBase64(fileName, b64)
            const entry = {
              id: `vm-${Date.now()}`,
              title: `语音备忘 ${memos.length + 1}`,
              fileName,
              mimeType: mime,
              durationSec,
              createdAtMs: Date.now(),
            }
            memos = [entry, ...memos]
            await persist()
            sdk.toast.show('语音备忘已保存到托管空间', 'success')
          } catch (err) {
            sdk.toast.show(`保存录音失败: ${String(err)}`, 'danger')
          } finally {
            if (!disposed) render()
          }
        }
        mediaRecorder.start()
        recording = true
        recordStartMs = Date.now()
        recordSec = 0
        clearInterval(recordTimer)
        recordTimer = setInterval(() => {
          recordSec = Math.floor((Date.now() - recordStartMs) / 1000)
          const timerEl = container.querySelector('.sp-vm-timer')
          if (timerEl) timerEl.textContent = formatDuration(recordSec)
        }, 500)
        render()
      } catch (err) {
        sdk.toast.show(`无法开启麦克风：${String(err)}`, 'danger')
      }
    }

    function stopRecording() {
      recording = false
      clearInterval(recordTimer)
      if (mediaRecorder && mediaRecorder.state !== 'inactive') {
        mediaRecorder.stop()
      }
      if (mediaStream) {
        mediaStream.getTracks().forEach((t) => t.stop())
        mediaStream = null
      }
      render()
    }

    async function togglePlay(memo) {
      if (playingId === memo.id) {
        stopAudioPlayback()
        render()
        return
      }
      stopAudioPlayback()
      try {
        const b64 = await sdk.vault.readBase64(memo.fileName)
        const blob = base64ToBlob(b64, memo.mimeType || 'audio/webm')
        currentAudioUrl = URL.createObjectURL(blob)
        currentAudio = new Audio(currentAudioUrl)
        playingId = memo.id
        currentAudio.onended = () => {
          stopAudioPlayback()
          if (!disposed) render()
        }
        currentAudio.onerror = () => {
          stopAudioPlayback()
          sdk.toast.show('音频播放失败', 'danger')
          if (!disposed) render()
        }
        await currentAudio.play()
        render()
      } catch (err) {
        stopAudioPlayback()
        sdk.toast.show(`读取音频失败: ${String(err)}`, 'danger')
        render()
      }
    }

    async function removeMemo(memo) {
      if (armedDeleteId !== memo.id) {
        armedDeleteId = memo.id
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
      if (playingId === memo.id) stopAudioPlayback()
      try {
        await sdk.vault.delete(memo.fileName)
      } catch {
        // 文件若已不存在则继续清理记录
      }
      memos = memos.filter((m) => m.id !== memo.id)
      await persist()
      render()
      sdk.toast.show('已移除语音备忘', 'danger')
    }

    function render() {
      if (disposed) return
      container.innerHTML = ''

      const root = document.createElement('div')
      root.className = 'sp-vm-root'

      const recBar = document.createElement('div')
      recBar.className = 'sp-vm-rec-bar'

      const recBtn = document.createElement('button')
      recBtn.type = 'button'
      recBtn.className = `sp-vm-rec-btn ${recording ? 'is-recording' : ''}`
      const dot = document.createElement('span')
      dot.className = 'sp-vm-dot'
      const lbl = document.createElement('span')
      lbl.textContent = recording ? '停止录音' : '开始录音'
      recBtn.appendChild(dot)
      recBtn.appendChild(lbl)
      recBtn.addEventListener('click', () => {
        if (recording) stopRecording()
        else void startRecording()
      })
      recBar.appendChild(recBtn)

      const timer = document.createElement('span')
      timer.className = 'sp-vm-timer'
      timer.textContent = recording ? formatDuration(recordSec) : `共 ${memos.length} 条`
      recBar.appendChild(timer)
      root.appendChild(recBar)

      if (memos.length === 0) {
        const empty = document.createElement('div')
        empty.className = 'sp-vm-empty'
        empty.textContent = '点击「开始录音」记录语音备忘（自动存至托管空间）'
        root.appendChild(empty)
      } else {
        const list = document.createElement('div')
        list.className = 'sp-vm-list'
        memos.forEach((memo) => {
          const item = document.createElement('div')
          item.className = 'sp-vm-item'

          const playBtn = document.createElement('button')
          playBtn.type = 'button'
          playBtn.className = 'sp-vm-play-btn'
          playBtn.setAttribute('aria-label', playingId === memo.id ? '暂停播放' : '播放录音')
          playBtn.textContent = playingId === memo.id ? '❚❚' : '▶'
          playBtn.addEventListener('click', () => {
            void togglePlay(memo)
          })
          item.appendChild(playBtn)

          const info = document.createElement('div')
          info.className = 'sp-vm-info'
          const name = document.createElement('div')
          name.className = 'sp-vm-name'
          name.textContent = memo.title
          const meta = document.createElement('div')
          meta.className = 'sp-vm-meta'
          meta.textContent = `${formatDuration(memo.durationSec)} · ${formatClock(memo.createdAtMs)}`
          info.appendChild(name)
          info.appendChild(meta)
          item.appendChild(info)

          const delBtn = document.createElement('button')
          delBtn.type = 'button'
          const armed = armedDeleteId === memo.id
          delBtn.className = `sp-vm-del-btn ${armed ? 'is-armed' : ''}`
          delBtn.textContent = armed ? '确认' : '删除'
          delBtn.addEventListener('click', () => {
            void removeMemo(memo)
          })
          item.appendChild(delBtn)

          list.appendChild(item)
        })
        root.appendChild(list)
      }

      container.appendChild(root)
    }

    render()

    this._cleanup = () => {
      disposed = true
      clearInterval(recordTimer)
      clearTimeout(armTimer)
      if (mediaStream) {
        mediaStream.getTracks().forEach((t) => t.stop())
      }
      stopAudioPlayback()
    }
  },
  unmount() {
    if (typeof this._cleanup === 'function') {
      this._cleanup()
    }
  },
}
