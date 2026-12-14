import { render } from 'solid-js/web'
import { Navigate, Router, type RouteDefinition } from '@solidjs/router'
import { lazy } from 'solid-js'
import App from './App'
import { session, loadSession } from './api'
import { loadLanguage } from './i18n'
import './style.css'

/** What a route allows: public pages need no session; roles limit who may open it;
 *  immersive pages have no sidebar (their tiles are the menu). */
export interface RouteInfo {
  public?: boolean
  roles?: string[]
  immersive?: boolean
}

const page = (load: () => Promise<{ default: any }>, info: RouteInfo = {}) => ({ component: lazy(load), info })
const MANAGERS = ['admin', 'reseller']

const routes: RouteDefinition[] = [
  { path: '/login', ...page(() => import('./views/Login'), { public: true }) },
  { path: '/setup/:token', ...page(() => import('./views/Setup'), { public: true }) },
  { path: '/', ...page(() => import('./views/Dashboard'), { immersive: true }) },
  { path: '/accounts', ...page(() => import('./views/Accounts'), { roles: MANAGERS, immersive: true }) },
  { path: '/accounts/:id', ...page(() => import('./views/AccountDetail'), { roles: MANAGERS }) },
  { path: '/packages', ...page(() => import('./views/Packages'), { roles: MANAGERS, immersive: true }) },
  { path: '/domains', ...page(() => import('./views/Domains'), { immersive: true }) },
  { path: '/domains/:name', ...page(() => import('./views/DomainDetail')) },
  { path: '/services', ...page(() => import('./views/Services'), { roles: ['admin'] }) },
  { path: '/firewall', ...page(() => import('./views/Firewall'), { roles: ['admin'] }) },
  { path: '/updates', ...page(() => import('./views/Updates'), { roles: ['admin'] }) },
  { path: '/addons', ...page(() => import('./views/Addons'), { roles: ['admin'] }) },
  { path: '/addons/:id', ...page(() => import('./views/AddonDetail'), { roles: ['admin'] }) },
  { path: '/files', ...page(() => import('./views/Files'), { roles: ['user'] }) },
  { path: '/p/:addon/:res', ...page(() => import('./views/AddonPage'), { roles: ['user', 'admin'] }) },
  { path: '/tasks', ...page(() => import('./views/Tasks')) },
  { path: '/settings', ...page(() => import('./views/Settings'), { roles: ['admin'] }) },
  { path: '/audit', ...page(() => import('./views/Audit')) },
  { path: '/terminal', ...page(() => import('./views/Terminal')) },
  { path: '/security', ...page(() => import('./views/Security')) },
  { path: '/account', ...page(() => import('./views/Account')) },
  { path: '/branding', ...page(() => import('./views/Branding')) },
  { path: '*rest', component: () => <Navigate href="/" /> },
]

loadLanguage()
  .catch(() => {})
  .then(() => (session.loaded ? null : loadSession()))
  .finally(() => render(() => <Router root={App}>{routes}</Router>, document.getElementById('app')!))
