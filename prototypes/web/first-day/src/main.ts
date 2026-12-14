import './style.css';
import { backgrounds, balance, bought, canWork, citizens, clock, create, day, goods, load, routine, formatMoney, worked, type Background, type Point } from './sim';
import { makeWorld } from './world';
import { cafe, defaultYaw, home, isInside, isOnCarriageway, noticeboard as board, streetYaw } from './lane.ts';

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
el('credits-link').onclick=event=>{
  event.preventDefault();
  el<HTMLDialogElement>('asset-credits').showModal();
};
const keys = new Set<string>();
const movement = ['w','a','s','d','arrowup','arrowleft','arrowdown','arrowright'];
const coarsePointer = matchMedia('(pointer:coarse)');
let usedTouch = false;
let state: ReturnType<typeof load> = null;
let world: Awaited<ReturnType<typeof makeWorld>> | undefined;
let open: string | null = null;
let nearby: string | undefined;
let shiftEnds = 0;
let toastEnds = 0;
let x = 0, y = 0;
let yaw = defaultYaw, pitch = 0.29;
let streetViewPending = true;
let drag: { id:number; x:number; y:number } | undefined;
let stickId: number | undefined;
let last = 0, saving = 0;
const graphics=el<HTMLButtonElement>('quality');
let pickedQuality=false;
function setQuality(enabled:boolean) {
  const cinema=world?.setQuality(enabled) ?? false;
  graphics.setAttribute('aria-pressed',String(cinema));
  graphics.textContent=cinema?'Graphics · Cinematic':'Graphics · Standard';
}
graphics.onclick=()=>{
  pickedQuality=true;
  setQuality(graphics.getAttribute('aria-pressed')!=='true');
};
coarsePointer.addEventListener('change',()=>{
  if(!pickedQuality&&world) setQuality(!coarsePointer.matches);
});

