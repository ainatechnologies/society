import * as T from 'three';
import { citizens, routine, type Point, type PlayerView } from './sim';
import { cafe, home, isInside, laneBounds, noticeboard, playerRadius, recoverPosition } from './lane.ts';
import { finish, lightMeshes, loadArt, makePeople } from './owner-art';
import { openRoomDoor } from './doorway';
import { cinematic, loadSky } from './cinematic';

const boxGeo=new T.BoxGeometry(1,1,1);
const wood=finish(new T.MeshStandardMaterial({color:0x78533a,roughness:0.91}),'wood');
const brass=new T.MeshStandardMaterial({color:0x896443,roughness:0.45,metalness:0.61,side:T.DoubleSide});
const lampGlow=new T.MeshStandardMaterial({color:0xffd69c,emissive:0xffa24f,emissiveIntensity:2.5});
function plank(scene:T.Scene,x:number,y:number,z:number,w:number,h:number,d:number) {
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
function pendant(scene:T.Scene,x:number,y:number,z:number,intensity:number) {
  const shade=new T.Mesh(new T.CylinderGeometry(0.064,0.29,0.15,24,1,true),brass);
  shade.position.set(x,y,z); scene.add(shade);
  const bulb=new T.Mesh(new T.SphereGeometry(0.07,16,10),lampGlow);
  bulb.position.set(x,y-0.10,z);scene.add(bulb);
  const mount=new T.Mesh(new T.CylinderGeometry(0.009,0.009,0.6,8),brass);
  mount.position.set(x,y+0.34,z);scene.add(mount);
  const light=new T.PointLight(0xffbc76,intensity,10,2);
  light.position.set(x,y-0.19,z);scene.add(light);
}
function dressStreetDepth(scene:T.Scene, street:T.Object3D) {
  const tree=street.getObjectByName('tree')!;
  for(const [x,z,scale] of [[46,-17,1.4],[48,12,1.6],[54,-6,1.7],[58,7,1.2],[62,-15,1.5]]) {
    const crown=tree.clone();
    crown.position.set(x,0,z);
    crown.scale.multiplyScalar(scale);
    scene.add(crown);
  }
  const cable=new T.MeshStandardMaterial({color:0x29241f,roughness:0.92});
  for(const z of [-8,8]) {
    for(const x of [-33,-12,9,30,49]) plank(scene,x,3,z,0.15,6,0.15);
    for(const [start,end] of [[-33,-12],[-12,9],[9,30],[30,49]]) {
      for(const y of [5.4,5.85]) {
        const span=new T.QuadraticBezierCurve3(new T.Vector3(start,y,z),new T.Vector3((start+end)/2,y-1.35,z),new T.Vector3(end,y,z));
        scene.add(new T.Mesh(new T.TubeGeometry(span,15,0.018,5),cable));
      }
    }
  }
  const crossing=new T.QuadraticBezierCurve3(new T.Vector3(9,5.85,-8),new T.Vector3(9,4.45,0),new T.Vector3(9,5.85,8));
  scene.add(new T.Mesh(new T.TubeGeometry(crossing,15,0.018,5),cable));
  const foothills=new T.Shape();
  foothills.moveTo(-70,-0.25);
  for(const [z,height] of [[-70,15],[-57,18],[-44,15],[-34,16],[-27,13],[-15,11],[-6,9],[7,11],[17,14],[27,15],[38,18],[51,16],[62,19],[70,18]]) {
    foothills.lineTo(z,height);
  }
  foothills.lineTo(70,-0.25);
  const skyline=new T.Mesh(new T.ShapeGeometry(foothills),new T.MeshBasicMaterial({color:0x9a8c69,side:T.DoubleSide}));
  skyline.rotation.y=-Math.PI/2;
  skyline.position.x=124;
  scene.add(skyline);
}
export async function makeWorld(host:HTMLElement) {
  const [{street,table,characters},panorama]=await Promise.all([loadArt(),loadSky()]);
  const person=makePeople(characters);
  const scene=new T.Scene();
  const camera=new T.PerspectiveCamera(55,1,0.055,170);
  const rendering=cinematic(host,scene,camera,panorama);
  const solids:Solid[]=[];
  const obstructionBounds:T.Box3[]=[];
  const addBounds=(b:T.Box3)=>solids.push({x0:b.min.x,x1:b.max.x,z0:b.min.z,z1:b.max.z,bottom:b.min.y,h:b.max.y});
  const wall=(x0:number,x1:number,z0:number,z1:number,bottom:number,top:number)=>
    addBounds(new T.Box3(new T.Vector3(x0,bottom,z0),new T.Vector3(x1,top,z1)));
  const openRoom=(room:typeof home,facadeName:string)=>{
    const {x0,x1,z0,z1,door,opening,ceiling}=room;
    openRoomDoor(street.scene,room,facadeName);
    wall(x0-0.23,x0+0.09,z0,z1,0,ceiling);
    wall(x1-0.09,x1+0.23,z0,z1,0,ceiling);
    wall(x0,x1,z0-0.18,z0+0.10,0,ceiling);
    wall(x0,door-opening,z1-0.12,z1+0.17,0,ceiling);
    wall(door+opening,x1,z1-0.12,z1+0.17,0,ceiling);
    wall(door-opening,door+opening,z1-0.18,z1+0.18,2.35,ceiling);
    wall(x0,x1,z0,z1,ceiling,ceiling+0.35);
  };
  street.scene.updateWorldMatrix(true,true);
  openRoom(home,'bldg_home_01.001');
  openRoom(cafe,'bldg_cafe_01.001');
  for(const prop of street.scene.children){
    const name=prop.name;
    if(/^bldg_(market|municipal|tech_hub|workshop)/.test(name)){
      const bounds=new T.Box3().setFromObject(prop);
      bounds.expandByScalar(-0.34);bounds.min.y=0;
      addBounds(bounds);
    } else if(/^(tree|bench|lamp|rickshaw|cafe_table)/.test(name)){
      const bounds=new T.Box3().setFromObject(prop);
      if(name.startsWith('tree')) {
        const trunk=prop.getWorldPosition(new T.Vector3());
        wall(trunk.x-0.28,trunk.x+0.28,trunk.z-0.28,trunk.z+0.28,0,bounds.max.y);
        bounds.min.y=Math.max(bounds.min.y,2.6);
      } else {
        addBounds(bounds);
      }
      obstructionBounds.push(bounds);
    }
  }
  lightMeshes(street.scene);
  scene.add(street.scene);
  dressStreetDepth(scene,street.scene);
  for(const [x,z] of [[6.18,-16.2],[13.17,-17.53]]){
    const station=table.scene.clone();
    station.position.set(x,0.1,z);
    lightMeshes(station);scene.add(station);
    addBounds(new T.Box3().setFromObject(station));
  }
  pendant(scene,-28,2.55,-19,17);
  pendant(scene,7.4,2.52,-17.3,30);
  pendant(scene,11.5,2.55,-17.2,35);
  pendant(scene,12.9,2.56,-14.8,24);
  for(const dx of [-0.39,0.39]) plank(scene,noticeboard.x+dx,0.53,noticeboard.z-0.18,0.075,0.86,0.1);
  const board=plank(scene,noticeboard.x,1.06,noticeboard.z-0.18,1.04,0.66,0.12);
  sign(scene,'HELP WANTED','PAID CAFÉ SHIFT · 36 SKA',noticeboard.x,1.06,noticeboard.z-0.11,0.98,0.60,1,'#515144');
  addBounds(new T.Box3().setFromObject(board));
  const people=new Map<string,Point>();
  const others=citizens.map((c,i)=>{
    const actor=person([0,1,3,2,0][i],[0.94,1.03,0.98,1.05,0.91][i],i+1);scene.add(actor.group);
    const p:Point={...c.home};people.set(c.id,p);actor.animate(p.x,p.z,0,0,0.016);
    return {c,p,actor,angle:0};
  });
  let player=person(0,1,0);scene.add(player.group);player.group.visible=false;
  const target=new T.Vector3(), desired=new T.Vector3(), eye=new T.Vector3();
  const sightline=new T.Ray(), propHit=new T.Vector3();
  let angle=0, cameraReady=false, previousRoom=0;
  function blocked(x:number,z:number,r:number,y=0.35) {
    return solids.some(s=>y>=s.bottom&&y<s.h && x+r>s.x0 && x-r<s.x1 && z+r>s.z0 && z-r<s.z1);
  }
  function canReach(a:Point,b:Point) {
    for(let j=1;j<8;j++){
      const t=j/8;
      if(blocked(a.x+(b.x-a.x)*t,a.z+(b.z-a.z)*t,0.04,1)) return false;
    }
    return true;
  }
  function start(s:PlayerView) {
    scene.remove(player.group);
    player=person({local:0,newcomer:3,apprentice:2}[s.background],1,0);
    scene.add(player.group);
    player.animate(s.position.x,s.position.z,0,0,0.016);
    for(const npc of others) Object.assign(npc.p,routine(npc.c,s.time).target);
    angle=0;cameraReady=false;
  }
  function propClearance(at:T.Vector3) {
    const distance=sightline.direction.subVectors(at,target).length();
    if(distance<0.001) return 1;
    sightline.origin.copy(target);
    sightline.direction.divideScalar(distance);
    let limit=distance;
    for(const b of obstructionBounds) {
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
    player.animate(p.x,p.z,angle,moving?speed:0,dt);
    for(const npc of others) {
      const t=routine(npc.c,s.time).target,dx=t.x-npc.p.x,dz=t.z-npc.p.z, d=Math.hypot(dx,dz);
      const moving=d>0.05 && talking!==npc.c.id;
      if(moving) {
        const f=Math.min(1,dt*(npc.c.id==='cit-4'?1.6:1.05)/d);
        npc.p.x+=dx*f;npc.p.z+=dz*f;npc.angle=Math.atan2(dx,dz);
      } else if(talking===npc.c.id) npc.angle=Math.atan2(p.x-npc.p.x,p.z-npc.p.z);
      npc.actor.animate(npc.p.x,npc.p.z,npc.angle,moving?1.15:0,dt);
    }
    const inside=isInside(home,p)?home:isInside(cafe,p)?cafe:null;
    const room=inside===home?1:inside===cafe?2:0;
    rendering.setDusk(room===2,dt);
    const speaker=talking?people.get(talking):undefined;
    target.set(p.x,1.20,p.z);
    const len=inside?2.85:4.15;
    desired.set(p.x+Math.sin(yaw)*Math.cos(pitch)*len,1.44+Math.sin(pitch)*len,p.z+Math.cos(yaw)*Math.cos(pitch)*len);
    if(speaker){
      const a=Math.atan2(p.x-speaker.x,p.z-speaker.z)+0.52;
      target.set(speaker.x,1.49,speaker.z);
      desired.set(speaker.x+Math.sin(a)*1.68,1.57,speaker.z+Math.cos(a)*1.68);
    }
    if(inside){
      desired.x=T.MathUtils.clamp(desired.x,inside.x0+0.24,inside.x1-0.24);
      desired.z=T.MathUtils.clamp(desired.z,inside.z0+0.24,inside.z1-0.24);
      desired.y=Math.min(inside.ceiling-0.19,desired.y);
    }
    function cameraClearance(at:T.Vector3) {
      let clearance=propClearance(at);
      for(let j=1;j<=20;j++){
        const t=j/20;
        if(t>=clearance) break;
        eye.copy(target).lerp(at,t);
        if(blocked(eye.x,eye.z,0.12,eye.y)) {clearance=Math.max(0.075,(j-2)/20);break;}
      }
      return clearance;
    }
    desired.lerp(target,1-cameraClearance(desired));
    if(cameraReady && previousRoom===room && camera.position.distanceTo(desired)<2.2 && cameraClearance(camera.position)===1) camera.position.lerp(desired,1-Math.exp(-dt*12));
    else camera.position.copy(desired);
    camera.position.lerp(target,1-cameraClearance(camera.position));
    cameraReady=true;previousRoom=room;camera.lookAt(target);
    return p;
  }
  return {
    people, canReach, start, update,
    restorePosition: (point:Point)=>recoverPosition(point,blocked),
    preview(now:number) {
      const wave=Math.sin(now*0.00014)*0.9;
      camera.position.set(-34+wave,1.9,-2.5+wave*0.35);
      camera.lookAt(33,3,-0.5);
    },
    ...rendering,
  };
}
