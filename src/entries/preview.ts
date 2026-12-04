import { createApp } from 'vue'
import { createPinia } from 'pinia'
import PreviewApp from '@/windows/PreviewApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(PreviewApp)
app.use(createPinia())
app.mount('#app')
