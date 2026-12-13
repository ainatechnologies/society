export const backgrounds = {
  local: { label: 'Old Quarter local', cash: 1600, outfit: 0x28736a },
  newcomer: { label: 'New to the capital', cash: 2200, outfit: 0x4f66a1 },
  apprentice: { label: 'Market apprentice', cash: 1200, outfit: 0xa65036 },
};
export type Background = keyof typeof backgrounds;
export type Point = { x: number; z: number };
type AccountId = `acct-${number}`;
type CitizenId = `cit-${number}`;
type Kind = 'opening' | 'funding' | 'shift' | 'tea' | 'meal';
type Entry = { id: `tx-${number}`; kind: Kind; from: AccountId; to: AccountId; paisa: number; tick: number };
type State = {
  version: 1; name: string; background: Background; time: number; savedAt: number;
  position: Point; heardFamily: boolean; completed: boolean; ledger: Entry[];
  relationships: Partial<Record<CitizenId, number>>;
};
export type PlayerView = Readonly<Omit<State, 'ledger' | 'position' | 'relationships'> & {
  citizen: 'cit-6'; household: 'hh-1'; business: 'biz-1'; tick: number;
  ledger: ReadonlyArray<Readonly<Entry>>; position: Readonly<Point>; relationships: Readonly<State['relationships']>;
}>;
export type Command =
  | { type: 'Talk'; target: CitizenId; response: 'help' | 'wander' | 'finish' | 'introduce' }
  | { type: 'ApplyForJob'; business: 'biz-1' }
  | { type: 'CompleteShift' }
  | { type: 'BuyGroceries'; item: 'tea' }
  | { type: 'EatMeal'; item: 'meal' };
const homeStart = { x: -7.2, z: 8.8 };
export const key = 'society.first-day.v1';
export const goods = { tea: 1000, meal: 1800 };
const start = 8 + 10 / 60;
const rate = 1 / 30;
const external = 'acct-0', wallet = 'acct-2', cafe = 'acct-3';
export const wage = 3600;

