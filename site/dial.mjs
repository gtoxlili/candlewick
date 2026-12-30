// Section through the open ring in the app icon. Bake the optical lines into
// one static background so the page never needs a running animation loop.
export function dial() {
  const lines = []
  for (let i = 0; i <= 40; i++) {
    const f = i / 40
    const r = (f * f * 60).toFixed(1)
    const tilt = (f * 2.6).toFixed(2)
    lines.push(`<use href="#arc" transform="translate(0 ${r}) rotate(-${tilt} 1060 500)" opacity="${i === 0 ? 0.96 : 0.08 + f * .13}"/>`)
  }

  const marks = []
  for (let i = 0; i < 300; i++) {
    const major = i % 10 === 0
    const length = major ? 29 : (i % 5 === 0 ? 18 : 9)
    marks.push(`<path d="M862 0h${length}" transform="rotate(${i - 47})" stroke="${major ? '#ffc67a' : '#70c8ed'}" opacity="${major ? .9 : .48}"/>`)
  }

  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 960" fill="none">
  <defs>
    <linearGradient id="spectrum" x1="0" x2="1">
      <stop stop-color="#4081ff" stop-opacity="0"/>
      <stop offset=".11" stop-color="#9874e8" stop-opacity=".56"/>
      <stop offset=".19" stop-color="#ffdaad"/>
      <stop offset=".27" stop-color="#98eaff"/>
      <stop offset=".45" stop-color="#479df8"/>
      <stop offset=".67" stop-color="#6b60e7"/>
      <stop offset=".8" stop-color="#6bf6ff"/>
      <stop offset="1" stop-color="#2876ef" stop-opacity="0"/>
    </linearGradient>
    <filter id="spread" x="-.5" y="-.5" width="2" height="2">
      <feGaussianBlur stdDeviation="19"/>
    </filter>
    <path id="arc" d="M-646 -256 A900 365 0 1 0 782 -181"/>
  </defs>
  <g transform="translate(1130 437) rotate(-19)">
    <use href="#arc" stroke="url(#spectrum)" stroke-width="32" opacity=".85" filter="url(#spread)"/>
    <use href="#arc" stroke="url(#spectrum)" stroke-width="3" opacity=".65"/>
    <use href="#arc" stroke="#77eaff" stroke-width="1" opacity=".64" transform="translate(0 -5)"/>
    <g stroke="url(#spectrum)" stroke-width=".89">
      ${lines.join('')}
    </g>
    <g transform="scale(1 .40555)" stroke-width="2">
      ${marks.join('')}
      <circle r="854" stroke="#a9dfff" opacity=".4"/>
      <circle r="842" stroke="#6cc5ea" opacity=".3" stroke-dasharray="1 6"/>
      <circle r="809" stroke="#70d8ff" opacity=".27"/>
      <circle r="935" stroke="#7ebaff" opacity=".24"/>
      <circle r="991" stroke="#71edff" opacity=".09"/>
    </g>
  </g>
</svg>`
}
