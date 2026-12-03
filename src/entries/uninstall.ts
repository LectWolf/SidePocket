import { createApp } from 'vue'
import { createPinia } from 'pinia'
import UninstallApp from '@/windows/UninstallApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(UninstallApp)
app.use(createPinia())
app.mount('#app')
