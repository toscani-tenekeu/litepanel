// How each feature looks: the product's own logo when there is one, else a coloured icon.
// Keys are panel routes ("/domains") or addon pages ("mail/mailboxes"). An addon can
// also name its logo in its manifest (resource "logo").
export interface Look {
  logo?: string
  icon: string
  color: string
}

const C = { blue: '#2f6fed', purple: '#8250df', green: '#1f9d55', orange: '#e8751a', red: '#d73a49', amber: '#d69e00', teal: '#0f9d9a', sky: '#1d8cd8', grey: '#6e7781', pink: '#c2187c' }

const LOOKS: Record<string, Look> = {
  '/': { icon: 'dashboard', color: C.blue },
  '/accounts': { icon: 'users', color: C.blue },
  '/packages': { icon: 'package', color: C.purple },
  '/domains': { icon: 'globe', color: C.sky },
  '/files': { icon: 'folder', color: C.amber },
  '/terminal': { logo: 'gnubash', icon: 'terminal', color: C.grey },
  '/services': { icon: 'services', color: C.green },
  '/addons': { icon: 'puzzle', color: C.purple },
  '/firewall': { icon: 'shield', color: C.red },
  '/updates': { icon: 'download', color: C.blue },
  '/tasks': { icon: 'list', color: C.grey },
  '/settings': { icon: 'sliders', color: C.grey },
  '/account': { icon: 'user', color: C.blue },
  '/security': { icon: 'lock', color: C.amber },
  '/branding': { icon: 'sliders', color: C.pink },
  '/audit': { icon: 'history', color: C.sky },
  // Websites
  'nginx/redirects': { icon: 'arrow', color: C.orange },
  'nginx/protected': { icon: 'lock', color: C.amber },
  'nginx/errorpages': { icon: 'file', color: C.red },
  'php/versions': { logo: 'php', icon: 'sliders', color: C.purple },
  'ssl/certs': { logo: 'letsencrypt', icon: 'lock', color: C.green },
  'apps/apps': { icon: 'apps', color: C.blue },
  'git/repos': { logo: 'git', icon: 'download', color: C.orange },
  'runtimes/node': { logo: 'nodedotjs', icon: 'terminal', color: C.green },
  'runtimes/python': { logo: 'python', icon: 'terminal', color: C.blue },
  'runtimes/apps': { logo: 'nodedotjs', icon: 'terminal', color: C.green },
  'cron/jobs': { icon: 'clock', color: C.green },
  'dns/dns': { icon: 'dns', color: C.purple },
  'stats/visitors': { icon: 'dashboard', color: C.sky },
  // Email
  'mail/mailboxes': { icon: 'mail', color: C.orange },
  'mail/forwarders': { icon: 'arrow', color: C.red },
  'mail/catchall': { icon: 'mail', color: C.amber },
  'mail/autoresponders': { icon: 'mail', color: C.sky },
  'mail/dns': { icon: 'dns', color: C.teal },
  'webmail/webmail': { icon: 'mail', color: C.sky },
  // Databases
  'mariadb/databases': { logo: 'mariadb', icon: 'database', color: C.teal },
  'postgresql/databases': { logo: 'postgresql', icon: 'database', color: C.blue },
  'mongodb/databases': { logo: 'mongodb', icon: 'database', color: C.green },
  'redis/instances': { logo: 'redis', icon: 'database', color: C.red },
  'sqlite/databases': { logo: 'sqlite', icon: 'database', color: C.blue },
  'phpmyadmin/phpmyadmin': { logo: 'phpmyadmin', icon: 'database', color: C.orange },
  // Files, backups
  'ftp/ftp': { icon: 'folder', color: C.orange },
  'sftp/sftp': { icon: 'key', color: C.grey },
  'backups/backups': { icon: 'archive', color: C.sky },
  'backups/schedule': { icon: 'clock', color: C.sky },
  'backups/all': { icon: 'archive', color: C.sky },
  'backup/backups': { icon: 'archive', color: C.sky },
  // Servers
  'vps/vps': { logo: 'linuxcontainers', icon: 'server', color: C.grey },
  'docker/stacks': { logo: 'docker', icon: 'server', color: C.blue },
}

/** The look of a route or an addon page; logo from the addon wins when it names one. */
export function lookFor(key: string, icon = 'puzzle', logo?: string | null): Look {
  const l = LOOKS[key] || LOOKS[key.split('/').slice(0, 1).join('') + '/' + key.split('/')[1]]
  return { logo: logo || l?.logo, icon: l?.icon || icon, color: l?.color || C.grey }
}
