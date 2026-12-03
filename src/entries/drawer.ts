import { createApp } from 'vue'
import { createPinia } from 'pinia'
import DrawerApp from '@/windows/DrawerApp.vue'
import { bootstrapNonNativeWindow } from '@/utils/bootstrap'
import '@/styles/base.css'

bootstrapNonNativeWindow()

const app = createApp(DrawerApp)
app.use(createPinia())
app.mount('#app')
