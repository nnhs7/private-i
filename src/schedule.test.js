import test from 'node:test';
import assert from 'node:assert/strict';
import { schedule } from './schedule.js';

const M = 60e3;
const blk = (name, a, b) => ({ name, a: a * M, b: b * M });
const run = (blocks, now = null) => schedule(blocks, 0, 1440 * M, now);
const shape = ({ items }) => items.map((i) => (i.gap ? `gap ${i.a / M}-${i.b / M}` : i.items ? `${i.items.length} short ${i.ms / M}` : i.name));

test('two or more short blocks in a row become one group', () => {
  assert.deepEqual(shape(run([blk('a', 0, 60), blk('b', 60, 65), blk('c', 65, 74), blk('b', 74, 77), blk('d', 77, 87)])), ['a', '3 short 17', 'd']);
});

test('a single short block stays as it is', () => {
  assert.deepEqual(shape(run([blk('a', 0, 60), blk('b', 60, 65), blk('c', 65, 90)])), ['a', 'b', 'c']);
});

test('short blocks of one activity are not grouped', () => {
  assert.deepEqual(shape(run([blk('a', 0, 60), blk('b', 60, 65), blk('b', 76, 81)])), ['a', 'b', 'b']);
});

test('half an hour without activity splits a group', () => {
  assert.deepEqual(shape(run([blk('a', 0, 5), blk('b', 5, 9), blk('c', 39, 44), blk('d', 44, 49)])), ['2 short 9', '2 short 10']);
});

test('a group sums each name, longest first', () => {
  const [g] = run([blk('a', 0, 5), blk('b', 5, 14), blk('a', 14, 20), blk('c', 20, 22)]).items;
  assert.deepEqual(g.top.map((t) => [t.name, t.ms / M]), [['a', 11], ['b', 9], ['c', 2]]);
  assert.deepEqual([g.a, g.b], [0, 22 * M]);
});

test('an interruption under two minutes does not split an activity', () => {
  const { items } = run([blk('a', 0, 60), blk('b', 60, 61), blk('a', 61, 180)]);
  assert.deepEqual(items.map((i) => [i.name, i.a / M, i.b / M]), [['a', 0, 180]]);
});

test('overlaps are clamped', () => {
  const { items } = run([blk('a', 0, 60), blk('c', 50, 80), blk('a', 55, 70)]);
  assert.deepEqual(items.map((i) => [i.name, i.a / M, i.b / M]), [['a', 0, 60], ['c', 60, 80]]);
});

test('equal time has equal height and position follows the clock', () => {
  const { items, height } = run([blk('a', 30, 210), blk('b', 210, 240), blk('c', 270, 300)]);
  assert.deepEqual(items.map((i) => [i.y, i.h]), [[60, 360], [420, 60], [540, 60]]);
  assert.equal(height, 600);
});

test('only whole empty hours are folded', () => {
  const day = run([blk('a', 0, 60), blk('b', 150, 180), blk('c', 600, 660)]);
  assert.deepEqual(shape(day), ['a', 'gap 60-120', 'b', 'gap 180-600', 'c']);
  assert.deepEqual(day.hours.map((h) => [h.t / M, h.y]), [[0, 0], [120, 158], [600, 316]]);
});

test('today reaches the current time', () => {
  const day = run([blk('a', 0, 60)], 210 * M);
  assert.deepEqual(shape(day), ['a', 'gap 60-180']);
  assert.deepEqual([day.now, day.height], [218, 218]);
  assert.equal(run([blk('a', 0, 60)]).now, null);
  assert.deepEqual(run([]), { hours: [], items: [], now: null, height: 0 });
});
