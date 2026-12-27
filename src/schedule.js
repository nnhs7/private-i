const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const MIN_BLOCK = 2 * MINUTE;
const SHORT = 10 * MINUTE;
const SPLIT = 30 * MINUTE;
const HOUR_PX = 120;
const FOLD_PX = 38;

function group(items) {
  const byName = new Map();
  for (const i of items) {
    const t = byName.get(i.name) ?? { name: i.name, icon: i.icon, ms: 0 };
    t.ms += i.ms;
    byName.set(i.name, t);
  }
  return {
    a: items[0].a, b: items.at(-1).b, ms: items.reduce((sum, i) => sum + i.ms, 0), items,
    top: [...byName.values()].sort((x, y) => y.ms - x.ms),
  };
}

function merge(blocks, start, end) {
  const out = [];
  for (const blk of blocks) {
    const last = out.at(-1);
    const a = Math.max(blk.a, last?.b ?? start);
    const b = Math.min(blk.b, end);
    if (last?.name === blk.name && b > a && a - last.b < SHORT) last.b = b;
    else if (b - a >= MIN_BLOCK) out.push({ ...blk, a, b });
  }
  return out.map((i) => ({ ...i, ms: i.b - i.a }));
}

function fold(blocks) {
  const out = [];
  let short = [];
  const flush = () => {
    if (new Set(short.map((i) => i.name)).size > 1) out.push(group(short));
    else out.push(...short);
    short = [];
  };
  for (const blk of blocks) {
    if (short.length && blk.a - short.at(-1).b >= SPLIT) flush();
    if (blk.ms < SHORT) short.push(blk);
    else {
      flush();
      out.push(blk);
    }
  }
  flush();
  return out;
}

export function schedule(blocks, start, end, now) {
  const items = fold(merge(blocks, start, end));
  const px = (ms) => (ms / HOUR) * HOUR_PX;
  const hourOf = (t) => Math.floor((t - start) / HOUR);
  const used = new Set(now === null ? [] : [hourOf(now)]);
  for (const i of items) for (let k = hourOf(i.a); k <= hourOf(i.b - 1); k++) used.add(k);

  const hours = [];
  const gaps = [];
  const top = new Map();
  let y = 0;
  let prev = null;
  for (const k of [...used].sort((a, b) => a - b)) {
    if (prev !== null && k > prev + 1) {
      gaps.push({ gap: true, a: start + (prev + 1) * HOUR, b: start + k * HOUR, y });
      y += FOLD_PX;
    }
    top.set(k, y);
    hours.push({ t: start + k * HOUR, y });
    y += HOUR_PX;
    prev = k;
  }
  const at = (t) => top.get(hourOf(t)) + px((t - start) % HOUR);
  const placed = items.map((i) => ({ ...i, y: at(i.a), h: px(i.b - i.a) }));
  const nowY = now === null ? null : at(now);
  return {
    hours,
    items: [...placed, ...gaps].sort((p, q) => p.y - q.y),
    now: nowY,
    height: Math.max(nowY ?? 0, ...placed.map((i) => i.y + i.h)),
  };
}
