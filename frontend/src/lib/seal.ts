/** The engraved seal: closed with a tick when protected, torn when not, empty rings when off. */

export type SealState = 'ok' | 'weak' | 'bad' | 'off';

/** Every way in gets its own pattern, always the same for the same name. */
export const seedOf = (text: string) => Array.from(text).reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 997, 7);

/** Draws the seal; `drawn` runs from 0 to 1 while the lines grow, `open` from 0 to 1 while the gaps open. */
export function drawSeal(canvas: HTMLCanvasElement, seed: number, state: SealState, drawn = 1, open = state === 'ok' ? 0 : 1) {
  const x = canvas.getContext('2d');
  const width = canvas.clientWidth;
  if (!x || !width) return;
  const scale = window.devicePixelRatio || 1;
  canvas.width = canvas.height = Math.round(width * scale);
  x.setTransform(scale, 0, 0, scale, 0, 0);
  const style = getComputedStyle(canvas);
  const colour = (name: string) => style.getPropertyValue(name).trim();
  const ink = colour('--text');
  const centre = width / 2;
  const R = width * 0.49;
  x.lineWidth = 0.8;

  if (state === 'off') {
    x.strokeStyle = ink;
    x.globalAlpha = 0.45;
    for (let k = 0; k < 3; k++) {
      x.beginPath();
      x.arc(centre, centre, R * (0.35 + k * 0.24), 0, 7);
      x.stroke();
    }
    x.globalAlpha = 1;
    return;
  }

  let value = seed * 9973 + 17;
  const random = () => (value = (value * 16807 + 11) % 2147483647) / 2147483647;
  random();
  random();
  const n1 = 6 + ((random() * 6) | 0);
  const n2 = n1 * 2 + ((random() * 5) | 0);
  const a1 = 0.11 + random() * 0.1;
  const a2 = 0.05 + random() * 0.06;
  const twist = random() * 6;
  const warn = state === 'weak' ? colour('--warn') : colour('--danger');

  for (let k = 0; k < 13; k++) {
    const q = k / 12;
    const last = (200 * Math.max(0, Math.min(1, drawn * 1.6 - q * 0.6))) | 0;
    x.strokeStyle = state !== 'ok' ? warn : k % 3 ? ink : colour('--accent-hover');
    x.beginPath();
    let pen = false;
    for (let i = 0; i <= last; i++) {
      if (Math.abs(((i + k * 7 + 25) % 50) - 31.5) < 7 * open) {
        pen = false;
        continue;
      }
      const a = (i / 200 + k * 0.03) * 6.28319;
      const z = (0.24 + 0.72 * q) * (1 + a1 * Math.sin(n1 * a + q * twist * 2) * (1 - q * 0.35) + a2 * Math.sin(n2 * a - q * 7)) * 0.82;
      const px = centre + Math.cos(a) * z * R;
      const py = centre + Math.sin(a) * z * R;
      if (pen) x.lineTo(px, py);
      else x.moveTo(px, py);
      pen = true;
    }
    x.stroke();
  }

  if (drawn < 1 || state === 'weak' || (state === 'ok' && open > 0)) return;
  x.fillStyle = colour('--page');
  x.beginPath();
  x.arc(centre, centre, R * 0.36, 0, 7);
  x.fill();
  x.strokeStyle = state === 'bad' ? warn : ink;
  x.lineWidth = 2.6;
  x.lineCap = x.lineJoin = 'round';
  const line = (...points: number[][]) => {
    x.beginPath();
    points.forEach(([px, py], i) => x[i ? 'lineTo' : 'moveTo'](centre + R * px, centre + R * py));
    x.stroke();
  };
  if (state === 'bad') {
    line([-0.15, -0.15], [0.15, 0.15]);
    line([0.15, -0.15], [-0.15, 0.15]);
  } else line([-0.16, 0], [-0.03, 0.13], [0.18, -0.13]);
}
