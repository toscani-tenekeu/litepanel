import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import App from './App.vue'
import { session, loadSession } from './api'
import { loadLanguage, t, tLines } from './i18n'
import './style.css'
import { thumb } from './theme'


const routes = [
  { path: '/login', component: () => import('./views/Login.vue'), meta: { public: true } },
  { path: '/setup/:token', component: () => import('./views/Setup.vue'), meta: { public: true } },
  { path: '/', component: () => import('./views/Dashboard.vue'), meta: { immersive: true } },
  { path: '/accounts', component: () => import('./views/Accounts.vue'), meta: { roles: ['admin', 'reseller'], immersive: true } },
  { path: '/accounts/:id', component: () => import('./views/AccountDetail.vue'), meta: { roles: ['admin', 'reseller'] } },
  { path: '/packages', component: () => import('./views/Packages.vue'), meta: { roles: ['admin', 'reseller'], immersive: true } },
  { path: '/domains', component: () => import('./views/Domains.vue'), meta: { immersive: true } },
  { path: '/domains/:name', component: () => import('./views/DomainDetail.vue') },
  { path: '/services', component: () => import('./views/Services.vue'), meta: { roles: ['admin'] } },
  { path: '/firewall', component: () => import('./views/Firewall.vue'), meta: { roles: ['admin'] } },
  { path: '/updates', component: () => import('./views/Updates.vue'), meta: { roles: ['admin'] } },
  { path: '/addons', component: () => import('./views/Addons.vue'), meta: { roles: ['admin'] } },
  { path: '/addons/:id', component: () => import('./views/AddonDetail.vue'), meta: { roles: ['admin'] } },
  { path: '/files', component: () => import('./views/Files.vue'), meta: { roles: ['user'] } },
  { path: '/p/:addon/:res', component: () => import('./views/AddonPage.vue'), meta: { roles: ['user', 'admin'] } },
  { path: '/tasks', component: () => import('./views/Tasks.vue'), meta: { roles: ['admin'] } },
  { path: '/settings', component: () => import('./views/Settings.vue'), meta: { roles: ['admin'] } },
  { path: '/audit', component: () => import('./views/Audit.vue') },
  { path: '/terminal', component: () => import('./views/Terminal.vue') },
  { path: '/security', component: () => import('./views/Security.vue') },
  { path: '/account', component: () => import('./views/Account.vue') },
  { path: '/branding', component: () => import('./views/Branding.vue') },
  { path: '/:rest(.*)', redirect: '/' },
]

const router = createRouter({ history: createWebHistory(), routes })

// The link that started a navigation shows a spinner while its page loads (a lazy page,
// its first data), so a click never looks ignored.
let navLink: HTMLAnchorElement | null = null
let navTimer = 0
document.addEventListener('click', (e) => {
  const a = (e.target as HTMLElement).closest?.('a[href^="/"]') as HTMLAnchorElement | null
  if (a && !a.target) navLink = a
}, true)
const navDone = () => { clearTimeout(navTimer); navLink?.classList.remove('nav-wait'); navLink = null }
router.beforeEach(() => {
  clearTimeout(navTimer)
  const el = navLink
  navTimer = window.setTimeout(() => el?.isConnected && el.classList.add('nav-wait'), 120)
})
router.afterEach(navDone)
router.onError(navDone)

router.beforeEach(async (to) => {
  if (!session.loaded) await loadSession()
  if (to.meta.public) return session.user && to.path === '/login' ? '/' : true
  if (!session.user) return '/login'
  const roles = to.meta.roles as string[] | undefined
  if (roles && !roles.includes(session.user.role)) return '/'
  return true
})

loadLanguage().finally(() => {
  const app = createApp(App)
  app.config.globalProperties.$t = t
  app.config.globalProperties.$tl = tLines
  app.directive('thumb', thumb)
  app.use(router).mount('#app')
})
