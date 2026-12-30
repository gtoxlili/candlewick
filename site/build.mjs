// Run with node site/build.mjs. Only dist/ is disposable.
import { mkdir, writeFile, rm, copyFile } from 'node:fs/promises'
import { page } from './page.mjs'
import { dial } from './dial.mjs'
import * as languages from './copy.mjs'

const here = path => new URL(path, import.meta.url)
const write = (name, content) => writeFile(here('dist/' + name), content)
const copy = (name, from = name) => copyFile(here(from), here('dist/' + name))

await rm(here('dist/'), { recursive: true, force: true })
await mkdir(here('dist/showcase'), { recursive: true })
for (const filename of ['site.css', 'site.js']) await copy(filename)
for (const size of ['32x32', '128x128', '128x128@2x']) await copy(size + '.png', '../icons/' + size + '.png')
for (const film of ['Glance', 'Workspace']) {
  const path = `showcase/Candlewick-${film}.mp4`
  await copy(path, '../' + path)
}

await write('dial.svg', dial())
for (const locale of Object.keys(languages)) {
  await mkdir(here('dist/' + locale))
  for (const view of ['desktop', 'headline', 'glance', 'moment', 'hours', 'holdings', 'chart']) {
    const path = `showcase/${view}-${locale}.webp`
    await copy(path, '../' + path)
  }
  await write(`${locale}/index.html`, page(locale))
}
await write('index.html', page('en', true))
console.log('Built site/dist/ (English, 简体中文, 日本語)')
