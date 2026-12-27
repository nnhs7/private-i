import test from 'node:test';
import assert from 'node:assert/strict';
import { status, dur } from './status.js';

const M = 60e3, H = 3600e3;
const at = (h, m = 0) => new Date(2026, 11, 24, h, m).getTime();
const seg = (process, a, b, is_away = false) => ({ process, start_ms: a, end_ms: b, domain: null, is_away });
const day = (segments, extra = {}) => ({ segments, apps: [], domains: [], active_ms: 7 * H + 15 * M, away_ms: 0, ...extra });
const now = at(14, 24);
const base = { isToday: true, now, paused: false, day: day([seg('Code.exe', at(14), now)]), topics: { state: 'today', progress: null, topics: [] } };
const is = (o, state, text) => assert.deepEqual(status({ ...base, ...o }), { state, text });

test('recording names the app in front and how long it has been there', () => {
  is({}, 'record', '기록하고 있어요. 지금은 Code, 24분째예요.');
});

test('back-to-back segments of one app count as one run', () => {
  is({ day: day([seg('chrome.exe', at(14), at(14, 10)), seg('chrome.exe', at(14, 10), now)]) }, 'record', '기록하고 있어요. 지금은 chrome, 24분째예요.');
});

test('looking at Private I talks about the app before it', () => {
  is({ day: day([seg('Code.exe', at(13, 59), at(14, 23)), seg('privatei.exe', at(14, 23), now)]) }, 'record', '기록하고 있어요. 방금까지 Code, 24분 썼어요.');
});

test('today with no records or only Private I just says it is recording', () => {
  is({ day: day([]) }, 'record', '기록하고 있어요.');
  is({ day: day([seg('privatei.exe', at(14), now)]) }, 'record', '기록하고 있어요.');
  is({ day: null }, 'record', '기록하고 있어요.');
});

test('an app that ended long ago is not called current', () => {
  is({ day: day([seg('Code.exe', at(9), at(10))]) }, 'record', '기록하고 있어요.');
  is({ day: day([seg('Code.exe', at(9), at(10)), seg('LockApp.exe', at(10), at(14, 23), true), seg('privatei.exe', at(14, 23), now)]) }, 'record', '기록하고 있어요.');
});

test('away', () => {
  is({ day: day([seg('Code.exe', at(13), at(14, 6)), seg('Code.exe', at(14, 6), now, true)]) }, 'away', '자리 비움, 18분째예요.');
});

test('late night uses the total of the day being shown', () => {
  const t = at(2, 14);
  is({ now: t, day: day([seg('Code.exe', at(1), t)]) }, 'late', '새벽 2시 14분이에요. 오늘은 7시간 15분 썼어요.');
  is({ now: at(0, 0), day: day([]) }, 'late', '새벽 0시 0분이에요. 오늘은 7시간 15분 썼어요.');
  assert.equal(status({ ...base, now: at(5), day: day([]) }).state, 'record');
});

test('grouping wins over pause, pause over away, away over late', () => {
  const t = at(2);
  const away = day([seg('Code.exe', at(1), t, true)]);
  is({ now: t, paused: true, day: away, topics: { state: 'running', progress: [12, 28], topics: [] } }, 'sort', '기록을 정리하고 있어요. 28개 중 12개 했어요.');
  is({ topics: { state: 'running', progress: null, topics: [] } }, 'sort', 'AI 모델을 불러오고 있어요.');
  is({ now: t, paused: true, day: away }, 'away', '기록을 멈췄어요.');
  is({ now: t, day: away }, 'away', '자리 비움, 1시간째예요.');
});

const past = { isToday: false, paused: true };
const topic = (name, ms) => ({ name, ms, detail: '', spans: [] });
const done = (...topics) => ({ state: 'done', progress: null, topics });

test('a past day names the longest topic and skips 기타', () => {
  is({ ...past, topics: done(topic('기타', 9 * H), topic('퍼즐 게임', H), topic('앱 개발', 3 * H + 6 * M)) }, 'summary', '앱 개발을 가장 오래 했어요. 3시간 6분이에요.');
  is({ ...past, topics: done(topic('영상 편집하기', 2 * H)) }, 'summary', '영상 편집하기를 가장 오래 했어요. 2시간이에요.');
});

test('names that do not end in Hangul avoid particles', () => {
  is({ ...past, topics: done(topic('League of Legends', H)) }, 'summary', '가장 오래 한 건 League of Legends, 1시간이에요.');
  is({ ...past, topics: done(topic('유튜브(음악)', H)) }, 'summary', '가장 오래 한 건 유튜브(음악), 1시간이에요.');
});

test('a past day without topics names the longest app, and an empty one says so', () => {
  is({ ...past, day: day([seg('Code.exe', at(9), at(12))], { apps: [{ name: 'privatei.exe', ms: 4 * H }, { name: 'Code.exe', ms: 3 * H + 6 * M }] }) }, 'summary', '가장 오래 쓴 앱은 Code, 3시간 6분이에요.');
  is({ ...past, day: day([]) }, 'summary', '이날은 기록이 없어요.');
});

test('durations', () => {
  assert.deepEqual([20e3, M, H, H + M].map(dur), ['20초', '1분', '1시간', '1시간 1분']);
});