export function rng(seed: number) {
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
}
export function create(name: string, background: Background) {
  const s: State = {
    version: 1, name: name.trim(), background, time: start, savedAt: Date.now(),
    position: { ...homeStart }, heardFamily: false, completed: false,
    ledger: [], relationships: {},
  };
  transfer(s, 'opening', external, wallet, backgrounds[background].cash);
  transfer(s, 'funding', external, cafe, 25000);
  return session(s);
}
export function balance(s: Pick<PlayerView, 'ledger'>, account: AccountId = wallet) {
  return s.ledger.reduce((total, e) => total + (e.to === account ? e.paisa : e.from === account ? -e.paisa : 0), 0);
}
export function formatMoney(paisa: number) {
  const whole = Math.trunc(paisa / 100), fraction = Math.abs(paisa % 100);
  return (paisa < 0 && whole === 0 ? '-' : '') + whole + (fraction ? '.' + String(fraction).padStart(2, '0') : '') + ' SKA';
}
export function clock(t: number) {
  const m = Math.floor(t * 60 + 1e-8) % 1440;
  return String(Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0');
}
export function day(t: number) { return Math.floor(t / 24) + 1; }
export function worked(s: Pick<PlayerView, 'ledger'>) { return s.ledger.some(e => e.kind === 'shift'); }
export function bought(s: Pick<PlayerView, 'ledger'>) { return s.ledger.some(e => e.kind === 'tea' || e.kind === 'meal'); }
export function canWork(s: Pick<PlayerView, 'ledger' | 'time'>) { return balance(s,cafe) >= wage && !s.ledger.some(e => e.kind === 'shift' && day(e.tick) === day(s.time)); }
function adjust(s: State, who: CitizenId, delta: number) {
  s.relationships[who] = Math.max(-5, Math.min(10, (s.relationships[who] ?? 0) + delta));
}
function transfer(s: State, kind: Kind, from: AccountId, to: AccountId, paisa: number) {
  if (!Number.isSafeInteger(paisa) || paisa <= 0 || from === to || (from !== external && balance(s,from) < paisa)) return false;
  s.ledger.push({ id:`tx-${s.ledger.length}`, kind, from, to, paisa, tick:Math.floor(s.time) });
  return true;
}
let memory: string | null = null;
function session(s: State) {
  let applied = false;
  return {
    view(): PlayerView { return { ...s, citizen:'cit-6', household:'hh-1', business:'biz-1', tick:Math.floor(s.time) }; },
    advance(dt: number) { s.time += Math.max(0, Math.min(dt, 0.05)) * rate; },
    move(position: Point) { s.position = position; },
    dispatch(c: Command): boolean {
      switch(c.type) {
        case 'Talk':
          if (c.target === 'cit-1') {
            if ((c.response === 'help' || c.response === 'wander') && !s.heardFamily) {
              s.heardFamily = true; adjust(s,c.target,c.response === 'help' ? 2 : 0); return true;
            }
            if (c.response === 'finish' && s.heardFamily && worked(s) && bought(s) && !s.completed) {
              s.completed = true; adjust(s,c.target,3); return true;
            }
          } else if (c.target !== 'cit-2' && c.response === 'introduce' && !s.relationships[c.target] && citizens.some(n => n.id === c.target)) {
            adjust(s,c.target,1); return true;
          }
          return false;
        case 'ApplyForJob':
          if (applied || c.business !== 'biz-1' || !canWork(s)) return false;
          applied = true; return true;
        case 'CompleteShift':
          if (!applied) return false;
          applied = false;
          if (!transfer(s,'shift',cafe,wallet,wage)) return false;
          adjust(s,'cit-2',2); return true;
        case 'BuyGroceries':
        case 'EatMeal':
          if (!transfer(s,c.item,wallet,cafe,goods[c.item])) return false;
          adjust(s,'cit-2',1); return true;
      }
    },
    save() {
      s.savedAt = Date.now();
      memory = JSON.stringify(s);
      try { localStorage.setItem(key, memory); } catch { /* Session memory stays available. */ }
    },
  };
}
export function load() {
  let raw = memory;
  if (!raw) {
    try { raw = localStorage.getItem(key); } catch { return null; }
  }
  if (!raw) return null;
  try {
    const s = JSON.parse(raw) as State;
    if (s.version !== 1 || typeof s.name !== 'string' || !Object.hasOwn(backgrounds, s.background)
      || !Number.isFinite(s.time) || s.time < start || !Number.isFinite(s.savedAt)
      || !Number.isFinite(s.position?.x) || !Number.isFinite(s.position?.z)
      || !s.ledger?.length || !s.ledger.every(e => Number.isSafeInteger(e.paisa) && e.paisa > 0 && Number.isSafeInteger(e.tick))
      || !s.relationships || typeof s.relationships !== 'object') return null;
    s.time += Math.min(24, Math.max(0, Date.now() - s.savedAt) * rate / 1000);
    return session(s);
  } catch { return null; }
}

export const citizens = [
  { id:'cit-1', name:'Amsara', role:'Family', color:0xbc6e45, skin:0x996444, home:{x:-9.5,z:8.6}, work:{x:-9,z:8.6}, stroll:{x:-7.8,z:7},
    breaks:[9,12,15], line:'A home feels bigger when someone comes back with a story.' },
  { id:'cit-2', name:'Sairun', role:'Canal Café owner', color:0x286961, skin:0xb07950, home:{x:6.5,z:-8.4}, work:{x:7.8,z:-8.3}, stroll:{x:6.8,z:-7.2},
    breaks:[8,13,18], line:'The first kettle is always the best. After that, the whole lane wants a cup.' },
  { id:'cit-3', name:'Biraq', role:'Textile merchant', color:0x53618b, skin:0xad774e, home:{x:-13,z:-2.2}, work:{x:-4,z:-2.3}, stroll:{x:3,z:-2.3},
    breaks:[9,11,17], line:'The indigo cloth came in this morning. Give the dust a minute to settle before you look.' },
  { id:'cit-4', name:'Nurek', role:'Delivery rider', color:0xc57c40, skin:0x9b613f, home:{x:14,z:2.4}, work:{x:4.5,z:2.4}, stroll:{x:-8,z:2.4},
    breaks:[9,12,16], line:'I count my deliveries by the shade. One more before the sun hits the other wall.' },
  { id:'cit-5', name:'Hamren', role:'Retired gardener', color:0x78854f, skin:0xbb875d, home:{x:-14,z:2.4}, work:{x:-1.7,z:2.6}, stroll:{x:8.5,z:2.5},
    breaks:[9,11,17], line:'The lane used to flood every monsoon. Now the young trees drink their share.' },
] as const;
export type Citizen = typeof citizens[number];
export function routine(c: Citizen, time: number): { target: Point; activity: string } {
  const m = Math.floor(time) % 24;
  if (m < c.breaks[0] || m >= c.breaks[2]) return { target:c.home, activity:'at home' };
  if (m < c.breaks[1]) return { target:c.work, activity:c.id === 'cit-5' ? 'tending the lane' : 'at work' };
  return { target:c.stroll, activity:'on a break' };
}
