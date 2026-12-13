import * as T from 'three';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { backgrounds, citizens, rng, routine, type Point, type PlayerView } from './sim';

const seeded = rng(1027);
const material = new Map<number, T.MeshStandardMaterial>();
function mat(color: number) {
  if (!material.has(color)) material.set(color, new T.MeshStandardMaterial({color, roughness:0.87, flatShading:true}));
  return material.get(color)!;
}
const boxGeo = new T.BoxGeometry(1,1,1);
const sphereGeo = new T.IcosahedronGeometry(1,1);
const cylinderGeo = new T.CylinderGeometry(1,1,1,9);
const coneGeo = new T.ConeGeometry(1,1,5);
function prop(parent: T.Object3D, geo: T.BufferGeometry, color:number, x:number,y:number,z:number,w:number,h:number,d:number) {
  const m = new T.Mesh(geo, mat(color));
  m.position.set(x,y,z); m.scale.set(w,h,d); parent.add(m);
  return m;
}
function box(parent:T.Object3D,color:number,x:number,y:number,z:number,w:number,h:number,d:number) { return prop(parent,boxGeo,color,x,y,z,w,h,d); }
function ball(parent:T.Object3D,color:number,x:number,y:number,z:number,w:number,h:number,d:number) { return prop(parent,sphereGeo,color,x,y,z,w,h,d); }
function post(parent:T.Object3D,color:number,x:number,y:number,z:number,r:number,h:number) { return prop(parent,cylinderGeo,color,x,y,z,r,h,r); }
const wallColor = 0xd8ae85, trim = 0xf5d7a3, teak = 0x835339, teal = 0x285f57;
function batchStatic(root: T.Object3D, excluded: ReadonlySet<T.Object3D>) {
  const meshes: T.Mesh<T.BufferGeometry, T.MeshStandardMaterial>[] = [];
  root.updateWorldMatrix(true,true);
  function gather(node:T.Object3D) {
    if (excluded.has(node)) return;
    if (node instanceof T.Mesh && !(node instanceof T.InstancedMesh) && node.material instanceof T.MeshStandardMaterial) meshes.push(node);
    node.children.forEach(gather);
  }
  gather(root);
  const inverse = root.matrixWorld.clone().invert();
  const parts = meshes.map(mesh => {
    const geo = mesh.geometry.index ? mesh.geometry.toNonIndexed() : mesh.geometry.clone();
    geo.applyMatrix4(inverse.clone().multiply(mesh.matrixWorld));
    geo.deleteAttribute('uv');
    const count = geo.getAttribute('position').count;
    const rgb = new Float32Array(count*3);
    for(let i=0;i<count;i++) mesh.material.color.toArray(rgb,i*3);
    geo.setAttribute('color',new T.BufferAttribute(rgb,3));
    return geo;
  });
  const geometry = mergeGeometries(parts);
  for (const geo of parts) geo.dispose();
  if (geometry) {
    for (const mesh of meshes) mesh.removeFromParent();
    const material=new T.MeshStandardMaterial({vertexColors:true,flatShading:true,roughness:0.87});
    root.add(new T.Mesh(geometry,material));
    return material;
  }
}
type Solid = { x0:number; x1:number; z0:number; z1:number; h:number };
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
function windowFrame(p:T.Object3D,x:number,y:number,z:number,col:number,w=1,h=1.25) {
  box(p,0xe9c392,x,y,z,w+0.19,h+0.16,0.14);
  box(p,0x254943,x,y,z,w,h,0.18);
  for(const dx of [-0.35,0,0.35]) box(p,col,x+dx*w,y,z,w*0.18,h*0.85,0.21);
  box(p,0xe3b782,x,y-h/2,z,w+0.24,0.1,0.27);
}
function rug(p:T.Object3D,x:number,z:number,w:number,d:number,c:number,y=0.05) {
  box(p,0xd79d62,x,y,z,w,0.035,d);
  box(p,c,x,y+0.018,z,w-0.13,0.02,d-0.14);
  for(let i=-2;i<=2;i++){
    const m=box(p,0xe7ad72,x,y+0.03,z+i*d/7,w*0.22,0.015,w*0.22);
    m.rotation.y=Math.PI/4;
  }
}
function sofa(p:T.Object3D,x:number,z:number,c:number) {
  box(p,teak,x,0.39,z,2.45,0.27,0.85);
  box(p,c,x,0.57,z,2.29,0.27,0.76);
  box(p,c,x,0.86,z+0.32,2.36,0.64,0.23);
  for(const dx of [-0.64,0,0.65]) { const pillow=box(p,dx===0?0xd28c58:0xe1b97a,x+dx,0.83,z+0.22,0.49,0.42,0.2); pillow.rotation.x=-0.22; }
}
function plant(p:T.Object3D,x:number,z:number,size:number) {
  post(p,0xa76549,x,size*0.21,z,size*0.31,size*0.42);
  post(p,0x5e4934,x,size*0.43,z,size*0.29,size*0.06);
  for(let i=0;i<5;i++){
    const a=i*2.4;const h=(0.18+seeded()*0.2)*size;
    ball(p,[0x6c8740,0x3d7049,0x99a34f][i%3],x+Math.sin(a)*size*0.24,size*0.63+h,z+Math.cos(a)*size*0.24,size*0.22,h,size*0.19);
  }
}
function shadow(p:T.Object3D,x:number,z:number,r:number,opacity=0.16) {
  const mesh=new T.Mesh(new T.CircleGeometry(1,18),new T.MeshBasicMaterial({color:0x263428,transparent:true,opacity,depthWrite:false}));
  mesh.rotation.x=-Math.PI/2; mesh.position.set(x,0.038,z); mesh.scale.set(r,r*0.73,1);p.add(mesh);return mesh;
}
function person(outfit:number,skin:number,style:number) {
  const group = new T.Group();
  const figure = new T.Group(); group.add(figure);
  const torso = ball(figure,outfit,0,0.98,0,0.29,0.4,0.18); torso.rotation.y=0.1;
  box(figure,outfit,0,0.74,0,0.39,0.38,0.26);
  post(figure,skin,0,1.37,0,0.086,0.16);
  ball(figure,skin,0,1.55,0,0.166,0.205,0.153);
  ball(figure,style%2===0?0x372e2a:0x594438,0,1.67,0.028,0.172,0.115,0.15);
  if(style%3===1) ball(figure,outfit,0,1.57,0.09,0.175,0.23,0.15);
  for (const side of [-1,1]) ball(figure,0x32271f,side*0.058,1.563,-0.142,0.015,0.018,0.009);
  let legs: T.Group[] = [], arms:T.Group[] = [];
  for (const side of [-1,1]) {
    const leg=new T.Group();leg.position.set(side*0.105,0.61,0);figure.add(leg);legs.push(leg);
    box(leg,0x3b4946,0,-0.25,0,0.139,0.53,0.15);
    box(leg,0x42352f,0,-0.55,-0.035,0.155,0.1,0.24);
    const arm=new T.Group();arm.position.set(side*0.25,1.18,0);arm.rotation.z=side*0.14;figure.add(arm);arms.push(arm);
    box(arm,outfit,0,-0.19,0,0.132,0.34,0.14);
    ball(arm,skin,0,-0.39,0,0.066,0.085,0.063);
  }
  shadow(group,0,0,0.43);
  return { group, figure, animate(x:number,z:number,angle:number,moving:boolean,now:number) {
    group.position.set(x,0,z); figure.rotation.y=angle;
    const stride = moving ? Math.sin(now*0.011+style)*0.54 : 0;
    legs[0].rotation.x=stride; legs[1].rotation.x=-stride;
    arms[0].rotation.x=-stride*0.65; arms[1].rotation.x=stride*0.65;
    figure.position.y=moving?Math.abs(stride)*0.057:Math.sin(now*0.003+style)*0.008;
  }};
}
export function makeWorld(host:HTMLElement) {
  const scene=new T.Scene();
  scene.background=new T.Color(0xe1ac83);
  scene.fog=new T.Fog(0xe1ac83,30,112);
  const camera=new T.PerspectiveCamera(55,1,0.055,170);
  const renderer=new T.WebGLRenderer({antialias:true,powerPreference:'high-performance'});
  renderer.setPixelRatio(Math.min(window.devicePixelRatio,1.5));
  renderer.toneMapping=T.ACESFilmicToneMapping; renderer.toneMappingExposure=1.19;
  host.appendChild(renderer.domElement);
  const resize=()=>{
    renderer.setSize(host.clientWidth,host.clientHeight,false);
    camera.aspect=host.clientWidth/Math.max(host.clientHeight,1);
    camera.fov=camera.aspect<0.8?66:55; camera.updateProjectionMatrix();
  };
  resize();window.addEventListener('resize',resize);
  scene.add(new T.HemisphereLight(0xffe6c7,0xa58a71,2.45));
  const sun=new T.DirectionalLight(0xffdcaa,2.65);sun.position.set(-12,18,8);scene.add(sun);
  const fill=new T.DirectionalLight(0xa4c9e0,0.6);fill.position.set(7,4,-10);scene.add(fill);
  const solids: Solid[]=[];
  const solid=(color:number,x:number,z:number,w:number,d:number,h:number)=>{
    box(scene,color,x,h/2,z,w,h,d);solids.push({x0:x-w/2,x1:x+w/2,z0:z-d/2,z1:z+d/2,h});
  };
  const terrain=new T.Group(); scene.add(terrain);
  box(terrain,0xbb9973,0,-0.17,0,130,0.25,120);
  box(terrain,0x97846d,0,-0.074,0,42,0.13,5.6);
  for(const z of [-3.95,3.95]){
    box(terrain,0xe0bf98,0,-0.02,z,41,0.09,2.3);
    box(terrain,0x8c7965,0,0.029,z>0?2.775:-2.775,41,0.075,0.16);
    for(let j=0;j<31;j++) box(terrain,0xdfc3a1,-19.5+j*1.29,0.031,z,1.26,0.005,2.12);
  }
  const gravel=new T.InstancedMesh(boxGeo,mat(0x956f54),210);const obj=new T.Object3D();
  for(let i=0;i<gravel.count;i++){
    obj.position.set(seeded()*41-20.5,0.003,seeded()*5.35-2.675);obj.scale.set(0.09+seeded()*0.29,0.012,0.02+seeded()*0.11);obj.rotation.y=seeded()*6;obj.updateMatrix();gravel.setMatrixAt(i,obj.matrix);
    gravel.setColorAt(i,new T.Color().setHSL(0.08+seeded()*0.04,0.17,0.44+seeded()*0.35));
  }
  scene.add(gravel);
  for(let i=0;i<21;i++){
    const a=i/21*6.28, radius=40+seeded()*29, height=8+seeded()*16;
    const m=prop(scene,coneGeo,[0x866c78,0x97828a,0xa99091,0xb09390][i%4],Math.cos(a)*radius,height*0.14,Math.sin(a)*radius,10+seeded()*16,height,13+seeded()*12);
    m.rotation.y=seeded()*6; m.rotation.z=(seeded()-0.5)*0.21;
  }
  const sunDisk=new T.Mesh(new T.SphereGeometry(4,16,12),new T.MeshBasicMaterial({color:0xffe7aa,fog:false}));
  sunDisk.position.set(52,22,-63);scene.add(sunDisk);
  for (let i=0;i<14;i++) {
    const g = new T.Group(); scene.add(g);
    const a=seeded()*6.28;g.position.set(Math.cos(a)*54,12+seeded()*16,Math.sin(a)*54);
    for(let j=0;j<3;j++) ball(g,0xf5ccb1,j*1.95,0.3*seeded(),-j*0.7,2.8-seeded(),0.45+seeded()*0.45,0.95);
  }

  function facade(x:number,z:number,w:number,d:number,h:number,color:number,facing:number) {
    solid(color,x,z,w,d,h);
    const front=z+d/2*facing;
    box(scene,trim,x,h-0.12,front,w+0.28,0.3,0.27);
    box(scene,0x8e6248,x,h+0.09,z,w+0.29,0.18,d+0.28);
    box(scene,color,x,h+0.34,front,w,0.55,0.21);
    for(let i=0;i<Math.round(w/0.45);i++) box(scene,trim,x-w/2+0.18+i*0.45,h+0.64,front,0.22,0.22,0.23);
    const panels=Math.floor(w/1.45);
    for(let i=0;i<panels;i++){
      const fx=x+(i-(panels-1)/2)*1.38;
      windowFrame(scene,fx,h-1.06,front,0x45675b,0.65,0.98);
      if(i%2===0 && i!==panels-1) {
        box(scene,0x4f4036,fx,h-1.72,front+facing*0.29,1.07,0.13,0.52);
        for(let j=-2;j<=2;j++) box(scene,0x564e40,fx+j*0.21,h-1.47,front+facing*0.48,0.049,0.42,0.06);
        box(scene,0x564e40,fx,h-1.27,front+facing*0.48,1.07,0.06,0.09);
      }
    }
    box(scene,trim,x,0.91,front,1.18,1.83,0.19);
    box(scene,0x604c3c,x,0.86,front+facing*0.11,0.92,1.72,0.12);
    box(scene,0xb1684c,x,1.83,front+facing*0.16,1.4,0.18,0.21);
    const shade=shadow(scene,x,front+0.2*facing,w*0.53);shade.scale.y=0.58;
  }
  for(const spec of [
    [-16.4,-8.4,6.5,7,5.4,0xd09c73,1],[-9.7,-8,6.5,6,6.3,0xd4ab89,1],[-3.4,-8.5,5.8,7,5.1,0xb97657,1],
    [0.6,-9,2,7.8,4.5,0xf0cfa3,1],[15,-8.1,5.8,6.0,5.55,0xc99e77,1],[19,-8.6,2,7.7,4.58,0x9b6f57,1],
    [-16,8.6,6.8,7,5.3,0xb87858,-1],[-1.0,8.2,5.8,6.4,5.9,0xdcb38a,-1],[5.3,8,6.4,6.1,5.0,0xa78263,-1],
    [12.1,8.4,6.8,6.9,6.2,0xb97d5e,-1],[17.7,8.1,4.2,6.2,4.3,0xe1bc95,-1],
  ] as const) facade(spec[0],spec[1],spec[2],spec[3],spec[4],spec[5],spec[6]);
  sign(scene,'INDIGO & THREAD','COPPER LANE WEAVERS',-3.4,2.24,-4.96,3.36,0.67,1,'#35465b');
  sign(scene,'COPPER LANE','REEDWALL · NAHRABAD',-0.7,2.67,4.96,3.0,0.63,-1,'#624638');

  function interior(x0:number,x1:number,z0:number,z1:number,door:number,facing:number,wall:number,floor:number) {
    const xc=(x0+x1)/2,zc=(z0+z1)/2, d=z1-z0,w=x1-x0, depth=0.22,h=3.04;
    box(scene,floor,xc,-0.012,zc,w,0.073,d);
    solid(wall,x0,zc,depth,d,h); solid(wall,x1,zc,depth,d,h);
    solid(wall,xc,facing<0?z1:z0,w,depth,h);
    const z=facing<0?z0:z1, left=door-0.93,right=door+0.93;
    solid(wall,(x0+left)/2,z,left-x0,depth,h);
    solid(wall,(right+x1)/2,z,x1-right,depth,h);
    box(scene,wall,door,2.67,z,1.86,0.75,depth);
    for(const dx of [-1,1]) {
      box(scene,teal,door+dx*0.92,1.14,z,0.16,2.29,0.28);
      box(scene,trim,door+dx*1.08,1.13,z,0.13,2.25,0.23);
    }
    box(scene,teal,door,2.31,z,1.99,0.17,0.32);
    box(scene,trim,door,0.035,z,1.8,0.07,0.34);
    const roof=new T.Group();scene.add(roof);
    box(roof,0xf0d4a7,xc,h+0.06,zc,w+0.3,0.18,d+0.32);
    box(roof,wall,xc,h+0.28,z,w,0.36,0.29);
    box(roof,teal,xc,h+0.5,z,w+0.25,0.12,0.41);
    return roof;
  }
  const homeRoof=interior(-11.65,-4.1,5.08,11.45,-7.2,-1,wallColor,0xb98363);
  sign(scene,'14','COPPER LANE',-8.65,1.88,4.95,0.82,0.46,-1,'#633d32');
  windowFrame(scene,-9.5,1.9,5.08,teal,1.55,0.94);
  windowFrame(scene,-8.2,1.99,11.38,teal,1.52,1.18);
  rug(scene,-7.75,8.38,2.86,2.9,0x9e5546);
  sofa(scene,-8.5,10.65,0x4d7561);
  box(scene,0x8c523c,-5.45,0.39,9.88,1.49,0.76,0.92);
  box(scene,trim,-5.45,0.82,9.88,1.58,0.11,0.96);
  box(scene,0x8f5e40,-5.45,0.96,9.83,0.65,0.08,0.52);
  post(scene,0x668181,-5.62,1.08,9.8,0.12,0.24);
  post(scene,0xdcac6d,-5.25,1.0,9.72,0.082,0.1);
  plant(scene,-10.95,10.75,1.1);
  plant(scene,-4.75,5.65,0.8);
  for(let i=0;i<3;i++) box(scene,0xf2cca2,-10.62+i*0.68,1.84,11.31,0.46,0.71,0.08);

  const cafeRoof=interior(3.05,11.8,-11.0,-5.17,6.8,1,0x649287,0xe0b995);
  sign(scene,'CANAL CAFÉ','TEA · KITCHEN · COPPER LANE',7.45,2.83,-5.0,4.28,0.87,1);
  windowFrame(scene,9.77,1.65,-5.13,0xa2af89,2.12,1.4);
  windowFrame(scene,4.4,1.62,-5.13,0x88aa91,1.35,1.26);
  const awning=new T.Group();scene.add(awning);awning.position.set(7.43,2.63,-4.42);awning.rotation.x=0.19;
  for(let i=0;i<15;i++){
    box(awning,i%2?0xe3bb7e:0x356e62,-4.38+i*0.62,0,0,0.61,0.06,1.35);
    box(awning,i%2?0xe3bb7e:0x356e62,-4.38+i*0.62,-0.09,0.67,0.61,0.19,0.05);
  }
  rug(scene,6.75,-7.23,2.28,1.92,0x367263);
  solid(0x7e5039,8.78,-9.92,4.64,0.86,0.88);
  box(scene,0xd2a573,8.78,0.95,-9.92,4.8,0.14,0.99);
  for(let i=0;i<5;i++) box(scene,0xad7e52,7.05+i*0.85,0.46,-9.48,0.57,0.62,0.04);
  const kettle=ball(scene,0x3a4e4b,8.9,1.21,-9.92,0.25,0.23,0.22);
  kettle.rotation.y=0.2;
  post(scene,0x3a4e4b,8.9,1.46,-9.92,0.07,0.1);
  for(let i=0;i<6;i++) post(scene,i%2?0x9eb09d:0xf0d9aa,9.53+i*0.21,1.1,-9.75,0.062,0.17);
  sign(scene,'TODAY’S KITCHEN','CARDAMOM TEA · LENTIL BOWL',8.78,2.02,-10.85,3.59,0.71,1,'#3e4840');
  function cafeTable(x:number,z:number) {
    post(scene,teak,x,0.37,z,0.1,0.72);post(scene,0xad754b,x,0.75,z,0.58,0.10);
    post(scene,0xeed5ab,x+0.09,0.85,z-0.04,0.068,0.12);
    for(const dx of [-0.73,0.73]){
      post(scene,teal,x+dx,0.39,z,0.26,0.12);
      for(const dz of [-0.15,0.15]) box(scene,teak,x+dx,0.18,z+dz,0.09,0.36,0.11);
    }
  }
  cafeTable(4.59,-8.5);cafeTable(10,-7.23);cafeTable(9.9,-3.85);
  plant(scene,10.96,-5.75,1.0);plant(scene,4.08,-10.28,1.0);
  for(const dx of [-0.43,0.43]) box(scene,teak,5+dx,0.57,-4.14,0.08,1.1,0.11);
  box(scene,teak,5,1.01,-4.14,1.31,0.91,0.15);
  sign(scene,'HELP WANTED','PAID CAFÉ SHIFT · 36 SKA',5,1.02,-4.048,1.19,0.78,1,'#515d4a');

  const roadside=new Map<T.Group,T.Box3[]>();
  const propBounds=(object:T.Object3D)=>new T.Box3().setFromObject(object).expandByScalar(0.13);
  const trees=[[-14.5,3.6],[-3.65,3.85],[3.15,-3.75],[12.2,-3.8],[16.3,3.78],[-12.65,-4.04]];
  for(const [x,z] of trees) {
    shadow(scene,x,z,1.76,0.19);
    const tree=new T.Group(), crown=new T.Group();
    scene.add(tree); tree.add(crown);
    const planter=post(tree,0xb48665,x,0.19,z,0.63,0.36);
    const trunk=post(tree,0x705740,x,1.28,z,0.13,2.2);
    for(let i=0;i<8;i++){
      const angle=i*2.4,diameter=0.68+seeded()*0.45;
      const b=ball(crown,[0x77894c,0x65844f,0x98a059,0x899751][i%4],x+Math.sin(angle)*0.72,2.35+seeded()*1.05,z+Math.cos(angle)*0.76,diameter,diameter*0.75,diameter);
      b.rotation.y=seeded()*6.2;
    }
    roadside.set(tree,[propBounds(planter),propBounds(trunk),propBounds(crown)]);
  }
  for(const [x,z] of [[-17,-3.6],[-6.1,-4.5],[0.3,3.8],[13.7,3.8]]) {
    const lamp=new T.Group();
    scene.add(lamp);
    post(lamp,0x514a3c,x,1.51,z,0.055,3.02);
    box(lamp,0x514a3c,x,3.01,z,0.33,0.08,0.31);
    box(lamp,0xffcb7a,x,3.17,z,0.25,0.27,0.24);
    box(lamp,0x514a3c,x,3.34,z,0.34,0.08,0.32);
    roadside.set(lamp,[propBounds(lamp)]);
  }
  for(const [x,z] of [[-5.8,-3.85],[-4.6,-4.32],[-11.82,4.12],[1.6,-4.2],[12.8,-4.32],[14.52,4.1]]) plant(scene,x,z,0.74);
  for(const [x,z] of [[-3,-4.21],[-2.2,-4.38],[4.1,-4.34],[3.48,-4.55]]) {
    box(scene,teak,x,.23,z,.56,.47,.62);
    for(const dz of [-.31,.31]) box(scene,0xb27c50,x,0.34,z+dz,.57,.09,.023);
  }
  for(const x of [-12.45,-0.7,13.23]){
    for(let i=0;i<9;i++){
      const z=i*1.15-4.6;
      const m=box(scene,i%2?0xe7a564:0xb16b53,x,3.22+Math.pow(i-4,2)*0.039,z,0.035,0.31,0.35);
      m.rotation.x=(i-4)*0.095;
    }
  }

  batchStatic(scene,new Set([homeRoof,cafeRoof,...roadside.keys()]));
  batchStatic(homeRoof,new Set());
  batchStatic(cafeRoof,new Set());
  const occluders=[...roadside].flatMap(([group,bounds])=>{
    const material=batchStatic(group,new Set());
    return material ? [{bounds,material}] : [];
  });
  const people=new Map<string,Point>();
  const others=citizens.map((c,i)=>{
    const actor=person(c.color,c.skin,i+1);scene.add(actor.group);
    const p={...c.home};people.set(c.id,p);actor.animate(p.x,p.z,Math.PI,false,0);
    return {c,p,actor,angle:Math.PI};
  });
  let player=person(backgrounds.local.outfit,0xa87150,0);scene.add(player.group);player.group.visible=false;
  const target=new T.Vector3(), desired=new T.Vector3(), eye=new T.Vector3();
  const sightline=new T.Ray(), propHit=new T.Vector3();
  let angle=0, cameraReady=false, previousRoom=0;
  function blocked(x:number,z:number,r:number,y=0) {
    return solids.some(s=>y<s.h && x+r>s.x0 && x-r<s.x1 && z+r>s.z0 && z-r<s.z1);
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
    player=person(backgrounds[s.background].outfit,0xa87150,0);
    scene.add(player.group);
    player.animate(s.position.x,s.position.z,0,false,0);
    for(const npc of others) Object.assign(npc.p,routine(npc.c,s.time).target);
    cameraReady=false;
  }
  function updateRoadsideOcclusion() {
    const distanceSquared=sightline.direction.subVectors(camera.position,target).lengthSq();
    sightline.origin.copy(target);
    sightline.direction.normalize();
    for(const {bounds,material} of occluders) {
      const occludes=bounds.some(b=>b.containsPoint(target)||
        (sightline.intersectBox(b,propHit)!==null && target.distanceToSquared(propHit)<distanceSquared));
      if(material.transparent===occludes) continue;
      material.transparent=occludes;
      material.depthWrite=!occludes;
      material.opacity=occludes?0.18:1;
      material.needsUpdate=true;
    }
  }
  function update(s:PlayerView,walk:Point,yaw:number,pitch:number,dt:number,now:number,talking:string|null) {
    const p={...s.position};
    const r=0.28, speed=4.1;
    const nextX=Math.max(-19.6,Math.min(19.4,p.x+walk.x*dt*speed));
    const nextZ=Math.max(-10.8,Math.min(11.17,p.z+walk.z*dt*speed));
    const moving=(p.x!==nextX&&!blocked(nextX,p.z,r))||(p.z!==nextZ&&!blocked(p.x,nextZ,r));
    if(!blocked(nextX,p.z,r)) p.x=nextX;
    if(!blocked(p.x,nextZ,r)) p.z=nextZ;
    if(moving) angle=Math.atan2(-walk.x,-walk.z);
    if(talking && people.has(talking)){
      const other=people.get(talking)!;angle=Math.atan2(p.x-other.x,p.z-other.z);
    }
    player.animate(p.x,p.z,angle,moving,now);
    for(const npc of others) {
      const t=routine(npc.c,s.time).target,dx=t.x-npc.p.x,dz=t.z-npc.p.z, d=Math.hypot(dx,dz);
      const moving=d>0.05 && talking!==npc.c.id;
      if(moving) {
        const f=Math.min(1,dt*(npc.c.id==='cit-4'?1.6:1.05)/d);
        npc.p.x+=dx*f;npc.p.z+=dz*f;npc.angle=Math.atan2(-dx,-dz);
      } else if(talking===npc.c.id) npc.angle=Math.atan2(npc.p.x-p.x,npc.p.z-p.z);
      npc.actor.animate(npc.p.x,npc.p.z,npc.angle,moving,now);
    }
    const insideHome=p.x>-11.65&&p.x<-4.1&&p.z>5.02;
    const insideCafe=p.x>3.05&&p.x<11.8&&p.z<-5.1;
    const room=insideHome?1:insideCafe?2:0;
    homeRoof.visible=!insideHome;cafeRoof.visible=!insideCafe;
    target.set(p.x,1.16,p.z);
    const len=(insideHome||insideCafe?3.4:5.15);
    desired.set(p.x+Math.sin(yaw)*Math.cos(pitch)*len,1.25+Math.sin(pitch)*len,p.z+Math.cos(yaw)*Math.cos(pitch)*len);
    if (insideHome) {
      desired.x=T.MathUtils.clamp(desired.x,-11.41,-4.34);
      desired.z=T.MathUtils.clamp(desired.z,5.32,11.21);
    } else if (insideCafe) {
      desired.x=T.MathUtils.clamp(desired.x,3.29,11.56);
      desired.z=T.MathUtils.clamp(desired.z,-10.76,-5.41);
    }
    function cameraClearance(at:T.Vector3) {
      for(let j=1;j<=24;j++){
        const t=j/24;eye.copy(target).lerp(at,t);
        const {x,y,z}=eye;
        const onRoof=y>2.91 && y<3.35 && (
          (homeRoof.visible && x>-11.86 && x<-3.89 && z>4.87 && z<11.66) ||
          (cafeRoof.visible && x>2.84 && x<12.01 && z>-11.21 && z<-4.96));
        if(onRoof||blocked(x,z,0.12,y)) return Math.max(0.075,(j-2)/24);
      }
      return 1;
    }
    desired.lerp(target,1-cameraClearance(desired));
    if(cameraReady && previousRoom===room && camera.position.distanceTo(desired)<2.2 && cameraClearance(camera.position)===1) camera.position.lerp(desired,1-Math.exp(-dt*12));
    else camera.position.copy(desired);
    camera.position.lerp(target,1-cameraClearance(camera.position));
    updateRoadsideOcclusion();
    cameraReady=true;previousRoom=room;camera.lookAt(target);
    return p;
  }
  return {
    people, canReach, start, update,
    preview(now:number) {
      const wave=Math.sin(now*0.00014)*0.9;
      camera.position.set(-4.6+wave,5.8,3.8+wave*0.35);
      camera.lookAt(5.5,2.05,-3.35);
    },
    render() { renderer.render(scene,camera); },
  };
}
