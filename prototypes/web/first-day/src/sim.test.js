import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import * as T from 'three';
import { balance, citizens, create, key, load, rng, routine } from './sim.ts';
import { cafe, cafeCounterOffset, cafeDoorways, cafeOrigin, home, homeStart, isInside, isOnCarriageway, playerRadius, recoverPosition, streetOrigin, streetYaw } from './lane.ts';
import { openRoomDoor } from './doorway.ts';
import { dialogueFraming, dialogueSightline } from './dialogue-camera.ts';
import { recoverFollowFraming } from './follow-camera.ts';

test('follow framing tries a higher side angle when the café entrance crowds the camera', () => {
  const target=new T.Vector3(cafe.door,1.36,cafe.z1-0.25);
  const cramped=new T.Vector3(cafe.door,2.05,cafe.z1-0.24);
  const camera=cramped.clone(), scratch=new T.Vector3();
  const yaw=Math.PI;
  const clear=eye=>{
    eye.z=Math.min(eye.z,cafe.z1-0.24);
    if(eye.x===target.x) eye.lerp(target,0.6);
  };
  assert.ok(recoverFollowFraming(camera,target,scratch,yaw,clear));
  assert.ok(camera.distanceTo(target)>=1.4);
  assert.ok(camera.y>cramped.y);
  assert.ok(isInside(cafe,camera));
  const cameraForward=target.clone().sub(camera).setY(0).normalize();
  assert.ok(cameraForward.dot(new T.Vector3(-Math.sin(yaw),0,-Math.cos(yaw)))>=Math.SQRT1_2-1e-9);
  assert.equal(recoverFollowFraming(camera,target,scratch,0,()=>assert.fail('wide follow shot should not change')),false);
  const blocked=cramped.clone();
  assert.equal(recoverFollowFraming(blocked,target,scratch,0,eye=>eye.copy(target)),false);
  assert.deepEqual(blocked,cramped);
});

test('follow framing does not recover by reversing the requested forward direction', () => {
  const target=new T.Vector3(), yaw=-1.2;
  const forward=new T.Vector3(-Math.sin(yaw),0,-Math.cos(yaw));
  const cramped=forward.clone().multiplyScalar(-0.2).setY(0.4);
  const camera=cramped.clone(), scratch=new T.Vector3();
  assert.equal(recoverFollowFraming(camera,target,scratch,yaw,eye=>{
    if(forward.dot(eye)<=0) eye.multiplyScalar(0.1);
  }),false);
  assert.deepEqual(camera,cramped);
  assert.equal(recoverFollowFraming(camera,target,scratch,yaw,eye=>{
    eye.x=forward.x;
    eye.z=forward.z;
  }),false);
  assert.deepEqual(camera,cramped);
});

test('dialogue framing aims between the actors with room to shoot from either side', () => {
  const {center,positions}=dialogueFraming({x:1,z:2},{x:3,z:2},0);
  assert.deepEqual(center,{x:2,z:2});
  assert.equal(positions[0].z,5.65);
  assert.equal(positions[1].z,-1.65);
  assert.ok(positions.every(p=>Math.abs(Math.hypot(p.x-center.x,p.z-center.z)-3.65)<1e-9));
});

test('the home render wall blocks a fresh-spawn dialogue angle inside the gameplay bounds', () => {
  const file=readFileSync(new URL('../../../../assets/exports/environments/nahrabad_k4_master.glb',import.meta.url));
  const end=20+file.readUInt32LE(12);
  const gltf=JSON.parse(file.subarray(20,end));
  const facade=gltf.nodes.find(node=>node.name==='bldg_home_01.001');
  const panel=facade.children.map(i=>gltf.nodes[i]).find(node=>node.name==='bldg_home_01_concrete.001');
  const primitive=gltf.meshes[panel.mesh].primitives[0];
  const read=(index,ArrayType,components)=>{
    const accessor=gltf.accessors[index], view=gltf.bufferViews[accessor.bufferView];
    const start=end+8+(view.byteOffset??0)+(accessor.byteOffset??0);
    const bytes=file.subarray(start,start+accessor.count*components*ArrayType.BYTES_PER_ELEMENT);
    return new ArrayType(Uint8Array.from(bytes).buffer);
  };
  const geometry=new T.BufferGeometry();
  geometry.setAttribute('position',new T.BufferAttribute(read(primitive.attributes.POSITION,Float32Array,3),3));
  geometry.setIndex(new T.BufferAttribute(read(primitive.indices,Uint16Array,1),1));
  const wall=new T.Mesh(geometry);
  wall.position.fromArray(facade.translation);
  const trace=dialogueSightline([wall]);
  const {center,positions}=dialogueFraming(homeStart,citizens[0].home,Math.PI);
  const target=new T.Vector3(center.x,1.31,center.z);
  const blocked=new T.Vector3(positions[4].x,1.78,positions[4].z);
  assert.ok(isInside(home,blocked));
  const clearance=trace(target,blocked,0.25);
  assert.ok(clearance>0&&clearance<0.9);
  assert.equal(trace(target,blocked.clone().lerp(target,1-clearance)),1);
  const clear=new T.Vector3(positions[8].x,1.78,positions[8].z);
  assert.ok(isInside(home,clear));
  assert.equal(trace(target,clear),1);
});

