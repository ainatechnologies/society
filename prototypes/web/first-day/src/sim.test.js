import test from 'node:test';
import assert from 'node:assert/strict';
import { balance, citizens, create, key, load, rng, routine } from './sim.ts';
import { cafe, home, homeStart, isInside } from './lane.ts';

test('legacy saves retain progress and enter the new map at a playable location', () => {
  const old = { ...create('Ayar', 'local').view(), version:1, position:{x:7.8,z:-8.3}, heardFamily:true, relationships:{'cit-1':2} };
  globalThis.localStorage = { getItem: name => name===key?JSON.stringify(old):null };
  try {
    const view=load().view();
    assert.equal(view.version,2);
    assert.deepEqual(view.position,homeStart);
    assert.equal(view.heardFamily,true);
    assert.equal(view.relationships['cit-1'],2);
    assert.equal(balance(view),1600);
    for(const [i,room] of [home,cafe].entries())
      assert.ok(['home','work','stroll'].every(activity=>isInside(room,citizens[i][activity])));
  } finally { delete globalThis.localStorage; }
});

test('commands validate funds and apply a balanced, once-per-day shift', () => {
  const s = create('Ayar', 'apprentice');
  assert.equal(s.dispatch({type:'EatMeal',item:'meal'}), false);
  assert.equal(s.dispatch({type:'CompleteShift'}), false);
  assert.equal(s.dispatch({type:'ApplyForJob',business:'biz-1'}), true);
  assert.equal(s.dispatch({type:'CompleteShift'}), true);
  assert.equal(s.dispatch({type:'ApplyForJob',business:'biz-1'}), false);
  assert.equal(s.dispatch({type:'EatMeal',item:'meal'}), true);
  const view = s.view();
  assert.equal(balance(view), 3000);
  assert.equal(balance(view,'acct-0')+balance(view,'acct-2')+balance(view,'acct-3'), 0);
  assert.equal(view.relationships['cit-2'], 3);
});

test('save round trip preserves identity, ledger and relationships without storage', () => {
  const s = create('Zaral', 'local');
  s.dispatch({type:'BuyGroceries',item:'tea'});
  s.save();
  const restored = load().view();
  assert.equal(restored.name, 'Zaral');
  assert.equal(balance(restored), 600);
  assert.equal(restored.relationships['cit-2'], 1);
});

test('seeded variation, capped delta and hourly routine transitions', () => {
  const a = rng(197), b = rng(197);
  assert.deepEqual([a(), a(), a()], [b(), b(), b()]);
  const s = create('Zaral', 'local'), start = s.view().time;
  s.advance(10);
  assert.ok(Math.abs(s.view().time - start - 1/600) < 1e-9);
  assert.equal(s.view().tick, 8);
  const c = citizens.find(c => c.id === 'cit-3');
  assert.equal(routine(c, 8).activity, 'at home');
  assert.equal(routine(c, 9).activity, 'at work');
  assert.equal(routine(c, 11).activity, 'on a break');
});
