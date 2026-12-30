const find = selector => document.querySelector(selector)
const languages = find('.languages')
document.addEventListener('click', event => {
  if (!languages.contains(event.target)) languages.open = false
})
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && languages.open) {
    languages.open = false
    languages.querySelector('summary').focus()
  }
})
languages.addEventListener('focusout', event => {
  if (event.relatedTarget && !languages.contains(event.relatedTarget)) languages.open = false
})

// Keep real image and MP4 links for new tabs, downloads and browsers without dialogs.
function enhance(selector, action) {
  document.querySelectorAll(selector).forEach(link => {
    link.addEventListener('click', event => {
      if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
      event.preventDefault()
      action(link, event)
    })
  })
}

// Load the animated WebP only on request. One pass, then restore the 4K still.
const demo = find('.demo')
const label = demo.querySelector('span')
const initialLabel = label.textContent
let motion
let timeout
function stopDemo() {
  clearTimeout(timeout)
  motion?.remove()
  motion = null
  label.textContent = initialLabel
  demo.classList.remove('playing')
}
enhance('.demo', link => {
  if (motion) return stopDemo()
  const screen = find('.desktop')
  if (screen.getBoundingClientRect().top < 0) screen.scrollIntoView({ block: 'center' })
  const image = new Image()
  motion = image
  label.textContent = link.dataset.stop
  demo.classList.add('playing')
  image.alt = ''
  image.className = 'motion'
  image.onload = () => {
    if (motion !== image) return
    screen.append(image)
    timeout = setTimeout(stopDemo, 13440)
  }
  image.onerror = () => {
    if (motion !== image) return
    stopDemo()
    location.href = link.href
  }
  image.src = link.href
})
document.addEventListener('visibilitychange', () => {
  if (document.hidden) stopDemo()
})

// Read the desktop at its original detail without replacing the full composition.
// Touch and keyboard users can enter the full-screen image viewer directly.
function desktopLens(photo, lens) {
  const fine = matchMedia('(pointer: fine) and (hover: hover) and (prefers-reduced-motion: no-preference)')
  const still = photo.querySelector('img')
  let timer
  function reset() {
    clearTimeout(timer)
    timer = null
    lens.classList.remove('visible')
  }
  photo.addEventListener('pointermove', event => {
    if (!fine.matches || !still.naturalWidth || motion || event.pointerType !== 'mouse' || !lens.offsetWidth) return
    if (!timer) timer = setTimeout(() => lens.classList.add('visible'), 220)
    const bounds = photo.getBoundingClientRect()
    const diameter = lens.offsetWidth
    const radius = diameter / 2
    const x = event.clientX - bounds.left
    const y = event.clientY - bounds.top
    const scale = Math.min(still.naturalWidth / bounds.width, 2.25)
    // Near the edge, shift the glass just enough to keep the lens filled.
    const left = Math.min(bounds.width - diameter, Math.max(0, x - radius))
    const top = Math.min(bounds.height - diameter, Math.max(0, y - radius))
    lens.style.backgroundImage = 'url("' + still.src + '")'
    lens.style.backgroundSize = bounds.width * scale + 'px auto'
    const dx = Math.min(0, Math.max(diameter - bounds.width * scale, x * (1 - scale) - left))
    const dy = Math.min(0, Math.max(diameter - bounds.height * scale, y * (1 - scale) - top))
    lens.style.backgroundPosition = dx + 'px ' + dy + 'px'
    lens.style.transform = 'translate(' + (left + photo.offsetLeft) + 'px,' + (top + photo.offsetTop) + 'px)'
  })
  photo.addEventListener('pointerleave', reset)
  photo.addEventListener('click', reset)
  window.addEventListener('scroll', reset, { passive: true })
  fine.addEventListener('change', reset)
}
desktopLens(find('.desktop'), find('.lens'))

// The thumbnail and its full image share one request. Load a section's set
// together so switching scenes is immediate even on a slow connection.
function loadGallery(gallery) {
  for (const image of gallery.querySelectorAll('img[data-src]')) {
    image.src = image.dataset.src
    image.removeAttribute('data-src')
  }
}
const upcoming = 'IntersectionObserver' in window && new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (!entry.isIntersecting) continue
    loadGallery(entry.target)
    upcoming.unobserve(entry.target)
  }
}, { rootMargin: '220px' })