test('a dialogue target inside an open café door leaf does not collapse the shot', () => {
  const glb=readFileSync(new URL('../../../../assets/blender/nahrabad_cafe_dusk.glb',import.meta.url));
  const gltf=JSON.parse(glb.subarray(20,20+glb.readUInt32LE(12)));
  const leaf=gltf.nodes.find(node=>node.name==='Door_Left_DoorLeaf_-1');
  const primitive=gltf.meshes[leaf.mesh].primitives[0];
  const {min,max}=gltf.accessors[primitive.attributes.POSITION];
  const panel=new T.Mesh(new T.BoxGeometry(...max.map((value,i)=>value-min[i])));
  panel.position.fromArray(leaf.translation);
  panel.quaternion.fromArray(leaf.rotation);
  const room=new T.Group();
  room.rotation.y=Math.PI;
  room.position.set(cafeOrigin.x,0.16,cafeOrigin.z);
  room.add(panel);
  const player={x:-7.055,z:-8.695};
  const {center,positions}=dialogueFraming(player,citizens[1].home,Math.PI);
  const target=new T.Vector3(center.x,1.37,center.z);
  const candidates=positions.map(p=>new T.Vector3(
    T.MathUtils.clamp(p.x,cafe.x0+0.24,cafe.x1-0.24),1.84,
    T.MathUtils.clamp(p.z,cafe.z0+0.24,cafe.z1-0.24),
  ));
  const trace=dialogueSightline([room],mesh=>mesh===panel);
  assert.ok(isInside(cafe,player));
  assert.ok(candidates.every(at=>trace(target,at,0.25)===1));
  const beforeLeaf=panel.localToWorld(new T.Vector3(0,0,-1));
  const pastLeaf=panel.localToWorld(new T.Vector3(0,0,1));
  assert.ok(trace(beforeLeaf,pastLeaf,0.25)<1);
});

test('the café scan ships with embedded skin detail at rig scale', () => {
  const glb=readFileSync(new URL('../art/sairun-head.glb',import.meta.url));
  const doc=JSON.parse(glb.subarray(20,20+glb.readUInt32LE(12)));
  const mesh=doc.meshes[0].primitives[0];
  const extent=doc.accessors[mesh.attributes.POSITION];
  assert.ok(extent.min[1]>1.45&&extent.min[1]<1.49);
  assert.ok(extent.max[1]>1.72&&extent.max[1]<1.80);
  assert.ok(doc.accessors[mesh.indices].count/3<=30_000);
  assert.ok(glb.length<1_000_000);
  const skin=doc.materials[mesh.material];
  for(const map of [skin.pbrMetallicRoughness.baseColorTexture,skin.normalTexture]) {
    assert.ok(Number.isInteger(doc.images[doc.textures[map.index].source].bufferView));
  }
});

test('the title links to shipped scan credits that match the GLB license', () => {
  const fromProject=name=>readFileSync(new URL('../'+name,import.meta.url),'utf8');
  const glb=readFileSync(new URL('../art/sairun-head.glb',import.meta.url));
  const {asset}=JSON.parse(glb.subarray(20,20+glb.readUInt32LE(12)));
  const title=fromProject('index.html');
  assert.match(title,/id="credits-link" href="\.\/credits\.txt"/);
  assert.match(title,/<dialog id="asset-credits"/);
  assert.match(title,/<a href="\.\/credits\.txt" target="_blank" rel="noopener">Plain-text attribution<\/a>/);
  for(const credits of [title,fromProject('public/credits.txt')]){
    for(const key of ['source','licenseUrl','license']) assert.ok(credits.includes(asset.extras[key]));
    assert.match(credits,/Lee Perry-Smith/);
    assert.match(credits,/Modified for SOCIETY/);
  }
  assert.match(asset.copyright,/Modified for SOCIETY/);
  assert.ok(asset.extras.changes);
});

