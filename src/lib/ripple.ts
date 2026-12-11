// A ripple that spreads from the click point on every button in the app, installed once with
// one delegated listener. Buttons opt out with `data-no-ripple` (e.g. drag handles).
const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export function installRipples(): () => void {
  const onDown = (e: PointerEvent) => {
    if (e.button !== 0 || reduced()) return;
    const button = (e.target as Element | null)?.closest('button');
    if (!button || button.disabled || button.hasAttribute('data-no-ripple')) return;

    const rect = button.getBoundingClientRect();
    if (getComputedStyle(button).position === 'static') button.style.position = 'relative';

    // Own clipping layer, so the button's overflow and children are left alone.
    const host = document.createElement('span');
    host.className = 'ripple-host';
    const size = Math.max(rect.width, rect.height) * 2.2;
    const wave = document.createElement('span');
    wave.className = 'ripple';
    wave.style.width = wave.style.height = `${size}px`;
    wave.style.left = `${e.clientX - rect.left - size / 2}px`;
    wave.style.top = `${e.clientY - rect.top - size / 2}px`;
    host.appendChild(wave);
    button.appendChild(host);
    wave.addEventListener('animationend', () => host.remove(), { once: true });
  };
  document.addEventListener('pointerdown', onDown, true);
  return () => document.removeEventListener('pointerdown', onDown, true);
}
