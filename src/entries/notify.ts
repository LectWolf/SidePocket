import { createApp } from 'vue'
import { createPinia } from 'pinia'
import NotifyApp from '@/windows/NotifyApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(NotifyApp)
app.use(createPinia())
app.mount('#app')
