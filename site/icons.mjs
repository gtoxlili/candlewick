// Small inline marks inherit the color of the surrounding control.
const shapes = {
  apple: '<path fill="currentColor" stroke="none" d="M17.5 1a5.8 5.8 0 0 1-1.36 3.9 4.9 4.9 0 0 1-3.72 1.76 5.5 5.5 0 0 1 1.34-3.8A6 6 0 0 1 17.5 1Zm3.62 7.34a5.23 5.23 0 0 0-2.53 4.37 5 5 0 0 0 3.06 4.64 13 13 0 0 1-1.61 3.16c-.97 1.41-1.99 2.82-3.57 2.85-1.55.03-2.05-.92-3.81-.92-1.78 0-2.34.89-3.81.96-1.54.06-2.73-1.54-3.7-2.94-2-2.91-3.52-8.24-1.43-11.8a5.7 5.7 0 0 1 4.84-2.95c1.52-.03 2.95 1.04 3.83 1.04.9 0 2.57-1.29 4.39-1.1a5.57 5.57 0 0 1 4.34 2.69Z"/>',
  windows: '<path fill="currentColor" stroke="none" d="M2 2h9.22v9.22H2zM12.78 2H22v9.22h-9.22zM2 12.78h9.22V22H2zM12.78 12.78H22V22h-9.22z"/>',
  save: '<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
  external: '<path d="M5 19 19 5M6.5 5H19v12.5"/>',
  globe: '<circle cx="12" cy="12" r="9.5"/><ellipse cx="12" cy="12" rx="4.2" ry="9.5"/><path d="M3 9h18M3 15h18"/>',
  down: '<path d="m5 9 7 7 7-7"/>',
  play: '<path d="M6.5 4.9a1 1 0 0 1 1.55-.84l11 7.1a1 1 0 0 1 0 1.68l-11 7.1a1 1 0 0 1-1.55-.84Z" fill="currentColor"/>',
  stop: '<rect x="5" y="5" width="14" height="14" rx="2" fill="currentColor"/>',
  zoom: '<circle cx="10" cy="10" r="6.8"/><path d="m15.3 15.3 5.8 5.8M7 10h6m-3-3v6"/>',
  expand: '<path d="M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  plus: '<path d="M4 12h16M12 4v16"/>',
  minus: '<path d="M4 12h16"/>',
  check: '<path d="m4 12 5 5 11-11"/>',
}

export function icon(key) {
  return `<svg class="icon ${key}" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${shapes[key]}</svg>`
}
