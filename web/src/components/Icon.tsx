// Small stroke icons, drawn on a 24px grid.
// color: a coloured icon (outline in the colour, main shape tinted), like the feature icons of
// classic control panels. Without it, a plain line icon in the text colour.
import { Show } from 'solid-js'

const paths: Record<string, string> = {
  dashboard: 'M4.5 17a8 8 0 1 1 15 0M12 13l3.5-3.5M12 13h.01M7 17h10',
  users: 'M16 20v-1.5a3.5 3.5 0 0 0-3.5-3.5h-5A3.5 3.5 0 0 0 4 18.5V20M10 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM20 20v-1.5a3.5 3.5 0 0 0-2.5-3.35M15.5 4.2a3.5 3.5 0 0 1 0 6.6',
  package: 'M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3zM4 7.5l8 4.5 8-4.5M12 12v9',
  globe: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.5 3.8 5.5 3.8 9s-1.3 6.5-3.8 9c-2.5-2.5-3.8-5.5-3.8-9S9.5 5.5 12 3z',
  server: 'M4 4h16v6H4zM4 14h16v6H4zM8 7h.01M8 17h.01',
  services: 'M3 12h4l3-8 4 16 3-8h4',
  shield: 'M12 3l7 3v5c0 4.5-3 8.5-7 10-4-1.5-7-5.5-7-10V6l7-3z',
  download: 'M12 4v11M7 10l5 5 5-5M5 20h14',
  list: 'M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01',
  sliders: 'M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0M14 4v4M8 10v4M16 16v4',
  history: 'M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 3',
  lock: 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3',
  logout: 'M15 4h4v16h-4M10 8l-4 4 4 4M6 12h10',
  plus: 'M12 5v14M5 12h14',
  minus: 'M5 12h14',
  more: 'M5 12h.01M12 12h.01M19 12h.01',
  expand: 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5',
  shrink: 'M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5',
  trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
  x: 'M6 6l12 12M18 6L6 18',
  eye: 'M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z',
  'eye-off': 'M3 3l18 18M10.6 5.6A9.7 9.7 0 0 1 12 5.5c6 0 9.5 6.5 9.5 6.5a17 17 0 0 1-3 3.8M6.6 6.6C4 8.4 2.5 12 2.5 12S6 18.5 12 18.5c1.8 0 3.4-.6 4.7-1.4M9.9 9.9a3 3 0 0 0 4.2 4.2',
  menu: 'M4 6h16M4 12h16M4 18h16',
  refresh: 'M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5',
  play: 'M7 5l12 7-12 7z',
  stop: 'M6 6h12v12H6z',
  check: 'M5 12l5 5 9-10',
  edit: 'M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4',
  login: 'M10 4H5v16h5M14 8l4 4-4 4M8 12h10',
  key: 'M14.5 9.5a4 4 0 1 0-1.4 3L20 19.5M17 16.5l2-2M15 14.5l2-2',
  file: 'M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6',
  power: 'M12 3v9M7 6.3a7 7 0 1 0 10 0',
  arrow: 'M5 12h14M13 6l6 6-6 6',
  folder: 'M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2h8.5A1.5 1.5 0 0 1 21 8.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z',
  upload: 'M12 20V9M7 14l5-5 5 5M5 4h14',
  database: 'M12 3c4.4 0 8 1.3 8 3s-3.6 3-8 3-8-1.3-8-3 3.6-3 8-3zM4 6v6c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6',
  dns: 'M4 5h16v5H4zM4 14h16v5H4zM7.5 7.5h.01M7.5 16.5h.01M11 7.5h6M11 16.5h6',
  up: 'M12 19V5M5 12l7-7 7 7',
  archive: 'M3 4h18v4H3zM5 8v12h14V8M10 12h4',
  clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2',
  apps: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
  terminal: 'M4 5h16v14H4zM7 9l3 3-3 3M12 15h5',
  mail: 'M3 6h18v12H3zM3 7l9 6 9-6',
  puzzle: 'M10 4a2 2 0 1 1 4 0v2h4v4h-2a2 2 0 1 0 0 4h2v4h-4v-2a2 2 0 1 0-4 0v2H6v-4h2a2 2 0 1 0 0-4H6V6h4z',
  sun: 'M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
  moon: 'M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z',
  pin: 'M9 4h6l-1 6 3 3v1H7v-1l3-3-1-6zM12 14v6',
  unpin: 'M9 4h6l-1 6 3 3v1H7v-1l3-3-1-6zM12 14v6M4 4l16 16',
  user: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM5 20a7 7 0 0 1 14 0',
  chevron: 'M9 6l6 6-6 6',
  panel: 'M6 4h12a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3zM9.5 4v16',
  search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4',
  copy: 'M9 9h11v11H9zM5 15H4V4h11v1',
  external: 'M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5',
  cut: 'M6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.1 16.4L19 4M15.9 16.4L5 4',
  paste: 'M9 4h6v3H9zM7 5H5v16h14V5h-2M9 13h6M9 17h4',
  unarchive: 'M3 4h18v4H3zM5 8v12h14V8M12 11v6M9.5 14.5L12 17l2.5-2.5',
}
// The main closed shape of each icon, tinted when the icon is coloured.
const bodies: Record<string, string> = {
  globe: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z',
  folder: 'M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2h8.5A1.5 1.5 0 0 1 21 8.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z',
  mail: 'M3 6h18v12H3z',
  lock: 'M6 11h12v9H6z',
  shield: 'M12 3l7 3v5c0 4.5-3 8.5-7 10-4-1.5-7-5.5-7-10V6l7-3z',
  file: 'M6 3h8l4 4v14H6z',
  archive: 'M3 4h18v4H3zM5 8h14v12H5z',
  server: 'M4 4h16v6H4zM4 14h16v6H4z',
  dns: 'M4 5h16v5H4zM4 14h16v5H4z',
  clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z',
  terminal: 'M4 5h16v14H4z',
  apps: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
  package: 'M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z',
  database: 'M12 3c4.4 0 8 1.3 8 3v12c0 1.7-3.6 3-8 3s-8-1.3-8-3V6c0-1.7 3.6-3 8-3z',
  user: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8z',
  users: 'M10 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z',
  dashboard: 'M4.5 17a8 8 0 1 1 15 0z',
  key: 'M10.5 13.5a4 4 0 1 0 0-8 4 4 0 0 0 0 8z',
  history: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z',
  sliders: 'M3 4h18v16H3z',
  list: 'M3 4h18v16H3z',
  services: 'M3 4h18v16H3z',
  download: 'M5 17h14v4H5z',
  arrow: 'M4 6h16v12H4z',
  puzzle: 'M10 4a2 2 0 1 1 4 0v2h4v4h-2a2 2 0 1 0 0 4h2v4h-4v-2a2 2 0 1 0-4 0v2H6v-4h2a2 2 0 1 0 0-4H6V6h4z',
}

export default function Icon(props: { name: string; size?: number; color?: string; class?: string }) {
  return (
    <svg class={props.class} width={props.size ?? 18} height={props.size ?? 18} viewBox="0 0 24 24" fill="none" stroke="currentColor"
      stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <Show when={props.color && bodies[props.name]}>
        <path d={bodies[props.name]} fill={props.color} fill-opacity="0.16" stroke="none" />
      </Show>
      <path d={paths[props.name] || paths.puzzle} stroke={props.color || 'currentColor'} />
    </svg>
  )
}
