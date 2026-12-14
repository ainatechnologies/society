import * as T from 'three';
import { citizens, routine, type Point, type PlayerView } from './sim';
import { cafe, cafeCounterOffset, cafeDoorways, cafeOrigin, home, isInside, laneBounds, noticeboard, playerRadius, recoverPosition, streetOrigin } from './lane.ts';
import { finish, lightMeshes, loadArt, makePeople } from './owner-art';
import { openRoomDoor } from './doorway';
import { cinematic, loadSky } from './cinematic';
import { dialogueFraming, dialogueSightline } from './dialogue-camera';
import { recoverFollowFraming } from './follow-camera';

const boxGeo=new T.BoxGeometry(1,1,1);
const wood=finish(new T.MeshStandardMaterial({color:0x78533a,roughness:0.91}),'wood');
const brass=new T.MeshStandardMaterial({color:0x896443,roughness:0.45,metalness:0.61,side:T.DoubleSide});
const lampGlow=new T.MeshStandardMaterial({color:0xffd69c,emissive:0xffa24f,emissiveIntensity:2.5});
function plank(scene:T.Object3D,x:number,y:number,z:number,w:number,h:number,d:number) {
  const mesh=new T.Mesh(boxGeo,wood);
  mesh.position.set(x,y,z);mesh.scale.set(w,h,d);mesh.castShadow=mesh.receiveShadow=true;
  scene.add(mesh);
  return mesh;
}
type Solid = { x0:number; x1:number; z0:number; z1:number; bottom:number; h:number };
function sign(parent:T.Object3D, title:string, sub:string,x:number,y:number,z:number,w:number,h:number,facing:number,bg='#23524a') {
  const c = document.createElement('canvas'); c.width=512; c.height=128;
  const g = c.getContext('2d')!;
  g.fillStyle = bg; g.fillRect(0,0,512,128);
  g.strokeStyle='#e9c791';g.lineWidth=3;g.strokeRect(7,7,498,114);
  g.fillStyle='#ffe7b7';g.textAlign='center';g.font='bold 39px Georgia';g.fillText(title,256,58,480);
  g.font='bold 18px sans-serif';g.fillText(sub,256,92,470);
  const tex = new T.CanvasTexture(c); tex.colorSpace=T.SRGBColorSpace;
  const m = new T.Mesh(new T.PlaneGeometry(w,h),new T.MeshBasicMaterial({map:tex}));
  m.position.set(x,y,z); if (facing < 0) m.rotation.y=Math.PI;
  parent.add(m);
}
function pendant(scene:T.Object3D,x:number,y:number,z:number,intensity:number) {
  const shade=new T.Mesh(new T.CylinderGeometry(0.064,0.29,0.15,24,1,true),brass);
  shade.position.set(x,y,z); scene.add(shade);
  const bulb=new T.Mesh(new T.SphereGeometry(0.07,16,10),lampGlow);
  bulb.position.set(x,y-0.10,z);scene.add(bulb);
  const mount=new T.Mesh(new T.CylinderGeometry(0.009,0.009,0.6,8),brass);
  mount.position.set(x,y+0.34,z);scene.add(mount);
  const light=new T.PointLight(0xffbc76,intensity,10,2);
  light.position.set(x,y-0.19,z);scene.add(light);
}
export async function makeWorld(host:HTMLElement) {
  const [{street,streetCollision,cafe:cafeArt,homeSource,hero,kurta,sairunHead},panorama]=await Promise.all([loadArt(),loadSky()]);
  const person=makePeople(hero,kurta,sairunHead);
  const scene=new T.Scene(), outdoors=new T.Group();
  scene.add(outdoors,cafeArt.scene);
  const camera=new T.PerspectiveCamera(55,1,0.055,170);
  const rendering=cinematic(host,scene,camera,panorama);
  const solids:Solid[]=[];
  const exteriorSolids:Solid[]=[];
  const interiorSolids:Solid[]=[];
  const floorBounds:T.Box3[]=[];
  const obstructionBounds:T.Box3[]=[];
  const cafeObstructions:T.Box3[]=[];
  const addBounds=(b:T.Box3, list=solids)=>list.push({x0:b.min.x,x1:b.max.x,z0:b.min.z,z1:b.max.z,bottom:b.min.y,h:b.max.y});
  const boundsOf=(node:T.Object3D)=>new T.Box3().setFromObject(node);
  function grade(root:T.Object3D, colors:Record<string,number>){
    const graded=new Set<T.Material>();
    root.traverse(node=>{
      if(!(node instanceof T.Mesh)) return;
      for(const m of [node.material].flat()){
        if(!(m instanceof T.MeshStandardMaterial)||graded.has(m)||colors[m.name]===undefined) continue;
        m.color.multiply(new T.Color(colors[m.name]));
        graded.add(m);
      }
    });
  }
  const wall=(x0:number,x1:number,z0:number,z1:number,bottom:number,top:number,list=solids)=>
    addBounds(new T.Box3(new T.Vector3(x0,bottom,z0),new T.Vector3(x1,top,z1)),list);
  const facade='bldg_home_01.001';
  openRoomDoor(homeSource.scene,home,facade);
  const homeArt=homeSource.scene.getObjectByName(T.PropertyBinding.sanitizeNodeName(facade))!;
  outdoors.add(homeArt);
  lightMeshes(homeArt);
  const homeSightline=dialogueSightline([homeArt]);
  const {x0,x1,z0,z1,door,opening,ceiling}=home;
  wall(x0-0.23,x0+0.09,z0,z1,0,ceiling);
  wall(x1-0.09,x1+0.23,z0,z1,0,ceiling);
  wall(x0,x1,z0-0.18,z0+0.10,0,ceiling);
  wall(x0,door-opening,z1-0.12,z1+0.17,0,ceiling);
  wall(door+opening,x1,z1-0.12,z1+0.17,0,ceiling);
  wall(door-opening,door+opening,z1-0.18,z1+0.18,2.35,ceiling);
  wall(x0,x1,z0,z1,ceiling,ceiling+0.35);
  wall(laneBounds.x0,x0,z0,z1,0,ceiling);
  wall(x1,laneBounds.x1,z0,z1,0,ceiling);

  for(const root of [street.scene,streetCollision.scene]){
    root.rotation.y=-Math.PI/2;
    root.position.x=streetOrigin;
    root.updateWorldMatrix(true,true);
  }
  const counter=street.scene.getObjectByName('Cafe_Counter');
  if(counter) counter.position.z+=cafeCounterOffset;
  grade(street.scene,{Mat_Road_Asphalt:0xbac3ca,Mat_Sandstone_Arcade:0xbcc4ca,Mat_Sandstone_Light:0xbfc7ca,
    Mat_Plaster_Peeling:0xc6c7be,Mat_Plaster_Right:0xb6bfc5,Mat_Banyan_Foliage:0xaeb4a4});
  const streetNodes=[...street.scene.children];
  const crowd=streetNodes.filter(node=>/^Citizen_\d+_/.test(node.name)&&node.position.y>=0);
  for(const [i,z,x] of [[0,-4,5.5],[2,-9,5.1],[3,-13,6.2],[5,-16,-5.6],[6,-19,6.1],[7,-21,-5.8],[8,-24,5.8],[9,-27,-5.35],
    [10,-30,5.7],[11,-33,-5.7],[12,-36,5.55],[13,-39,-5.75],[0,-42,6.1],[1,-46,5.7],[2,-49,-5.6],[3,-52,6.15]]){
    const walker=crowd[i%crowd.length].clone();
    walker.position.set(x,0.16,z);
    walker.rotateY(Math.PI*((i%3)-1)*0.81);
    street.scene.add(walker);
  }
  for(const [x,z,angle] of [[2.7,-9,Math.PI],[3,-23,0],[-3,-33,Math.PI]]){
    const taxi=new T.Group();
    for(const node of streetNodes.filter(node=>node.name.startsWith('Hero_AutoRickshaw_'))){
      const part=node.clone();
      part.position.sub(new T.Vector3(-2.05,0,-11.22));
      taxi.add(part);
    }
    taxi.position.set(x,0,z);
    taxi.rotation.y=angle;
    street.scene.add(taxi);
    taxi.name='Parked_Vehicle_Rickshaw';
  }
  const canvas=new T.MeshStandardMaterial({color:0x646c52,roughness:0.96,side:T.DoubleSide});
  for(const [x,z] of [[-7.6,-14.5],[7.3,-16],[7.4,-26],[-7.7,-34]]){
    const awning=new T.Mesh(new T.BoxGeometry(1.9,0.065,3.35),canvas);
    awning.position.set(x,2.85,z);
    awning.rotation.z=Math.sign(x)*0.15;
    street.scene.add(awning);
  }
  const shop=new T.Group();
  shop.position.set(6.5,0.16,-26);
  shop.rotation.y=Math.PI/2;
  street.scene.add(shop);
  for(const dx of [-1.35,1.35]) plank(shop,dx,1.12,0,0.09,2.24,0.09);
  plank(shop,0,0.82,0.28,2.35,0.13,0.7);
  plank(shop,0,0.37,0.28,2.2,0.78,0.59);
  sign(shop,'CHAI','CARDAMOM · KARAK',0,2.05,-0.075,2.25,0.45,-1,'#47453b');
  addBounds(boundsOf(shop),exteriorSolids);
  const seated=streetNodes.filter(node=>/^Citizen_\d+_/.test(node.name)&&node.position.y<0);
  for(const [i,x,z] of [[0,7.2,-27.8],[1,7.0,-24.4]]){
    const patron=seated[i%seated.length].clone();
    patron.position.set(x,seated[i%seated.length].position.y,z);
    street.scene.add(patron);
    plank(street.scene,x,0.36,z,0.45,0.38,0.45);
  }
  for(const [x,z,label,sub] of [[7.58,-13.2,'CYCLE WORKS','PARTS · REPAIRS'],[-7.7,-25.4,'CANAL TEXTILES','COTTON · LINEN'],[7.7,-35,'LANE STORES','PROVISIONS · TEA']] as const){
    const banner=new T.Group();
    banner.position.set(x,2.7,z);
    banner.rotation.y=-Math.sign(x)*Math.PI/2;
    street.scene.add(banner);
    sign(banner,label,sub,0,0,0,2.4,0.57,1,'#434f47');
  }
  const rubber=new T.MeshStandardMaterial({color:0x242423,roughness:0.96});
  const glass=new T.MeshStandardMaterial({color:0x475354,metalness:0.36,roughness:0.24});
  const trim=new T.MeshStandardMaterial({color:0x8e9290,metalness:0.55,roughness:0.4});
  function vehicleBox(vehicle:T.Group,mat:T.Material,x:number,y:number,z:number,w:number,h:number,d:number) {
    const mesh=new T.Mesh(boxGeo,mat);
    mesh.scale.set(w,h,d);mesh.position.set(x,y,z);
    vehicle.add(mesh);
  }
  function wheel(vehicle:T.Group,x:number,y:number,z:number,r:number,width:number) {
    for(const [radius,thickness,mat] of [[r,width,rubber],[r*0.56,width+0.016,trim]] as const){
      const mesh=new T.Mesh(new T.CylinderGeometry(radius,radius,thickness,16),mat);
      mesh.rotation.z=Math.PI/2;mesh.position.set(x,y,z);
      vehicle.add(mesh);
    }
  }
  for(const [x,z,color] of [[-3.4,-33,0x6c776c],[3.6,-42,0x788187]]){
    const car=new T.Group();
    const paint=new T.MeshStandardMaterial({color,roughness:0.48,metalness:0.2});
    vehicleBox(car,paint,0,0.63,0,1.53,0.57,3.75);
    vehicleBox(car,glass,0,1.08,0.24,1.35,0.42,1.88);
    vehicleBox(car,paint,0,1.31,0.24,1.28,0.10,1.72);
    for(const dz of [-1.89,1.89]) vehicleBox(car,trim,0,0.48,dz,1.53,0.12,0.10);
    for(const dx of [-0.58,0.58]) vehicleBox(car,trim,dx,0.73,-1.89,0.26,0.14,0.06);
    for(const dx of [-0.73,0.73]) for(const dz of [-1.23,1.17]) wheel(car,dx,0.29,dz,0.29,0.17);
    car.position.set(x,0,z);
    car.name='Parked_Vehicle_Car';
    street.scene.add(car);
  }
  for(const [x,z,color] of [[6.8,-20,0x6f4534],[6.65,-23,0x566d65]]){
    const bike=new T.Group();
    const paint=new T.MeshStandardMaterial({color,roughness:0.5});
    wheel(bike,0,0.25,0.62,0.25,0.09);
    wheel(bike,0,0.25,-0.62,0.25,0.09);
    vehicleBox(bike,trim,0,0.40,0,0.24,0.18,0.94);
    vehicleBox(bike,paint,0,0.62,-0.18,0.30,0.21,0.54);
    vehicleBox(bike,rubber,0,0.68,0.29,0.27,0.095,0.43);
    vehicleBox(bike,trim,0,0.54,-0.55,0.085,0.58,0.09);
    vehicleBox(bike,trim,0,0.84,-0.58,0.6,0.05,0.08);
    bike.position.set(x,0.16,z);
    bike.rotation.y=0.24;
    bike.name='Parked_Vehicle_Motorbike';
    street.scene.add(bike);
  }
  for(const node of streetCollision.scene.children){
    const bounds=boundsOf(node);
    if(/road_main|sidewalk|_floor|plinth/.test(node.name)) floorBounds.push(bounds);
    else addBounds(bounds,exteriorSolids);
  }
  const authoredRickshaw=new T.Box3();
  for(const node of street.scene.children){
    if(node.name.endsWith('_Trunk')){
      const trunk=node.getWorldPosition(new T.Vector3());
      const bounds=boundsOf(node);
      wall(trunk.x-0.29,trunk.x+0.29,trunk.z-0.29,trunk.z+0.29,0,bounds.max.y,exteriorSolids);
      obstructionBounds.push(bounds);
    } else if(node.name.startsWith('Hero_AutoRickshaw_')){
      authoredRickshaw.union(boundsOf(node));
    } else if(node.name.startsWith('Parked_Vehicle_')){
      const bounds=boundsOf(node);
      addBounds(bounds,exteriorSolids);
      obstructionBounds.push(bounds);
    } else if(/_Canopy$|^UtilityPole_|^CafeFront_AwningPost_|^Sidewalk_TableTop_|^Cafe_Counter$/.test(node.name)){
      const bounds=boundsOf(node);
      obstructionBounds.push(bounds);
      if(!node.name.endsWith('_Canopy')){
        bounds.min.y=0;
        addBounds(bounds,exteriorSolids);
      }
    }
  }
  if(!authoredRickshaw.isEmpty()){
    addBounds(authoredRickshaw,exteriorSolids);
    obstructionBounds.push(authoredRickshaw);
  }
  lightMeshes(street.scene);
  outdoors.add(street.scene);
  const paving=new T.Mesh(new T.BoxGeometry(12,0.16,8.4),finish(new T.MeshStandardMaterial({color:0x8d8171,roughness:0.94}),'stone'));
  paving.position.set(-28,0.02,-12.37);
  paving.receiveShadow=true;
  outdoors.add(paving);
  floorBounds.push(boundsOf(paving));
  const verge=new T.Mesh(new T.PlaneGeometry(128,40),finish(new T.MeshStandardMaterial({color:0x665d50,roughness:0.98}),'stone'));
  verge.rotation.x=-Math.PI/2;
  verge.position.set(28,-0.02,0);
  verge.receiveShadow=true;
  outdoors.add(verge);

  cafeArt.scene.rotation.y=Math.PI;
  cafeArt.scene.position.set(cafeOrigin.x,0.16,cafeOrigin.z);
  cafeArt.scene.updateWorldMatrix(true,true);
  lightMeshes(cafeArt.scene);
  const isDoorLeaf=(node:T.Object3D)=>/^Door_.*_DoorLeaf_/.test(node.name);
  const cafeSightline=dialogueSightline(cafeArt.scene.children.filter(node=>/^(Cafe_Wall|Cafe_Ceiling|Door_)/.test(node.name)),isDoorLeaf);
  grade(cafeArt.scene,{Mat_Cafe_Plaster:0xb7a796,Mat_Cafe_DoorWood:0xa99e91,Mat_Cafe_TableWood:0x9e8a77,
    Mat_Cafe_ChairWood:0xaaa093,Mat_Dusk_Asphalt:0x879cbb});
  cafeArt.scene.visible=false;
  let left=cafe.x0;
  for(const gap of cafeDoorways){
    wall(left,gap.x-gap.halfWidth,cafe.z1-0.13,cafe.z1+0.13,0,cafe.ceiling);
    wall(gap.x-gap.halfWidth,gap.x+gap.halfWidth,cafe.z1-0.13,cafe.z1+0.13,2.15,cafe.ceiling);
    left=gap.x+gap.halfWidth;
  }
  wall(left,cafe.x1,cafe.z1-0.13,cafe.z1+0.13,0,cafe.ceiling);
  wall(cafe.x0-0.18,cafe.x0,cafe.z0,cafe.z1,0,cafe.ceiling);
  wall(cafe.x1,cafe.x1+0.18,cafe.z0,cafe.z1,0,cafe.ceiling);
  wall(cafe.x0,cafe.x1,cafe.z0-0.18,cafe.z0,0,cafe.ceiling);
  for(const node of cafeArt.scene.children){
    const bounds=boundsOf(node);
    if(isDoorLeaf(node)) cafeObstructions.push(bounds);
    else if(/^(HeroTable_Top|HeroChair_.*_Seat|BgTable_Top_|BgChair_.*_Seat)/.test(node.name)){
      bounds.min.y=0;
      addBounds(bounds,interiorSolids);
    }
  }
  for(const [x,z,y] of [[-1.02,-1.48,2.09],[0.62,-1.62,2.25]]){
    const pool=new T.SpotLight(0xffbc83,24,6,Math.PI*0.32,0.55,2);
    pool.position.set(x,y,z);
    pool.target.position.set(x,0,z);
    pool.castShadow=true;
    pool.shadow.mapSize.set(512,512);
    pool.shadow.bias=-0.001;
    cafeArt.scene.add(pool,pool.target);
  }
  for(const [x,y,z,strength,color] of [[0,1.85,-0.6,4,0xffba88],[-0.55,2.03,-2.03,10,0xffbe94],[0.65,2.1,-3.45,12,0x7098ff],
    [0.35,4,-13.8,18,0xffc98b],[2.45,3.8,-11.5,18,0xffb675]]){
    const light=new T.PointLight(color,strength,8,2);
    light.position.set(x,y,z);
    cafeArt.scene.add(light);
  }
  pendant(outdoors,-28,2.55,-19,17);
  for(const dx of [-0.39,0.39]) plank(outdoors,noticeboard.x+dx,0.53,noticeboard.z-0.18,0.075,0.86,0.1);
  const board=plank(outdoors,noticeboard.x,1.06,noticeboard.z-0.18,1.04,0.66,0.12);
  sign(outdoors,'HELP WANTED','PAID CAFÉ SHIFT · 36 SKA',noticeboard.x,1.06,noticeboard.z-0.11,0.98,0.60,1,'#515144');
  addBounds(boundsOf(board),exteriorSolids);
  const people=new Map<string,Point>();
  const others=citizens.map((c,i)=>{
    const actor=person(i,[0.94,1.03,0.98,1.05,0.91][i],i+1);scene.add(actor.group);
    const p:Point={...c.home};people.set(c.id,p);actor.animate(p.x,ground(p),p.z,0,0,0.016);
    return {c,p,actor,angle:0};
  });
  const player=person(null,1,0);scene.add(player.group);player.group.visible=false;
  const target=new T.Vector3(), desired=new T.Vector3(), eye=new T.Vector3(), candidate=new T.Vector3();
  const dialogueTarget=new T.Vector3(), dialogueEye=new T.Vector3(), actorEye=new T.Vector3();
  const sightline=new T.Ray(), propHit=new T.Vector3();
  let angle=0, cameraReady=false, previousRoom=0;
  let previousSpeaker:Point|undefined;
  function ground(p:Point) {
    if(isInside(home,p)) return 0.1;
    if(isInside(cafe,p)) return 0.16;
    let height=0;
    for(const b of floorBounds){
      if(p.x>=b.min.x&&p.x<=b.max.x&&p.z>=b.min.z&&p.z<=b.max.z) height=Math.max(height,b.max.y);
    }
    return height;
  }
  function blocked(x:number,z:number,r:number,y=0.35,insideCafe=isInside(cafe,{x,z})) {
    const hits=(s:Solid)=>y>=s.bottom&&y<s.h && x+r>s.x0 && x-r<s.x1 && z+r>s.z0 && z-r<s.z1;
    return solids.some(hits)||(insideCafe?interiorSolids:exteriorSolids).some(hits);
  }
  function canReach(a:Point,b:Point) {
    if(isInside(cafe,a)!==isInside(cafe,b)) return false;
    for(let j=1;j<8;j++){
      const t=j/8;
      if(blocked(a.x+(b.x-a.x)*t,a.z+(b.z-a.z)*t,0.04,1)) return false;
    }
    return true;
  }
  function start(s:PlayerView) {
    player.group.visible=true;
    player.animate(s.position.x,ground(s.position),s.position.z,0,0,0.016);
    for(const npc of others) Object.assign(npc.p,routine(npc.c,s.time).target);
    angle=0;cameraReady=false;previousSpeaker=undefined;
  }
  function propClearance(at:T.Vector3,bounds:T.Box3[]) {
    const distance=sightline.direction.subVectors(at,target).length();
    if(distance<0.001) return 1;
    sightline.origin.copy(target);
    sightline.direction.divideScalar(distance);
    let limit=distance;
    for(const b of bounds) {
      if(b.containsPoint(target)) continue;
      if(sightline.intersectBox(b,propHit)) limit=Math.min(limit,Math.max(0.34,target.distanceTo(propHit)-0.18));
    }
    return limit/distance;
  }
  function update(s:PlayerView,walk:Point,yaw:number,pitch:number,dt:number,talking:string|null) {
    const p={...s.position};
    const speed=4.25;
    const nextX=T.MathUtils.clamp(p.x+walk.x*dt*speed,laneBounds.x0,laneBounds.x1);
    const nextZ=T.MathUtils.clamp(p.z+walk.z*dt*speed,laneBounds.z0,laneBounds.z1);
    if(!blocked(nextX,p.z,playerRadius)) p.x=nextX;
    if(!blocked(p.x,nextZ,playerRadius)) p.z=nextZ;
    const moving=p.x!==s.position.x||p.z!==s.position.z;
    if(moving) angle=Math.atan2(walk.x,walk.z);
    if(talking && people.has(talking)){
      const other=people.get(talking)!;angle=Math.atan2(other.x-p.x,other.z-p.z);
    }
    player.animate(p.x,ground(p),p.z,angle,moving?speed:0,dt);
    for(const npc of others) {
      const t=routine(npc.c,s.time).target,dx=t.x-npc.p.x,dz=t.z-npc.p.z, d=Math.hypot(dx,dz);
      const moving=d>0.05 && talking!==npc.c.id;
      if(moving) {
        const f=Math.min(1,dt*(npc.c.id==='cit-4'?1.6:1.05)/d);
        npc.p.x+=dx*f;npc.p.z+=dz*f;npc.angle=Math.atan2(dx,dz);
      } else if(talking===npc.c.id) npc.angle=Math.atan2(p.x-npc.p.x,p.z-npc.p.z);
      npc.actor.animate(npc.p.x,ground(npc.p),npc.p.z,npc.angle,moving?1.15:0,dt);
      npc.actor.group.visible=isInside(cafe,npc.p)===isInside(cafe,p);
    }
    const inside=isInside(home,p)?home:isInside(cafe,p)?cafe:null;
    const room=inside===home?1:inside===cafe?2:0;
    outdoors.visible=room!==2;
    cafeArt.scene.visible=room===2;
    rendering.setDusk(room===2,dt);
    const speaker=talking?people.get(talking):undefined;
    target.set(p.x,1.20+ground(p),p.z);
    const len=inside?2.85:4.15;
    desired.set(p.x+Math.sin(yaw)*Math.cos(pitch)*len,1.44+ground(p)+Math.sin(pitch)*len,p.z+Math.cos(yaw)*Math.cos(pitch)*len);
    function clampToRoom(at:T.Vector3,from?:T.Vector3) {
      if(!inside) return;
      const x=T.MathUtils.clamp(at.x,inside.x0+0.24,inside.x1-0.24);
      const z=T.MathUtils.clamp(at.z,inside.z0+0.24,inside.z1-0.24);
      if(from){
        const dx=at.x-from.x,dz=at.z-from.z;
        const travel=Math.max(0,Math.min(1,dx?(x-from.x)/dx:1,dz?(z-from.z)/dz:1));
        at.x=T.MathUtils.clamp(from.x+dx*travel,inside.x0+0.24,inside.x1-0.24);
        at.z=T.MathUtils.clamp(from.z+dz*travel,inside.z0+0.24,inside.z1-0.24);
      } else {
        at.x=x;
        at.z=z;
      }
      at.y=Math.min(inside.ceiling-0.19,at.y);
    }
    function cameraClearance(at:T.Vector3) {
      let clearance=propClearance(at,room===2?cafeObstructions:obstructionBounds);
      for(let j=1;j<=20;j++){
        const t=j/20;
        if(t>=clearance) break;
        eye.copy(target).lerp(at,t);
        if(blocked(eye.x,eye.z,0.12,eye.y,room===2)) {clearance=Math.max(0.075,(j-2)/20);break;}
      }
      return clearance;
    }
    if(speaker){
      if(speaker!==previousSpeaker||room!==previousRoom){
        const {center,positions}=dialogueFraming(p,speaker,yaw);
        const floor=(ground(p)+ground(speaker))/2;
        const artClearance=room===2?cafeSightline:homeSightline;
        const constrain=(at:T.Vector3)=>{
          clampToRoom(at);
          if(!inside){
            at.x=T.MathUtils.clamp(at.x,laneBounds.x0,laneBounds.x1);
            at.z=T.MathUtils.clamp(at.z,laneBounds.z0,laneBounds.z1);
          }
        };
        target.set(center.x,1.21+floor,center.z);
        constrain(target);
        let best=-Infinity;
        for(const position of positions){
          candidate.set(position.x,1.68+floor,position.z);
          constrain(candidate);
          const clearance=Math.min(cameraClearance(candidate),artClearance(target,candidate,0.25));
          candidate.lerp(target,1-clearance);
          let visible=0;
          for(const actor of [p,speaker]){
            actorEye.set(actor.x,1.5+ground(actor),actor.z);
            if(artClearance(actorEye,candidate)===1) visible++;
          }
          const dx=candidate.x-target.x,dz=candidate.z-target.z;
          const separation=Math.abs(dx*(p.z-speaker.z)-dz*(p.x-speaker.x));
          const score=visible*10+Math.hypot(dx,dz)+separation*0.25;
          if(score>best){best=score;dialogueEye.copy(candidate);}
        }
        dialogueTarget.copy(target);
      }
      target.copy(dialogueTarget);
      camera.position.copy(dialogueEye);
    } else {
      clampToRoom(desired);
      desired.lerp(target,1-cameraClearance(desired));
      let reframed=false;
      if(room===2||(!inside&&p.x>cafe.x0&&p.x<cafe.x1&&p.z>=cafe.z1&&p.z<cafe.z1+0.85)){
        reframed=recoverFollowFraming(desired,target,candidate,yaw,at=>{
          if(inside) clampToRoom(at,target);
          else at.z=Math.max(cafe.z1+0.17,at.z);
          const clearance=Math.min(cameraClearance(at),room===2?cafeSightline(target,at,0.2):1);
          at.lerp(target,1-clearance);
        });
      }
      if(reframed) camera.position.copy(desired);
      else {
        if(cameraReady && previousRoom===room && camera.position.distanceTo(desired)<2.2 && cameraClearance(camera.position)===1) camera.position.lerp(desired,1-Math.exp(-dt*12));
        else camera.position.copy(desired);
        camera.position.lerp(target,1-cameraClearance(camera.position));
      }
    }
    previousSpeaker=speaker;
    cameraReady=true;previousRoom=room;camera.lookAt(target);
    return p;
  }
  return {
    people, canReach, start, update,
    restorePosition: (point:Point)=>recoverPosition(point,blocked),
    preview(now:number) {
      const wave=Math.sin(now*0.00014)*0.9;
      camera.position.set(streetOrigin-10.8+wave,1.85,-0.3+wave*0.24);
      camera.lookAt(streetOrigin+22,2.85,0.1);
    },
    ...rendering,
  };
}
