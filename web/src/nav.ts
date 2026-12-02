// The panel's sections, by role: the sidebar and the home pages show the same groups.
import { computed } from 'vue'
import { session } from './api'

export interface NavItem {
  to: string
  label: string
  icon: string
  key?: string
  logo?: string
}
export interface NavGroup {
  title: string
  items: NavItem[]
}

const has = (t: string) => !!session.file_tools?.includes(t)

export const navGroups = computed<NavGroup[]>(() => {
  const r = session.user?.role
  const g: NavGroup[] = [
    { title: '', items: [{ to: '/', label: 'Dashboard', icon: 'dashboard' }] },
  ]
  if (r === 'admin' || r === 'reseller') {
    g.push({ title: 'Accounts', items: [
      { to: '/accounts', label: 'Accounts', icon: 'users' },
      { to: '/packages', label: 'Packages', icon: 'package' },
      { to: '/domains', label: 'Domains', icon: 'globe' },
    ] })
  } else {
    // An account's pages, grouped by what they are about (the addon's category).
    const page = (p: any) => ({ to: `/p/${p.addon}/${p.id}`, label: p.label, icon: p.icon || 'puzzle', key: `${p.addon}/${p.id}`, logo: p.logo })
    const userPages = session.pages.filter((p: any) => p.scope !== 'admin')
    const of = (...cats: string[]) => userPages.filter((p: any) => cats.includes(p.category)).map(page)
    const known = ['Web', 'Mail', 'Databases', 'Files', 'Security', 'Containers', 'Monitoring', 'Backups', 'Server']
    const groups: [string, NavItem[]][] = [
      ['Websites', [
        { to: '/domains', label: 'Domains', icon: 'globe' },
        ...(session.user?.system_user ? [...(session.features_off?.includes('files') ? [] : [{ to: '/files', label: 'Files', icon: 'folder' }]), ...(has('panel:terminal') ? [{ to: '/terminal', label: 'Terminal', icon: 'terminal' }] : [])] : []),
        ...of('Web'),
      ]],
      ['Email', of('Mail')],
      ['Databases', of('Databases')],
      ['Files and backups', of('Files', 'Backups')],
      ['Security', of('Security', 'Monitoring')],
      ['Access', of('Server')],
      ['Servers', of('Containers')],
      ['More', userPages.filter((p: any) => !known.includes(p.category)).map(page)],
    ]
    for (const [title, items] of groups) if (items.length) g.push({ title, items })
  }
  if (r === 'admin') {
    g.push({ title: 'Server', items: [
      ...(has('panel:services') ? [{ to: '/services', label: 'Services', icon: 'services' }] : []),
      { to: '/addons', label: 'Addons', icon: 'puzzle' },
      ...session.pages.filter((p: any) => p.scope === 'admin').map((p: any) => ({ to: `/p/${p.addon}/${p.id}`, label: p.label, icon: p.icon || 'puzzle', key: `${p.addon}/${p.id}`, logo: p.logo })),
      ...(has('panel:firewall') ? [{ to: '/firewall', label: 'Firewall', icon: 'shield' }] : []),
      { to: '/updates', label: 'Updates', icon: 'download' },
      ...(has('panel:terminal') ? [{ to: '/terminal', label: 'Terminal', icon: 'terminal' }] : []),
      { to: '/tasks', label: 'Tasks', icon: 'list' },
      { to: '/settings', label: 'Settings', icon: 'sliders' },
    ] })
  }
  g.push({ title: 'Account', items: [
    { to: '/account', label: 'My account', icon: 'user' },
    ...(r !== 'admin' ? [{ to: '/tasks', label: 'Tasks', icon: 'list' }] : []),
    { to: '/security', label: 'Security', icon: 'lock' },
    ...(r === 'admin' || r === 'reseller' ? [{ to: '/branding', label: 'Branding', icon: 'sliders' }] : []),
    { to: '/audit', label: 'Activity', icon: 'history' },
  ] })
  return g
})

export const useNav = () => navGroups
