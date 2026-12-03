import { createApp } from 'vue'
import { createPinia } from 'pinia'
import SettingsApp from '@/windows/SettingsApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(SettingsApp)
app.use(createPinia())
app.mount('#app')