test('default street framing follows the carriageway, not the façades', () => {
  assert.ok(!isOnCarriageway(homeStart));
  assert.ok(!isOnCarriageway({z:cafe.z1}));
  assert.ok(!isOnCarriageway({z:-5}));
  assert.ok(isOnCarriageway({z:-4}));
  assert.equal(Math.sin(streetYaw),-1);
});

test('authored facade openings clear the room exit without removing the adjacent wall', () => {
  for (const [room, name, face] of [[home, 'home', -16.75]]) {
    const street = new T.Group();
    const facade = new T.Group();
    facade.name = T.PropertyBinding.sanitizeNodeName(`bldg_${name}_01.001`);
    facade.position.set(room.door, 1.5, face);
    facade.add(new T.Mesh(new T.BoxGeometry(5, 3, 0.2)));
    street.add(facade);
    street.updateMatrixWorld(true);
    const hits = x => new T.Raycaster(new T.Vector3(x, 1.2, room.z1 + 1), new T.Vector3(0, 0, -1)).intersectObject(facade).length;
    assert.ok(hits(room.door));
    openRoomDoor(street, room, `bldg_${name}_01.001`);
    assert.equal(hits(room.door), 0);
    assert.ok(hits(room.door + room.opening + 0.25));
  }
});

test('both authored café doors clear the avatar radius at the café boundary', () => {
  assert.ok(cafeDoorways.some(gap=>gap.x===cafe.door));
  for(const {x,halfWidth} of cafeDoorways) {
    assert.ok(halfWidth>playerRadius);
    assert.ok(x-halfWidth>cafe.x0 && x+halfWidth<cafe.x1);
    assert.ok(!isInside(cafe,{x,z:cafe.z1+0.01}));
    assert.ok(isInside(cafe,{x,z:cafe.z1-0.01}));
  }
  assert.ok(cafeDoorways[0].x+cafeDoorways[0].halfWidth<cafeDoorways[1].x-cafeDoorways[1].halfWidth);

  const glb=readFileSync(new URL('../../../../assets/blender/nahrabad_street.glb',import.meta.url));
  const asset=JSON.parse(glb.toString('utf8',20,20+glb.readUInt32LE(12)));
  const counter=asset.nodes.find(node=>node.name==='Cafe_Counter');
  const {min,max}=asset.accessors[asset.meshes[counter.mesh].primitives[0].attributes.POSITION];
  const approach=({x})=>new T.Box3(new T.Vector3(x-playerRadius,0.35,cafe.z1-0.02),new T.Vector3(x+playerRadius,0.35,-4.2));
  const bounds=(shift)=>new T.Box3(
    new T.Vector3(streetOrigin-counter.translation[2]-max[2]-shift,counter.translation[1]+min[1],counter.translation[0]+min[0]),
    new T.Vector3(streetOrigin-counter.translation[2]-min[2]-shift,counter.translation[1]+max[1],counter.translation[0]+max[0]),
  );
  assert.ok(bounds(0).intersectsBox(approach(cafeDoorways[0])));
  for(const gap of cafeDoorways) assert.ok(!bounds(cafeCounterOffset).intersectsBox(approach(gap)));
});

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

test('restored saves clear current colliders and world bounds without losing progress', () => {
  const current = { ...create('Ayar', 'local').view(), heardFamily:true, relationships:{'cit-1':2} };
  const wall = {x:home.door-1.2,z:home.z1+0.2};
  const table = {x:cafe.x0+1,z:cafe.z0+1};
  const blocked = (x,z,r) => (x+r<home.door-home.opening && Math.abs(z-home.z1)<r+0.1)
    || (Math.abs(x-table.x)<r+0.5 && Math.abs(z-table.z)<r+0.5);
  const cases = [[wall,homeStart],[table,{x:cafe.door,z:cafe.z1-2.65}],
    [{x:100,z:0},{x:-27,z:-4.5}],[{x:0,z:-4},{x:0,z:-4}]];
  try {
    for(const [position,expected] of cases) {
      globalThis.localStorage = { getItem: name => name===key?JSON.stringify({...current,position}):null };
      const view=load(point=>recoverPosition(point,blocked)).view();
      assert.deepEqual(view.position,expected);
      assert.equal(view.heardFamily,true);
      assert.equal(view.relationships['cit-1'],2);
      assert.equal(balance(view),1600);
    }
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
