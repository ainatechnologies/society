import * as T from 'three';
import { GLTFLoader, type GLTF } from 'three/addons/loaders/GLTFLoader.js';
import { clone } from 'three/addons/utils/SkeletonUtils.js';
import streetURL from '../../../../assets/blender/nahrabad_street.glb?url&no-inline';
import streetCollisionURL from '../../../../assets/blender/nahrabad_street_collision.glb?url&no-inline';
import cafeURL from '../../../../assets/blender/nahrabad_cafe_dusk.glb?url&no-inline';
import homeSourceURL from '../../../../assets/exports/environments/nahrabad_k4_master.glb?url&no-inline';
import heroURL from '../../../../assets/characters/nahrabad-hero-01.glb?url&no-inline';
import kurtaURL from '../../../../assets/characters/nahrabad-citizen-01.glb?url&no-inline';
import sairunHeadURL from '../art/sairun-head.glb?url&no-inline';
import { rng } from './sim';

export async function loadArt() {
  const loader=new GLTFLoader();
  const [street,streetCollision,cafe,homeSource,hero,kurta,sairunHead]=await Promise.all([streetURL,streetCollisionURL,cafeURL,homeSourceURL,heroURL,kurtaURL,sairunHeadURL].map(url=>loader.loadAsync(url)));
  return {street,streetCollision,cafe,homeSource,hero,kurta,sairunHead};
}

