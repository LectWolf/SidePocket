import { createApp } from 'vue'
import { createPinia } from 'pinia'
import LauncherApp from '@/windows/LauncherApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(LauncherApp)
app.use(createPinia())
app.mount('#app')
