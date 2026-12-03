import { createApp } from 'vue'
import { createPinia } from 'pinia'
import HandleApp from '@/windows/HandleApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(HandleApp)
app.use(createPinia())
app.mount('#app')