const surfaces=['plaster','stone','wood','cloth','tile','metal','asphalt'] as const;
type Surface=typeof surfaces[number];
const textures=new Map<Surface,{albedo:T.CanvasTexture; height:T.CanvasTexture}>();
export function surface(name:Surface) {
  const cached=textures.get(name);
  if(cached) return cached;
  const size=256, albedo=document.createElement('canvas'), height=document.createElement('canvas');
  albedo.width=albedo.height=height.width=height.height=size;
  const color=albedo.getContext('2d')!, relief=height.getContext('2d')!;
  const data=color.createImageData(size,size), bump=relief.createImageData(size,size);
  const random=rng(141+surfaces.indexOf(name));
  const cloud=Array.from({length:16*16},random);
  for(let y=0;y<size;y++) for(let x=0;x<size;x++){
    const i=(y*size+x)*4, tileSize=64;
    const gx=x/16, gy=y/16, ix=Math.floor(gx), iy=Math.floor(gy), a=gx-ix,b=gy-iy;
    const at=(xx:number,yy:number)=>cloud[(yy%16)*16+(xx%16)];
    const m=(at(ix,iy)*(1-a)+at(ix+1,iy)*a)*(1-b)+(at(ix,iy+1)*(1-a)+at(ix+1,iy+1)*a)*b;
    const noise=(random()-0.5);
    const wood=name==='wood'?Math.sin(y*0.44+Math.sin(x*0.05+m*4)*1.1)*16+Math.sin(y*1.66)*8:0;
    const fabric=name==='cloth'?Math.sin(x*2.8)*8+Math.cos(y*2.8)*8:0;
    const grout=name==='tile'&&(x%tileSize<2||y%tileSize<2);
    const chequer=name==='tile'&&((Math.floor(x/tileSize)+Math.floor(y/tileSize))%2===0)?-38:0;
    const value=(grout?134:220)+chequer+wood+fabric+(m-0.5)*35+noise*(name==='asphalt'?70:25);
    data.data[i]=value;
    data.data[i+1]=value-(name==='wood'?14:2);
    data.data[i+2]=value-(name==='wood'?30:5);
    data.data[i+3]=255;
    bump.data[i]=bump.data[i+1]=bump.data[i+2]=(grout?55:155)+wood+fabric+(m-0.5)*35+noise*52;
    bump.data[i+3]=255;
  }
  color.putImageData(data,0,0); relief.putImageData(bump,0,0);
  const maps={albedo:new T.CanvasTexture(albedo),height:new T.CanvasTexture(height)};
  maps.albedo.colorSpace=T.SRGBColorSpace;
  for(const texture of [maps.albedo,maps.height]) {
    texture.wrapS=texture.wrapT=T.RepeatWrapping;
    texture.anisotropy=4;
  }
  textures.set(name,maps);
  return maps;
}
export function finish(material:T.MeshStandardMaterial, kind:Surface) {
  const maps=surface(kind);
  material.map=maps.albedo;
  material.bumpMap=maps.height;
  material.roughnessMap=maps.height;
  material.bumpScale=kind==='cloth'?0.023:kind==='tile'?0.04:0.055;
  return material;
}
export function lightMeshes(root:T.Object3D) {
  root.traverse(o=>{
    if(o instanceof T.Mesh) o.castShadow=o.receiveShadow=true;
  });
}
function heroGait(character:T.Object3D) {
  character.updateWorldMatrix(true,true);
  const axis=new T.Vector3(1,0,0).applyQuaternion(character.getWorldQuaternion(new T.Quaternion()));
  const delta=new T.Quaternion();
  const limbs=['upperleg01','lowerleg01','upperarm01'].flatMap((name,i)=>['L','R'].map((side,j)=>{
    const bone=character.getObjectByName(T.PropertyBinding.sanitizeNodeName(name+'.'+side))!;
    const localAxis=axis.clone().applyQuaternion(bone.getWorldQuaternion(new T.Quaternion()).invert());
    return {bone,localAxis,kind:i,offset:j*Math.PI,applied:new T.Quaternion()};
  }));
  let time=0, strength=0;
  return (speed:number,dt:number,updateIdle:()=>void)=>{
    for(const {bone,applied} of limbs) bone.quaternion.multiply(delta.copy(applied).invert());
    updateIdle();
    strength=T.MathUtils.damp(strength,Math.min(1,speed/1.6),14,dt);
    time+=dt*2*Math.PI*T.MathUtils.clamp(speed*0.46,0.8,2.1);
    for(const {bone,localAxis,kind,offset,applied} of limbs){
      const wave=Math.sin(time+offset);
      const bend=kind===0?0.39*wave:kind===1?-0.48*Math.max(0,-wave):-0.25*wave;
      bone.quaternion.multiply(applied.setFromAxisAngle(localAxis,bend*strength)).normalize();
    }
    character.position.y=0.027*strength*(1-Math.cos(time*2));
  };
}
const wardrobe=[
  {kurta:true, skin:0xe4beaa, hair:0x443d37, cloth:0xbb9585, width:0.93, chin:-0.28, nose:0.1, beard:0, glasses:false},
  {kurta:false, skin:0xd4ad91, hair:0x969087, cloth:0x647483, width:1.1, chin:0.65, nose:0.3, beard:1, glasses:false},
  {kurta:true, skin:0xf4d0b5, hair:0x27201b, cloth:0x89917c, width:1.05, chin:0.35, nose:-0.15, beard:0.55, glasses:false},
  {kurta:false, skin:0xc59d81, hair:0x382922, cloth:0x6f7963, width:1.02, chin:-0.15, nose:0.45, beard:0.2, glasses:true},
  {kurta:true, skin:0xdeba9d, hair:0xa49a8c, cloth:0xaaa293, width:0.96, chin:0.48, nose:0.1, beard:0.75, glasses:false},
] as const;

