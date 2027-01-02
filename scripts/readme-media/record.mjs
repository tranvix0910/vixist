// Records the README GIFs from the real frontend with its mock backend (sample data).
//
//   cd crates/app && npm run dev -- --port 5199 &
//   node scripts/readme-media/record.mjs http://localhost:5199 [name ...]
//
// Needs Playwright with Chromium (resolvable from here or through NODE_PATH), ffmpeg and a
// running dev server. Writes assets/media/<name>.gif. The banner and the terminal are HTML
// pages in this folder; the terminal replays captured output of the real `vx` binary.

import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "../../assets/media");
const [base = "http://localhost:5199", ...only] = process.argv.slice(2);
mkdirSync(out, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PARK = [700, 785]; // just below the app window
const FRAME = 70; // ms; GIF delays are whole 10 ms steps

/** Mouse driver that glides, with a visible cursor (headless Chromium draws none). */
function driver(page, frame, tick) {
  let at = PARK;
  const move = (x, y) => Promise.all([page.mouse.move(x, y), page.evaluate(([x, y]) => window.moveCursor(x, y), [x, y])]);
  const glide = async (x, y, ms = 420) => {
    const [x0, y0] = at;
    const n = Math.max(3, Math.round(ms / FRAME));
    for (let i = 1; i <= n; i++) {
      const t = i / n;
      const e = t < 0.5 ? 2 * t * t : 1 - (2 - 2 * t) ** 2 / 2;
      await move(x0 + (x - x0) * e, y0 + (y - y0) * e);
      await tick(FRAME);
    }
    at = [x, y];
  };
  const center = async (loc, fx = 0.5, fy = 0.5) => {
    const b = await loc.boundingBox();
    return [b.x + b.width * fx, b.y + b.height * fy];
  };
  return {
    page,
    f: frame,
    wait: tick,
    over: async (loc, fx, fy, ms) => glide(...(await center(loc, fx, fy)), ms),
    click: async (loc, fx, fy, opts) => {
      await glide(...(await center(loc, fx, fy)));
      await tick(FRAME * 2);
      await page.mouse.down(opts);
      await tick(FRAME);
      await page.mouse.up(opts);
    },
    park: () => glide(...PARK, 300),
  };
}

const nav = (f, name) => f.locator(".sidebar .item", { hasText: name });

const scenes = {
  overview: {
    scanned: false,
    async run({ f, click, over, wait, park }) {
      await wait(700);
      await click(f.locator("button.scan"));
      await wait(3000);
      await click(f.getByRole("radio", { name: "90d" }));
      await wait(900);
      const chart = f.getByRole("slider");
      await over(chart, 0.35, 0.4);
      await over(chart, 0.85, 0.4, 1100);
      await wait(700);
      await park();
      await wait(1300);
    },
  },
  clean: {
    async run({ f, click, wait, park }) {
      await wait(800);
      await click(f.locator(".reclaim"));
      await wait(1900);
      await click(f.locator("footer button.primary"));
      await park();
      await wait(3900);
      await click(f.getByRole("button", { name: "Done" }));
      await park();
      await wait(1800);
    },
  },
  projects: {
    start: "Projects",
    async run({ f, page, click, wait, park }) {
      const box = (i) => f.locator('.row:not(.head) input[type="checkbox"]').nth(i);
      await wait(700);
      await click(box(1));
      await wait(450);
      await click(box(2));
      await wait(450);
      await page.keyboard.down("Shift");
      await click(box(8));
      await page.keyboard.up("Shift");
      await wait(1300);
      await click(f.getByRole("button", { name: "Clear selection" }));
      await click(f.locator('input[type="search"]'));
      for (const c of "infra") {
        await page.keyboard.type(c);
        await wait(130);
      }
      await wait(1000);
      await click(f.locator('.row.head input[type="checkbox"]'));
      await park();
      await wait(1700);
    },
  },
  history: {
    async run({ f, click, over, wait, park }) {
      const r = (name) => f.getByRole("radio", { name, exact: true });
      await f.locator(".panels").evaluate((el) => (el.closest(".scroll, main") ?? el.parentElement).scrollBy(0, 250));
      await wait(500);
      await click(r("90d"));
      await wait(1100);
      await click(r("1y"));
      await wait(1200);
      await over(f.getByRole("slider"), 0.3, 0.6);
      await over(f.getByRole("slider"), 0.75, 0.6, 1000);
      await wait(500);
      await click(r("Change"));
      await wait(1500);
      await click(r("Usage"));
      const legend = f.locator(".legend button");
      for (const i of [0, 2, 4]) {
        await over(legend.nth(i), 0.4, 0.5, 380);
        await wait(600);
      }
      await park();
      await wait(1000);
    },
  },
  treemap: {
    start: "Treemap",
    async run({ f, click, wait, park }) {
      const tile = (i) => f.locator('[role="treeitem"]').nth(i);
      await wait(900);
      await click(tile(0), 0.5, 0.03);
      await wait(1500);
      await click(tile(1));
      await wait(1900);
      await click(f.getByRole("button", { name: "Close details" }));
      await wait(500);
      await click(f.locator(".crumb").first());
      await park();
      await wait(1500);
    },
  },
  packages: {
    start: "Packages",
    async run({ f, click, wait, park }) {
      await wait(700);
      await click(f.getByRole("tab", { name: /Updates/ }));
      await wait(800);
      await click(f.getByRole("button", { name: "Update eslint" }));
      await wait(1300);
      await click(f.locator("footer button.primary"));
      await click(f.getByRole("button", { name: /^Activity/ }));
      await park();
      await wait(4200);
      await click(f.getByRole("button", { name: "Close activity" }));
      await wait(400);
      await park();
      await wait(1100);
    },
  },
};

/**
 * Frame-by-frame recorder on a virtual clock, so motion is even however slow screenshots are.
 * `tick(ms)` advances timers, requestAnimationFrame and CSS animations, saving every frame.
 */
async function recorder(page, dir) {
  const cdp = await page.context().newCDPSession(page);
  const frames = [];
  let last;
  await page.clock.pauseAt(await page.evaluate(() => Date.now() + 50));
  const advance = (ms) => {
    for (const a of document.getAnimations()) {
      if (a.playState === "running") a.pause();
      if (a.playState !== "paused") continue;
      a.currentTime = (a.currentTime ?? 0) + ms;
      if (a.currentTime >= a.effect.getComputedTiming().endTime) a.finish();
    }
  };
  const tick = async (ms) => {
    for (let left = ms; left > 0; left -= FRAME) {
      await page.clock.runFor(FRAME);
      for (const f of page.frames()) await f.evaluate(advance, FRAME);
      const { data } = await cdp.send("Page.captureScreenshot", { format: "png", optimizeForSpeed: true });
      if (data === last) frames.at(-1).n++;
      else {
        const file = join(dir, `${String(frames.length).padStart(4, "0")}.png`);
        writeFileSync(file, Buffer.from(data, "base64"));
        frames.push({ file, n: 1 });
        last = data;
      }
    }
  };
  const save = () => {
    const list = frames.map(({ file, n }) => `file '${file}'\nduration ${((n * FRAME) / 1000).toFixed(3)}\n`);
    writeFileSync(join(dir, "list.txt"), `${list.join("")}file '${frames.at(-1).file}'\n`);
    return frames.length;
  };
  return { tick, save };
}

function encode(dir, name) {
  const gif = join(out, `${name}.gif`);
  execFileSync("ffmpeg", [
    "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", join(dir, "list.txt"), "-filter_complex",
    "split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle",
    "-fps_mode", "vfr", gif,
  ]);
  return gif;
}

const browser = await chromium.launch();
async function record(name, page, action) {
  const dir = mkdtempSync(join(tmpdir(), "vixist-media-"));
  try {
    const { tick, save } = await recorder(page, dir);
    await action(tick);
    const n = save();
    encode(dir, name);
    console.log(name, n, "frames");
  } finally {
    rmSync(dir, { recursive: true });
    await page.close();
  }
}

const wanted = (n) => !only.length || only.includes(n);
for (const [name, scene] of Object.entries(scenes)) {
  if (!wanted(name)) continue;
  const page = await browser.newPage({ viewport: { width: 1240, height: 810 }, deviceScaleFactor: 1.25, colorScheme: "dark" });
  page.setDefaultTimeout(15000);
  await page.clock.install();
  // Same origin as the app: a cross-origin iframe is painted at the wrong display scale.
  await page.route(`${base}/__stage/*`, (r) => r.fulfill({ path: join(here, new URL(r.request().url()).pathname.slice(9)) }));
  await page.goto(`${base}/__stage/stage.html?src=${encodeURIComponent(`${base}/?demo=1`)}`);
  const f = page.frameLocator("iframe");
  await f.locator(".sidebar .item").first().waitFor();
  if (scene.scanned !== false) {
    await f.locator("button.scan").click();
    await sleep(6000);
  }
  if (scene.start) await nav(f, scene.start).click();
  await page.mouse.move(...PARK);
  await sleep(700);
  await record(name, page, (tick) => scene.run(driver(page, f, tick)));
}

// Pages that animate on their own expose window.duration (ms) and start on window.play().
for (const [name, viewport, deviceScaleFactor] of [
  ["banner", { width: 1280, height: 420 }, 1],
  ["cli", { width: 1240, height: 560 }, 1.25],
]) {
  if (!wanted(name)) continue;
  const page = await browser.newPage({ viewport, deviceScaleFactor });
  await page.clock.install();
  await page.goto(String(pathToFileURL(join(here, `${name}.html`))));
  await page.evaluate(() => document.fonts.ready);
  await record(name, page, async (tick) => {
    await page.evaluate(() => void window.play());
    await tick(await page.evaluate(() => window.duration));
  });
}

// Link preview image for the repository settings (Settings > General > Social preview).
if (wanted("social")) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 640 } });
  await page.goto(String(pathToFileURL(join(here, "banner.html"))));
  await page.evaluate(() => document.fonts.ready.then(() => window.draw(0)));
  await page.screenshot({ path: join(out, "social-preview.png") });
}
await browser.close();
