import * as T from 'three';
import { GLTFLoader, type GLTF } from 'three/addons/loaders/GLTFLoader.js';
import { clone } from 'three/addons/utils/SkeletonUtils.js';
import streetURL from '../../../../assets/blender/nahrabad_street.glb?url&no-inline';
import streetCollisionURL from '../../../../assets/blender/nahrabad_street_collision.glb?url&no-inline';
import cafeURL from '../../../../assets/blender/nahrabad_cafe_dusk.glb?url&no-inline';
import homeSourceURL from '../../../../assets/exports/environments/nahrabad_k4_master.glb?url&no-inline';
import heroURL from '../../../../assets/characters/nahrabad-hero-01.glb?url&no-inline';
import shalwarURL from '../../../../assets/exports/characters/citizen_shalwar_kameez.glb?url&no-inline';
import casualURL from '../../../../assets/exports/characters/citizen_smart_casual.glb?url&no-inline';
import workURL from '../../../../assets/exports/characters/citizen_workshop_workwear.glb?url&no-inline';
import formalURL from '../../../../assets/exports/characters/citizen_formal_jacket.glb?url&no-inline';
import { rng } from './sim';

export async function loadArt() {
  const loader=new GLTFLoader();
  const [street,streetCollision,cafe,homeSource,hero,...characters]=await Promise.all([streetURL,streetCollisionURL,cafeURL,homeSourceURL,heroURL,shalwarURL,casualURL,workURL,formalURL].map(url=>loader.loadAsync(url)));
  return {street,streetCollision,cafe,homeSource,hero,characters};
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
export function makePeople(assets:GLTF[], hero:GLTF) {
  return function person(model:number, scale:number, phase:number) {
    const isHero=model===assets.length;
    const asset=isHero?hero:assets[model];
    const group=new T.Group(), turn=new T.Group(), character=clone(asset.scene);
    character.scale.setScalar(scale);
    turn.add(character); group.add(turn);
    lightMeshes(character);
    character.traverse(o=>{if(o instanceof T.SkinnedMesh) o.frustumCulled=false;});
    const mixer=new T.AnimationMixer(character);
    const rest=mixer.clipAction(T.AnimationClip.findByName(asset.animations,isHero?'Idle_Loop':'Idle')!);
    const stride=isHero?null:mixer.clipAction(T.AnimationClip.findByName(asset.animations,'Walk')!);
    const gait=isHero?heroGait(character):null;
    rest.play().time=phase*0.29;
    let walking=false, facing=0;
    return { group, animate(x:number,y:number,z:number,angle:number,speed:number,dt:number) {
      group.position.set(x,y,z);
      const delta=Math.atan2(Math.sin(angle-facing),Math.cos(angle-facing));
      facing+=delta*(1-Math.exp(-dt*16));
      turn.rotation.y=facing;
      const moving=speed>0.05;
      if(stride&&moving!==walking){
        const next=moving?stride:rest, prev=moving?rest:stride;
        next.reset().play(); prev.crossFadeTo(next,0.16,false);
        walking=moving;
      }
      if(stride&&moving) stride.timeScale=T.MathUtils.clamp(speed/1.6,0.6,1.85);
      if(gait) gait(speed,dt,()=>mixer.update(dt));
      else mixer.update(dt);
    }};
  };
}