function begin() {
  if (!state || !world) return;
  el('intro').hidden = true;
  for (const id of ['hud','objective','help']) el(id).hidden = false;
  updateTouchControls();
  world.start(state.view());
  state.save();
  hud();
}
function updateTouchControls() {
  const enabled = !!world && !!state && (coarsePointer.matches || usedTouch);
  document.body.classList.toggle('touch-input', enabled);
  el('touch').hidden = !enabled;
  el('help').innerHTML = enabled
    ? '<kbd>Stick</kbd> Move <kbd>Drag</kbd> Look <kbd>Tap</kbd> Talk'
    : '<kbd>WASD</kbd> Move <kbd>Drag</kbd> Look <kbd>E</kbd> Interact';
}
function hud() {
  if (!state) return;
  const s = state.view();
  const p = s.position;
  el('district').textContent = isInside(cafe,p) ? 'Canal Café'
    : isInside(home,p) ? 'Amsara’s home' : 'Canal Lane';
  el('identity').textContent = s.name + ' · ' + backgrounds[s.background].label;
  el('clock').textContent = day(s.time) + ' / ' + clock(s.time);
  el('balance').textContent = formatMoney(balance(s));
  el('goal').textContent = s.completed ? 'A place in the lane · Complete'
    : shiftEnds ? 'Sorting the café’s delivery…'
    : !s.heardFamily ? 'Speak with Amsara at home.'
    : !worked(s) ? 'Find paid work at Canal Café or its job board.'
    : !bought(s) ? 'Buy something from Sairun at Canal Café.'
    : 'Return to Amsara and tell her about your day.';
  el('bond').textContent = 'Amsara ' + (s.relationships['cit-1'] ?? 0) + '  ·  Sairun ' + (s.relationships['cit-2'] ?? 0);
}
function notify(message: string) {
  el('toast').textContent = message;
  el('toast').hidden = false;
  toastEnds = performance.now() + 3400;
}
function dismiss() {
  open = null;
  el('dialogue').hidden = true;
  if (nearby) el('prompt').focus({preventScroll:true});
}
function talk(id: string) {
  if (!state || !world) return;
  const sim = state, s = sim.view();
  const c = citizens.find(c => c.id === id);
  open = id;
  keys.clear();
  const options: [string, () => void][] = [];
  let line = '';
  if (id === 'cit-1') {
    line = s.completed ? 'You found your own feet today. Come in; there’s always a seat for you.'
      : !s.heardFamily ? 'Up early, I see. Sairun at Canal Café needs help with the morning delivery. Take the door out to Canal Lane; the café is past the workshop, along this side of the street.'
      : worked(s) && bought(s) ? 'Sairun sent word that you stayed to help. Tell me what you thought of your first day.'
      : 'I’ll be here when you get back. Try the café down the lane; there’s a noticeboard outside, too.';
    if (!s.heardFamily) {
      const answer = (delta: number) => { sim.dispatch({type:'Talk',target:'cit-1',response:delta ? 'help' : 'wander'}); sim.save(); dismiss(); notify('Journal updated · Find work at Canal Café'); };
      options.push(['I’ll see if Sairun needs help.', () => answer(2)], ['I’d rather look around first.', () => answer(0)]);
    } else if (!s.completed && worked(s) && bought(s)) {
      options.push(['I think I could make a life here.', () => { sim.dispatch({type:'Talk',target:'cit-1',response:'finish'}); sim.save(); dismiss(); notify('First Day complete · A place in the lane'); }]);
    }
  } else if (id === 'cit-2' || id === 'board') {
    line = id === 'board' ? 'Paid help wanted: sort the café’s delivery. One shift per day. Pay: 36 SKA.'
      : worked(s) ? 'You were a real help with those crates. What can I get you?' : 'Morning. Looking for a cup, or looking for work? I pay 36 SKA to sort a delivery.';
    if (!shiftEnds && canWork(s)) options.push(['Take a short shift · +36 SKA', () => { if (!sim.dispatch({type:'ApplyForJob',business:s.business})) return; shiftEnds = performance.now() + 5000; dismiss(); notify('Shift started · Sorting delivery'); }]);
    if (id === 'cit-2') {
      for (const item of ['tea','meal'] as const) {
        options.push([item === 'tea' ? 'Buy cardamom tea · 10 SKA' : 'Buy a lentil bowl · 18 SKA', () => {
          if (sim.dispatch(item === 'tea' ? {type:'BuyGroceries',item} : {type:'EatMeal',item})) { sim.save(); dismiss(); notify(item === 'tea' ? 'Cardamom tea bought · −10 SKA' : 'Lentil bowl bought · −18 SKA'); }
          else el('line').textContent = 'That costs ' + formatMoney(goods[item]) + '. Take a shift first if you need the money.';
        }]);
      }
    }
  } else if (c) {
    line = (s.relationships[c.id] ?? 0) > 0 ? 'Good to see you again, ' + s.name + '. ' + c.line : c.line;
    if (!s.relationships[c.id]) options.push(['Introduce yourself.', () => { sim.dispatch({type:'Talk',target:c.id,response:'introduce'}); sim.save(); dismiss(); notify('You met ' + c.name + ' · Relationship +1'); }]);
  }
  options.push(['Leave', dismiss]);
  el('role').textContent = c ? c.role + ' · ' + routine(c, s.time).activity : 'CANAL CAFÉ · EMPLOYMENT';
  el('speaker').textContent = c?.name ?? 'Job board';
  el('line').textContent = line;
  el('choices').replaceChildren(...options.map(([label, action]) => {
    const button = document.createElement('button');
    button.textContent = label;
    button.onclick = action;
    return button;
  }));
  el('dialogue').hidden = false;
  el('choices').querySelector('button')?.focus();
}
function interact() { if (!open && nearby && !shiftEnds) talk(nearby); }

