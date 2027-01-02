// Dithered backdrop shared by the README media pages. Same 4 x 4 ordered dither as the app.
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + 0.5) / 16);
const lit = (x, y, density) => density >= 1 || BAYER[(y & 3) * 4 + (x & 3)] < density;

/** Size `canvas` to its box at the display scale; returns a context in CSS px. */
function surface(canvas) {
  const dpr = devicePixelRatio;
  canvas.width = Math.round(canvas.clientWidth * dpr);
  canvas.height = Math.round(canvas.clientHeight * dpr);
  const ctx = canvas.getContext("2d");
  ctx.scale(dpr, dpr);
  return ctx;
}

/** Orange cells piled along the bottom edge that thin out toward the top. */
function backdrop(canvas) {
  const ctx = surface(canvas);
  const [w, h] = [canvas.clientWidth, canvas.clientHeight];
  const PITCH = 8;
  ctx.fillStyle = "#161618";
  ctx.fillRect(0, 0, w, h);
  const rows = Math.ceil(h / PITCH);
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x * PITCH < w; x++) {
      const t = x / (w / PITCH);
      const top = 0.5 + 0.16 * Math.sin(t * 5.2 + 0.6) + 0.07 * Math.sin(t * 13);
      const d = (y / rows - top) / (1 - top);
      if (d <= 0 || !lit(x, y, d * 0.95)) continue;
      ctx.fillStyle = d > 0.72 ? "#c2461e" : d > 0.4 ? "#7d3219" : "#43241a";
      ctx.fillRect(x * PITCH, y * PITCH, PITCH - 2, PITCH - 2);
    }
  }
}
