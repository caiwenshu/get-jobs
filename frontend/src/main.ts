import { createApp } from 'vue'
import { createPinia } from 'pinia'
import { createRouter, createWebHistory } from 'vue-router'
import { ConfigProvider, Drawer, Modal } from 'ant-design-vue'
import 'ant-design-vue/dist/reset.css'
import './style.css'
import './theme.css'
import App from './App.vue'
import { installValidation } from './validation'
const router = createRouter({
  history: createWebHistory(),
  routes: [{ path: '/:pathMatch(.*)*', component: { template: '<span />' } }],
})
const app = createApp(App).use(createPinia()).use(router)
for (const component of [ConfigProvider, Drawer, Modal]) app.use(component)
app.mount('#app')
installValidation(document.getElementById('app')!)