el<HTMLFormElement>('create').onsubmit = event => {
  event.preventDefault();
  const name = el<HTMLInputElement>('name');
  if (!name.value.trim()) { name.setCustomValidity('Enter a name to begin.'); name.reportValidity(); return; }
  state = create(name.value, el<HTMLSelectElement>('background').value as Background);
  begin();
};
el('name').oninput = () => el<HTMLInputElement>('name').setCustomValidity('');
el('prompt').onclick = interact;
el('close').onclick = dismiss;
coarsePointer.addEventListener('change', updateTouchControls);
window.addEventListener('pointerdown', event => {
  if (event.pointerType !== 'touch' || usedTouch) return;
  usedTouch = true;
  updateTouchControls();
}, {capture:true, passive:true});
window.addEventListener('keydown', event => {
  if (!state) return;
  const k = event.key.toLowerCase();
  if (k === 'escape' && open) dismiss();
  if (k === 'e' && !event.repeat) interact();
  if (movement.includes(k) && !open) { event.preventDefault(); keys.add(k); }
});
window.addEventListener('keyup', event => keys.delete(event.key.toLowerCase()));
window.addEventListener('blur', () => { keys.clear(); resetStick(); drag = undefined; });
window.addEventListener('pagehide', () => { if (state) state.save(); });
document.addEventListener('visibilitychange', () => { if (document.hidden && state) state.save(); });
const canvasWrap = el('world');
canvasWrap.onpointerdown = e => {
  if (!state || open || drag) return;
  drag = { id:e.pointerId, x:e.clientX, y:e.clientY };
  canvasWrap.setPointerCapture(e.pointerId);
};
canvasWrap.onpointermove = e => {
  if (!drag || drag.id !== e.pointerId) return;
  if (e.clientX !== drag.x || e.clientY !== drag.y) streetViewPending = false;
  yaw -= (e.clientX - drag.x) * 0.006;
  pitch = Math.max(0.15, Math.min(1, pitch + (e.clientY - drag.y) * 0.005));
  drag.x = e.clientX; drag.y = e.clientY;
};
canvasWrap.onlostpointercapture = () => { drag = undefined; };
const stick = el('stick');
function steer(e: PointerEvent) {
  const rect = stick.getBoundingClientRect();
  const dx = (e.clientX-rect.left-rect.width/2)/36;
  const dy = (e.clientY-rect.top-rect.height/2)/36;
  const d = Math.max(1, Math.hypot(dx,dy));
  x = dx/d; y = dy/d;
  el('knob').style.transform = 'translate(' + (x*29) + 'px,' + (y*29) + 'px)';
}
function resetStick() { stickId = undefined; x = y = 0; el('knob').style.transform = ''; }
stick.onpointerdown = e => { if (stickId === undefined) { stickId = e.pointerId; stick.setPointerCapture(e.pointerId); steer(e); } };
stick.onpointermove = e => { if(e.pointerId === stickId) steer(e); };
stick.onlostpointercapture = resetStick;
function pressed(a: string, b: string) { return Number(keys.has(a) || keys.has(b)); }
function frame(now: number) {
  if (!world) return;
  const dt = Math.min(0.1, Math.max(0, (now-(last || now))/1000));
  last = now;
  if (state) {
    state.advance(dt);
    if (shiftEnds && now >= shiftEnds) {
      shiftEnds = 0;
      if (state.dispatch({type:'CompleteShift'})) { state.save(); notify('Delivery sorted · +36 SKA'); }
    }
    if (toastEnds && now >= toastEnds) { toastEnds = 0; el('toast').hidden = true; }
    const inputX = x + pressed('d','arrowright') - pressed('a','arrowleft');
    const inputY = y + pressed('s','arrowdown') - pressed('w','arrowup');
    const magnitude = Math.max(1, Math.hypot(inputX,inputY));
    const s = state.view();
    if (streetViewPending && !drag && !inputX && !inputY && isOnCarriageway(s.position)) {
      streetViewPending = false;
      yaw = streetYaw;
      pitch = 0.18;
    }
    const walk: Point = open || shiftEnds ? {x:0,z:0} : {
      x:(inputX*Math.cos(yaw)+inputY*Math.sin(yaw))/magnitude,
      z:(inputY*Math.cos(yaw)-inputX*Math.sin(yaw))/magnitude,
    };
    const position = world.update(s, walk, yaw, pitch, dt, open);
    state.move(position);
    let nearestDistance = 2.45;
    nearby = undefined;
    for (const [id, p] of [...world.people, ['board', board] as const]) {
      const distance = Math.hypot(p.x-position.x,p.z-position.z);
      if (distance < nearestDistance && world.canReach(position,p)) { nearby = id; nearestDistance = distance; }
    }
    const prompt = el('prompt');
    const title = nearby === 'board' ? 'Read job board' : 'Talk to ' + citizens.find(c => c.id === nearby)?.name;
    prompt.hidden = !nearby || !!open || !!shiftEnds;
    if (!prompt.hidden) prompt.textContent = (el('touch').hidden ? '[E]  ' : '') + title;
    if (now > saving) { state.save(); saving = now + 2800; }
    hud();
  } else world.preview(now);
  world.render();
  requestAnimationFrame(frame);
}
try {
  world = await makeWorld(canvasWrap);
  state = load(world.restorePosition);
  setQuality(!coarsePointer.matches);
  graphics.hidden=false;
  el<HTMLButtonElement>('begin').disabled=false;
  if (state) begin();
  requestAnimationFrame(frame);
} catch (error) {
  console.error(error);
  el('intro').hidden = true;
  el('unsupported').hidden = false;
}