for (const gallery of document.querySelectorAll('[data-gallery]')) {
  if (upcoming) upcoming.observe(gallery)
  else loadGallery(gallery)
  const views = [...gallery.querySelectorAll('.choice')]
  function select(view) {
    const name = view.dataset.view
    gallery.dataset.gallery = name
    for (const item of views) {
      const selected = item === view
      if (selected) item.setAttribute('aria-current', 'true')
      else item.removeAttribute('aria-current')
      const frame = gallery.querySelector('.' + item.dataset.view)
      frame.classList.toggle('selected', selected)
      gallery.querySelector('[data-caption="' + item.dataset.view + '"]').hidden = !selected
    }
  }
  for (const [i, view] of views.entries()) {
    view.onclick = event => {
      if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
      event.preventDefault()
      select(view)
    }
    view.onkeydown = event => {
      if (!['ArrowRight', 'ArrowLeft', ' '].includes(event.key)) return
      event.preventDefault()
      const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
      const next = views[(i + step + views.length) % views.length]
      next.focus({ preventScroll: true })
      select(next)
    }
  }
}

if (typeof HTMLDialogElement !== 'undefined' && HTMLDialogElement.prototype.showModal) {
  document.querySelectorAll('dialog').forEach(dialog => {
    dialog.querySelector('.close-button').onclick = () => dialog.close()
    dialog.addEventListener('click', event => {
      if (event.target === dialog) dialog.close()
    })
  })
  wireCinema(find('.cinema'))
  wireViewer(find('.viewer'))
}

function wireCinema(dialog) {
  const video = dialog.querySelector('video')
  const groups = [...dialog.querySelectorAll('[data-title]')]
  const error = dialog.querySelector('.movie-controls p')
  const play = () => video.play().catch(() => {
    // Native controls remain available if the browser requires another tap.
    if (video.error) error.hidden = false
  })
  let chapters = []
  enhance('[data-film]', link => {
    stopDemo()
    const film = Number(link.dataset.film)
    dialog.classList.toggle('portrait-film', film === 0)
    dialog.querySelector('.out').href = link.href
    find('#film-title').textContent = groups[film].dataset.title
    groups.forEach((group, i) => { group.hidden = i !== film })
    chapters = [...groups[film].querySelectorAll('button')]
    error.hidden = true
    video.src = link.href
    dialog.showModal()
    video.focus()
    play()
  })
  dialog.querySelectorAll('[data-time]').forEach(button => {
    button.onclick = () => {
      video.currentTime = Number(button.dataset.time)
      play()
    }
  })
  video.ontimeupdate = () => {
    for (const [i, button] of chapters.entries()) {
      const next = chapters[i + 1]
      const active = video.currentTime >= button.dataset.time && (!next || video.currentTime < next.dataset.time)
      if (active) button.setAttribute('aria-current', 'true')
      else button.removeAttribute('aria-current')
    }
  }
  video.onerror = () => { error.hidden = false }
  dialog.onclose = () => {
    if (dialog.open) return
    video.pause()
    video.removeAttribute('src')
    video.load()
  }
}

