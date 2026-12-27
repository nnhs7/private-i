<script>
  import Sprite from './Sprite.svelte';

  const W = 360, H = 104, DESK = 86;
  let { state, text, theme } = $props();

  function paint(canvas) {
    const g = canvas.getContext('2d');
    const css = getComputedStyle(document.documentElement);
    const v = (name) => css.getPropertyValue(name).trim();
    const r = (x, y, w, h, c) => { g.fillStyle = c; g.fillRect(x, y, w, h); };
    const { dark, sky } = theme;

    r(0, 0, W, H, v('--panel'));
    for (let x = 0; x < W; x += 12) r(x, 0, 1, H, v('--line') + '66');

    r(118, 6, 228, 72, v('--line'));
    for (let y = 0; y < 66; y++) {
      const q = y / 33, i = Math.min(1, Math.floor(q));
      for (let x = 0; x < 222; x++) {
        const threshold = [[0, 2], [3, 1]][y & 1][x & 1] / 4 + 0.12;
        r(121 + x, 9 + y, 1, 1, sky[q - i > threshold ? i + 1 : i]);
      }
    }
    const moon = dark ? '#ffe9b8' : '#ffffff';
    r(300, 16, 14, 14, moon);
    r(299, 18, 16, 10, moon);

    let seed = 7;
    const random = () => (seed = (seed * 73 + 41) % 997) / 997;
    for (const near of [false, true]) {
      const wall = dark ? (near ? '#191338' : '#33265f') : near ? '#6b7fae' : '#93a6c9';
      for (let x = 121; x < 343; ) {
        const w = 10 + Math.floor(random() * 16);
        const h = (near ? 12 : 24) + Math.floor(random() * 24);
        const shown = Math.min(w, 343 - x);
        r(x, 75 - h, shown, h, wall);
        for (let wy = 78 - h; (near || dark) && wy < 73; wy += 4)
          for (let wx = x + 2; wx < x + shown - 2; wx += 4)
            if (random() < 0.35) r(wx, wy, 2, 2, dark ? '#ffcf70' : '#e8f0ff');
        x += w;
      }
    }
    r(194, 6, 3, 72, v('--line'));
    r(270, 6, 3, 72, v('--line'));
    r(114, 78, 236, 4, v('--muted'));

    r(6, 34, 36, 3, v('--muted'));
    let shelf = 8;
    for (const [c, w, h] of [['#ff6b78', 4, 14], ['#58b1f0', 5, 17], ['#ffd45e', 3, 12], ['#8f86ff', 5, 15]]) {
      r(shelf, 34 - h, w, h, c);
      shelf += w + 1;
    }
    r(31, 27, 8, 7, '#e8ebf7');
    r(33, 20, 2, 7, '#4fc1a6');
    r(30, 18, 4, 4, '#4fc1a6');
    r(35, 16, 4, 5, '#4fc1a6');

    r(0, DESK, W, H - DESK, '#6a4038');
    r(0, DESK, W, 2, '#b07c62');
    r(0, H - 3, W, 3, '#4a2a28');

    r(8, 58, 22, 4, v('--accent'));
    r(5, 62, 28, 8, v('--accent'));
    r(18, 70, 2, 14, '#241a3a');
    r(12, 84, 14, 2, '#241a3a');
    for (let y = 70; y < DESK; y++) {
      const spread = Math.floor((y - 70) * 0.8);
      r(5 - spread, y, 28 + spread * 2, 1, v('--accent') + '33');
    }
    r(101, 79, 9, 7, '#e2485a');
    r(110, 81, 2, 3, '#e2485a');
  }
</script>

<section class="room">
  <canvas width={W} height={H} {@attach paint} aria-hidden="true"></canvas>
  <div class="who"><Sprite {state} /></div>
  <p class="say" role="status">{text}</p>
</section>

<style>
  .room { position: relative; overflow: hidden; }
  canvas { display: block; width: 100%; image-rendering: pixelated; }
  .who { position: absolute; left: 11.1%; top: 17.3%; width: 20%; height: 65.4%; overflow: hidden; }
  .say {
    position: absolute; left: 35%; right: 3%; bottom: 6%; margin: 0; padding: 0.75rem 1.1rem;
    display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden; overflow-wrap: anywhere;
    background: var(--bg); border: 3px solid var(--text); font: 1.1rem/1.6 Galmuri, sans-serif; word-break: keep-all;
  }
</style>
