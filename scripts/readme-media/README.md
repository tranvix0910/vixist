# README media

Everything in `assets/media/` is generated from this folder, so it can be redone when the UI changes. The recordings show the real frontend with its mock backend (`?demo=1`), on a virtual clock that advances 70 ms per frame.

```bash
cd crates/app && npm run dev -- --port 5199 &
node scripts/readme-media/record.mjs http://localhost:5199            # everything
node scripts/readme-media/record.mjs http://localhost:5199 clean cli  # only these
```

You need Playwright with Chromium and `ffmpeg`. If Playwright is installed globally, set `NODE_PATH=$(npm root -g)`.

| File | Use |
| --- | --- |
| `record.mjs` | The scenes, the recorder and the GIF encoder |
| `stage.html` | Backdrop and cursor around the app window |
| `banner.html` | Banner and the social preview image |
| `cli.html` | Terminal that replays captured `vx` output |
| `pixels.js` | Dithered backdrop |