function wireViewer(dialog) {
  const viewport = dialog.querySelector('.viewport')
  const photo = viewport.querySelector('img')
  const grow = dialog.querySelector('.grow')
  const shrink = dialog.querySelector('.shrink')
  const fit = dialog.querySelector('.fit')
  let source
  let width
  let minimum
  let maximum

  // Keep the point under the pointer stationary during a zoom. Touch and
  // trackpad panning use native scrolling, including inertial scrolling.
  function zoom(next, x = viewport.clientWidth / 2, y = viewport.clientHeight / 2) {
    const centerX = (viewport.scrollLeft + x - photo.offsetLeft) / photo.offsetWidth
    const centerY = (viewport.scrollTop + y - photo.offsetTop) / photo.offsetHeight
    width = Math.min(maximum, Math.max(minimum, Math.round(next)))
    photo.width = width
    photo.height = Math.round(width * source.height / source.width)
    viewport.scrollLeft = centerX * photo.width - x
    viewport.scrollTop = centerY * photo.height - y
    viewport.classList.toggle('can-pan', width > minimum)
    grow.disabled = width === maximum
    shrink.disabled = width === minimum
  }
  function layout() {
    if (!dialog.open) return
    const ratio = source.width / source.height
    minimum = Math.floor(Math.min(viewport.clientWidth, viewport.clientHeight * ratio))
    maximum = Math.max(minimum * 2, source.width)
    zoom(minimum)
    if (viewport.clientWidth <= 730 || source.detail) {
      // The whole desktop is already visible on the page. Start at Quick
      // view on a phone, or at the allocation ring in Holdings.
      zoom(source.detail && viewport.clientWidth > 730 ? minimum * 1.6 : Math.min(source.width / 2, viewport.clientWidth * 4.2))
      viewport.scrollLeft = source.x * width - viewport.clientWidth / 2
      viewport.scrollTop = source.y * photo.height - viewport.clientHeight / 2
    }
  }
  enhance('[data-image]', (link, event) => {
    stopDemo()
    const name = link.dataset.image
    const original = find('.' + name + ' img')
    source = {
      width: Number(original.getAttribute('width')),
      height: Number(original.getAttribute('height')),
      x: name === 'desktop' ? .831 : name === 'holdings' ? .685 : .5,
      y: name === 'chart' ? .52 : .3,
    }
    if (event.detail && link.contains(original) && name === 'desktop') {
      const rect = link.getBoundingClientRect()
      source.x = (event.clientX - rect.left) / rect.width
      source.y = (event.clientY - rect.top) / rect.height
      source.detail = true
    }
    photo.alt = original.alt
    photo.src = link.href
    dialog.querySelector('.out').href = link.href
    dialog.showModal()
    layout()
    viewport.focus()
  })

  grow.onclick = () => zoom(width * 1.6)
  shrink.onclick = () => zoom(width / 1.6)
  fit.onclick = () => zoom(minimum)
  window.addEventListener('resize', layout)
  dialog.onclose = () => { if (!dialog.open) photo.removeAttribute('src') }
  dialog.onkeydown = event => {
    if (event.ctrlKey || event.metaKey || event.altKey) return
    if (event.key === '+' || event.key === '=') grow.click()
    else if (event.key === '-') shrink.click()
    else if (event.key === '0') fit.click()
    else if (event.key === 'ArrowLeft') viewport.scrollLeft -= 90
    else if (event.key === 'ArrowRight') viewport.scrollLeft += 90
    else if (event.key === 'ArrowUp') viewport.scrollTop -= 90
    else if (event.key === 'ArrowDown') viewport.scrollTop += 90
    else return
    event.preventDefault()
  }

  let drag
  viewport.onpointerdown = event => {
    if (event.pointerType !== 'mouse' || event.button || event.target !== photo) return
    drag = { x: event.clientX, y: event.clientY, left: viewport.scrollLeft, top: viewport.scrollTop }
    photo.setPointerCapture(event.pointerId)
  }
  viewport.onpointermove = event => {
    if (!drag) return
    const dx = drag.x - event.clientX
    const dy = drag.y - event.clientY
    if (Math.hypot(dx, dy) > 4) viewport.classList.add('panning')
    viewport.scrollLeft = drag.left + dx
    viewport.scrollTop = drag.top + dy
  }
  viewport.onlostpointercapture = () => { drag = null }
  viewport.onpointercancel = () => viewport.classList.remove('panning')
  viewport.onclick = event => {
    if (viewport.classList.contains('panning')) {
      viewport.classList.remove('panning')
      return
    }
    if (event.target === viewport) dialog.close()
    else if (event.target === photo) {
      const rect = viewport.getBoundingClientRect()
      zoom(width === maximum ? minimum : width * 1.6, event.clientX - rect.left, event.clientY - rect.top)
    }
  }
}
