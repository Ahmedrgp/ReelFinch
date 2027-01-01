import assert from "node:assert/strict";
import test from "node:test";
import { createTraySizer } from "./traySizer.ts";

const tick = () => new Promise((r) => setImmediate(r));

function lab(answers = []) {
  const log = { asked: [], notices: [] };
  const sizer = createTraySizer({
    resize: (h) => {
      log.asked.push(h);
      const next = answers.length > 0 ? answers.shift() : true;
      return next instanceof Error ? Promise.reject(next) : Promise.resolve(next);
    },
    onFailed: (failed) => log.notices.push(failed),
    wait: tick,
  });
  return { ...log, sizer };
}
const refused = () => new Error("refused");

test("identical measurements ask once, and an empty measurement never asks", async () => {
  const { sizer, asked } = lab();
  for (const h of [0, 436, 436, 436, 508, 508]) await sizer.fit(h);
  assert.deepEqual(asked, [436, 508]);
});

test("one refusal is retried without showing a notice", async () => {
  const { sizer, asked, notices } = lab([refused(), true]);
  await sizer.fit(666);
  assert.deepEqual(asked, [666, 666]);
  assert.deepEqual(notices, [false]);
});

test("a lasting refusal shows one notice, stops asking, and clears after a retry", async () => {
  const { sizer, asked, notices } = lab([refused(), refused()]);
  await sizer.fit(666);
  for (let i = 0; i < 10; i += 1) await sizer.fit(666);
  assert.equal(asked.length, 2);
  assert.deepEqual(notices, [true]);
  await sizer.restart(666);
  assert.equal(asked.length, 3);
  assert.deepEqual(notices, [true, false]);
});

test("a closed window is not a failure and is measured again on the next opening", async () => {
  const { sizer, asked, notices } = lab([false]);
  await sizer.fit(508);
  assert.deepEqual(notices, []);
  await sizer.fit(508);
  assert.deepEqual(asked, [508, 508]);
  assert.deepEqual(notices, [false]);
});

test("a late answer from an earlier opening changes nothing", async () => {
  const pending = [];
  const notices = [];
  const sizer = createTraySizer({
    resize: () => new Promise((ok, no) => pending.push({ ok, no })),
    onFailed: (failed) => notices.push(failed),
    wait: tick,
  });
  const first = sizer.fit(666);
  const second = sizer.restart(666);
  pending[0].no(refused());
  await first;
  assert.equal(pending.length, 2, "the stale refusal must not be retried");
  pending[1].ok(true);
  await second;
  assert.deepEqual(notices, [false]);

  const last = sizer.fit(700);
  sizer.stop();
  pending[2].no(refused());
  await last;
  assert.deepEqual(notices, [false]);
});
