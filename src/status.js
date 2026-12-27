const SELF = 'privatei.exe';
const TOUCH_MS = 90_000;

export const appName = (process) => process.replace(/\.exe$/i, '');

export function dur(ms) {
  const m = Math.round(ms / 60_000);
  if (m < 1) return `${Math.round(ms / 1000)}초`;
  const h = Math.floor(m / 60);
  return [h && `${h}시간`, m % 60 && `${m % 60}분`].filter(Boolean).join(' ');
}

const minutes = (ms) => dur(Math.max(ms, 60_000));
const ended = (ms) => `${minutes(ms)}이에요.`;

function objectParticle(name) {
  const code = name.charCodeAt(name.length - 1) - 0xac00;
  if (code < 0 || code > 11171) return null;
  return code % 28 ? '을' : '를';
}

function lastRun(segments) {
  const last = segments.at(-1);
  if (!last) return null;
  const run = { process: last.process, is_away: last.is_away, start: last.start_ms, end: last.end_ms, before: segments.length - 1 };
  while (run.before > 0) {
    const p = segments[run.before - 1];
    const same = p.is_away === run.is_away && (run.is_away || p.process === run.process);
    if (!same || run.start - p.end_ms > TOUCH_MS) break;
    run.start = p.start_ms;
    run.before--;
  }
  return run;
}

function recording(segments, now) {
  const run = lastRun(segments);
  if (!run || now - run.end > TOUCH_MS) return '';
  if (run.process !== SELF) return ` 지금은 ${appName(run.process)}, ${minutes(now - run.start)}째예요.`;
  const prev = lastRun(segments.slice(0, run.before));
  if (!prev || prev.is_away || run.start - prev.end > TOUCH_MS) return '';
  return ` 방금까지 ${appName(prev.process)}, ${minutes(prev.end - prev.start)} 썼어요.`;
}

function summary(day, topics) {
  if (!day?.segments.length) return '이날은 기록이 없어요.';
  const top = topics.filter((t) => t.name !== '기타').sort((a, b) => b.ms - a.ms)[0];
  if (top) {
    const particle = objectParticle(top.name);
    return particle ? `${top.name}${particle} 가장 오래 했어요. ${ended(top.ms)}` : `가장 오래 한 건 ${top.name}, ${ended(top.ms)}`;
  }
  const app = day.apps.find((a) => a.name !== SELF);
  return app ? `가장 오래 쓴 앱은 ${appName(app.name)}, ${ended(app.ms)}` : '이날은 기록이 없어요.';
}

export function status({ isToday, now, paused, day, topics }) {
  if (topics?.state === 'running') {
    const [done, total] = topics.progress ?? [0, 0];
    return { state: 'sort', text: total ? `기록을 정리하고 있어요. ${total}개 중 ${done}개 했어요.` : 'AI 모델을 불러오고 있어요.' };
  }
  if (!isToday) return { state: 'summary', text: summary(day, topics?.topics ?? []) };
  if (paused) return { state: 'away', text: '기록을 멈췄어요.' };
  const segments = day?.segments ?? [];
  const run = lastRun(segments);
  if (run?.is_away && now - run.end <= TOUCH_MS) return { state: 'away', text: `자리 비움, ${minutes(now - run.start)}째예요.` };
  const d = new Date(now);
  if (d.getHours() < 5) return { state: 'late', text: `새벽 ${d.getHours()}시 ${d.getMinutes()}분이에요. 오늘은 ${minutes(day?.active_ms ?? 0)} 썼어요.` };
  return { state: 'record', text: `기록하고 있어요.${recording(segments, now)}` };
}