function dressCitizen(character:T.Object3D, look:typeof wardrobe[number], scanned:boolean) {
  const finishes=new Map<T.Material,T.Material>();
  character.traverse(node=>{
    if(!(node instanceof T.Mesh)) return;
    if(node.name==='Hero_Glasses') node.visible=look.glasses;
    if(node.name==='Body'&&!scanned){
      const morphs=node.morphTargetInfluences, names=node.morphTargetDictionary;
      if(morphs&&names){
        morphs[names.Chin_Width]=look.chin;
        morphs[names.Nose_Projection]=look.nose;
      }
      if(look.beard){
        node.geometry=node.geometry.clone();
        const positions=node.geometry.getAttribute('position'), colors=new Float32Array(positions.count*3);
        for(let i=0;i<positions.count;i++){
          const x=Math.abs(positions.getX(i)), y=positions.getY(i), z=positions.getZ(i);
          const front=T.MathUtils.smoothstep(z,0.047,0.095);
          const jaw=T.MathUtils.smoothstep(y,1.49,1.515)*(1-T.MathUtils.smoothstep(y,1.546+x*0.48,1.562+x*0.48));
          const moustache=(1-T.MathUtils.smoothstep(Math.abs(y-1.568),0.004,0.012))*(1-T.MathUtils.smoothstep(x,0.024,0.042));
          const shade=1-0.68*look.beard*front*Math.max(jaw,moustache);
          colors.set([shade,shade,shade],i*3);
        }
        node.geometry.setAttribute('color',new T.BufferAttribute(colors,3));
      }
    }
    const finish=(material:T.Material)=>{
      if(!(material instanceof T.MeshStandardMaterial)) return material;
      let copy=finishes.get(material);
      if(copy) return copy;
      if(/^Skin|^Hair|^Kurta|^Shirt/.test(material.name)){
        const colored=material.clone();
        if(material.name.startsWith('Skin')){
          colored.color.setHex(look.skin);
          colored.vertexColors=!scanned&&look.beard>0;
        } else if(material.name.startsWith('Hair')){
          const shade=new T.Color(look.hair);
          if(colored.map) colored.color.lerp(shade,0.53);
          else colored.color.lerp(shade,0.73);
        } else if(/cotton|linen/.test(material.name)) colored.color.lerp(new T.Color(look.cloth),0.78);
        copy=colored;
      } else copy=material;
      finishes.set(material,copy);
      return copy;
    };
    node.material=Array.isArray(node.material)?node.material.map(finish):finish(node.material);
  });
}

function fitScannedHead(character:T.Object3D, scan:T.Object3D) {
  const body=character.getObjectByName('Body') as T.SkinnedMesh;
  const head=character.getObjectByName('head')!;
  const geometry=body.geometry.clone();
  const y=geometry.getAttribute('position');
  const original=geometry.getIndex()!;
  const keep:number[]=[];
  for(let i=0;i<original.count;i+=3){
    const a=original.getX(i), b=original.getX(i+1), c=original.getX(i+2);
    if(Math.min(y.getY(a),y.getY(b),y.getY(c))<1.482) keep.push(a,b,c);
  }
  geometry.setIndex(keep);
  body.geometry=geometry;
  character.traverse(node=>{
    if(/^(Hair_|Brows_|Eye_|Teeth_|Tongue$|Hero_Glasses$)/.test(node.name)) node.visible=false;
  });
  const fitted=scan.clone();
  fitted.traverse(node=>{
    if(node instanceof T.Mesh&&node.material instanceof T.MeshStandardMaterial){
      const skin=node.material.clone();
      skin.color.setHex(0xd2b399);
      skin.normalScale.y*=-1;
      node.material=skin;
    }
  });
  body.parent!.add(fitted);
  head.attach(fitted);
}

export function makePeople(hero:GLTF, kurta:GLTF, sairunHead:GLTF) {
  return function person(citizen:number|null, scale:number, phase:number) {
    const look=citizen===null?null:wardrobe[citizen];
    const asset=look?.kurta?kurta:hero;
    const group=new T.Group(), turn=new T.Group(), character=clone(asset.scene);
    const scanned=citizen===1;
    if(scanned) fitScannedHead(character,sairunHead.scene);
    character.scale.set(scale*(look?.width??1),scale,scale);
    if(look) dressCitizen(character,look,scanned);
    turn.add(character); group.add(turn);
    lightMeshes(character);
    character.traverse(o=>{if(o instanceof T.SkinnedMesh) o.frustumCulled=false;});
    const mixer=new T.AnimationMixer(character);
    const rest=mixer.clipAction(T.AnimationClip.findByName(asset.animations,'Idle_Loop')!);
    const gait=heroGait(character);
    rest.play().time=phase*0.29;
    let facing=0;
    return { group, animate(x:number,y:number,z:number,angle:number,speed:number,dt:number) {
      group.position.set(x,y,z);
      const delta=Math.atan2(Math.sin(angle-facing),Math.cos(angle-facing));
      facing+=delta*(1-Math.exp(-dt*16));
      turn.rotation.y=facing;
      gait(speed,dt,()=>mixer.update(dt));
    }};
  };
}
