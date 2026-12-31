import * as languages from './copy.mjs'
import { icon } from './icons.mjs'

const origin = 'https://candlewick.gtio.work'
const repo = 'https://github.com/gtoxlili/candlewick'
const locales = ['en', 'zh', 'ja']
const films = [
  { path: '/showcase/Candlewick-Glance.mp4', duration: '0:37', chapters: [0, 8, 19, 25] },
  { path: '/showcase/Candlewick-Workspace.mp4', duration: '0:34', chapters: [0, 3, 17, 24] },
]

// Keep direct links to the localized pages stable regardless of browser language.
const chooseLocale = `<script>
  const language = navigator.language.split('-')[0]
  if (language === 'zh' || language === 'ja') {
    location.replace('/' + language + '/' + location.search + location.hash)
  }
</script>`

export function page(locale, root = false) {
  const t = languages[locale]
  const guide = repo + '/blob/main/docs/' + t.guidePath
  const src = name => `/showcase/${name}-${locale}.webp`
  // On the language-detecting root, keep the preload scanner from fetching
  // the English desktop just before a redirect to another language.
  const desktop = `<img src="${src('desktop')}" width="3840" height="2160"
    alt="${t.photos.desktop}" fetchpriority="high" ${root ? 'loading="lazy"' : ''}>`
  const deferred = (name, width, height, alt = '') => {
    const attributes = `width="${width}" height="${height}" alt="${alt}" decoding="async"`
    return `<img data-src="${src(name)}" ${attributes}>
      <noscript><img src="${src(name)}" ${attributes}></noscript>`
  }
  const open = (name, body, classes = '') => `
    <a class="photo ${classes}" data-image="${name}" href="${src(name)}"
      aria-label="${t.enlarge} · ${t.photos[name]}">${body}</a>`
  const gallery = (images, current, title, width, height) => {
    const controls = images.map(name => `
      <a class="choice" data-view="${name}" href="${src(name)}" ${name === current ? 'aria-current="true"' : ''}>
        <span class="swatch ${name}-thumb">${deferred(name, width, height)}</span>
        ${t.views[name][0]}
      </a>`).join('')
    const frames = images.map(name =>
      open(name, deferred(name, width, height, t.photos[name]) + icon('zoom'), name + (current === name ? ' selected' : ''))
    ).join('')
    const description = images.map(name =>
      `<p data-caption="${name}" ${name === current ? '' : 'hidden'}>${t.views[name][1]}</p>`
    ).join('')
    return `
      <div class="choices" role="group" aria-label="${title}">${controls}</div>
      <div class="captions body" aria-live="polite">${description}</div>
      <div class="panel gallery">${frames}</div>`
  }
  const watch = i => `
    <a class="watch" href="${films[i].path}" data-film="${i}">
      <span class="disc">${icon('play')}</span>${t.movies[i]}
      <span class="duration">${films[i].duration}</span>
    </a>`
  const download = (platform, title, logo, description) => `
    <a class="download" href="/download/${platform}" aria-label="${t.download} · ${title} · ${description}">
      ${icon(logo)}<span>${title}<small>${description}</small></span>${icon('save')}
    </a>`
  const mac = download('macos', 'macOS', 'apple', t.mac)
  const win = download('windows', 'Windows', 'windows', t.win)
  const brand = '<img width="52" height="52" src="/128x128.png" alt="">Candlewick'
  const closeButton = `<button class="close-button" aria-label="${t.close}" autofocus>${icon('close')}</button>`

  return `<!doctype html>
<html lang="${t.lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="theme-color" content="#07111f">
  <title>${t.title}</title>
  <meta name="description" content="${t.description}">
  <link rel="canonical" href="${origin}/${locale}/">
  ${locales.map(key => `<link rel="alternate" hreflang="${languages[key].lang}" href="${origin}/${key}/">`).join('\n  ')}
  <link rel="alternate" hreflang="x-default" href="${origin}/">
  <meta property="og:type" content="website">
  <meta property="og:title" content="${t.title}">
  <meta property="og:description" content="${t.description}">
  <meta property="og:url" content="${origin}/${locale}/">
  <meta property="og:image" content="${origin}${src('desktop')}">
  <meta property="og:image:width" content="3840">
  <meta property="og:image:height" content="2160">
  <meta property="og:image:alt" content="${t.photos.desktop}">
  <meta name="twitter:card" content="summary_large_image">
  <link rel="icon" href="/32x32.png">
  <link rel="apple-touch-icon" href="/128x128@2x.png">
  ${root ? chooseLocale : ''}
  <link rel="stylesheet" href="/site.css">
  <noscript><style>img[data-src] { display: none }</style></noscript>
  <script defer src="/site.js"></script>
</head>
<body id="top">
  <a class="skip" href="#main">${t.skip}</a>
  <header class="wrap">
    <a class="brand" href="#top">${brand}</a>
    <nav>
      ${['glance', 'workspace', 'download'].map((id, i) => `<a href="#${id}">${t.nav[i]}</a>`).join('')}
    </nav>
    <div class="utilities">
      <a class="out" href="${repo}">GitHub${icon('external')}</a>
      <details class="languages">
        <summary aria-label="${t.languages} · ${t.name}">${icon('globe')}<span>${t.name}</span>${icon('down')}</summary>
        <div>${locales.map(key => `<a lang="${languages[key].lang}" hreflang="${languages[key].lang}" href="/${key}/"
            ${key === locale ? 'aria-current="page"' : ''}>${languages[key].name}${key === locale ? icon('check') : ''}</a>`).join('')}</div>
      </details>
    </div>
  </header>

  <main id="main">
    <section class="hero">
      <div class="wrap">
        <div class="hero-intro">
          <div>
            <h1>${t.heading[0]}<span>${t.heading[1]}</span></h1>
            <p class="body">${t.intro}</p>
          </div>
          <div class="get-app">
            <div class="actions">${mac}${win}</div>
            <div class="fine">${t.license}<a href="#download">${t.install}${icon('down')}</a></div>
          </div>
        </div>
        <div class="panel">
          ${open('desktop', desktop, 'desktop')}
          <div class="lens" aria-hidden="true"></div>
        </div>
        <div class="tools">
          <a class="demo" data-stop="${t.stop}" href="${src('headline')}">
            ${icon('play')}${icon('stop')}<span>${t.preview}</span><b class="duration">0:13</b>
          </a>
          <p class="notice">${t.note}</p>
          ${open('desktop', icon('expand') + t.enlarge + ' · 4K')}
        </div>
      </div>
    </section>

    <section id="glance" class="quick" data-gallery="hours">
      <div class="wrap">
        <div class="quick-head">
          <span class="ticker"><img loading="lazy" src="${src('desktop')}" alt="" width="3840" height="2160"></span>
          <h2>${t.quick}</h2>
          <p class="body">${t.quickIntro}</p>
        </div>
        ${gallery(['glance', 'moment', 'hours'], 'hours', t.quick, 1296, 1728)}
        ${watch(0)}
      </div>
    </section>

    <section id="workspace" class="workspace" data-gallery="holdings">
      <div class="wrap">
        <h2>${t.workspace}</h2>
        ${gallery(['holdings', 'chart'], 'holdings', t.workspace, 3168, 2048)}
        ${watch(1)}
      </div>
    </section>

    <section id="download" class="get">
      <div class="wrap">
        <div class="about">
          <img alt="" width="100" height="100" src="/128x128@2x.png" loading="lazy">
          <h2>${t.get}</h2>
          <p class="body">${t.availability} ${t.portfolio}</p>
          <a class="out" href="${guide}">${t.guide}${icon('external')}</a>
        </div>
        <div class="installation">
          <div>${mac}<p>${t.macDetail}</p></div>
          <div>${win}<p>${t.winDetail}</p></div>
        </div>
      </div>
    </section>
  </main>
  <footer class="wrap">
    <a class="brand" href="#top">${brand}</a>
    <small>${t.disclaimer}</small>
    <a class="out" href="${repo}/releases">${t.release}${icon('external')}</a>
    <a href="${repo}/blob/main/LICENSE">MITNA-1.0</a>
    <a class="out" href="${repo}">GitHub${icon('external')}</a>
  </footer>

  <dialog class="cinema" aria-labelledby="film-title">
    <div class="bar">
      <h3 id="film-title"></h3>
      <span>${t.media}</span>
      <a class="out" href="#" target="_blank" rel="noopener" aria-label="${t.open}" title="${t.open}"><span>${t.open}</span>${icon('external')}</a>
      ${closeButton}
    </div>
    <video controls playsinline muted preload="none" aria-labelledby="film-title"></video>
    <div class="movie-controls">
      ${films.map((film, index) => `<div data-title="${t.films[index]}" role="group" aria-label="${t.seek}" hidden>
        ${film.chapters.map((seconds, i) => `<button data-time="${seconds}"><span class="duration">0:${String(seconds).padStart(2, '0')}</span>${t.chapters[index][i]}</button>`).join('')}
      </div>`).join('')}
      <p hidden>${t.fallback}</p>
    </div>
  </dialog>
  <dialog class="viewer" aria-label="${t.enlarge}">
    <div class="bar">
      <a class="out" href="#" target="_blank" rel="noopener">${t.original}${icon('external')}</a>
      <button class="shrink" aria-label="${t.less}">${icon('minus')}</button>
      <button class="fit" title="${t.fit}" aria-label="${t.fit}">${icon('expand')}</button>
      <button class="grow" aria-label="${t.more}">${icon('plus')}</button>
      ${closeButton}
    </div>
    <div class="viewport" tabindex="0" role="region" aria-label="${t.enlarge}"><img alt="" draggable="false"></div>
  </dialog>
</body>
</html>
`
}
