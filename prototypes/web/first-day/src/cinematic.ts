import * as T from 'three';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js';
import { GTAOPass } from 'three/addons/postprocessing/GTAOPass.js';
import { OutputPass } from 'three/addons/postprocessing/OutputPass.js';
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js';
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js';
import { FXAAShader } from 'three/addons/shaders/FXAAShader.js';

export function cinematic(host:HTMLElement,scene:T.Scene,camera:T.PerspectiveCamera) {
  const renderer=new T.WebGLRenderer({antialias:true,powerPreference:'high-performance'});
  const ratio=Math.min(window.devicePixelRatio,1.5);
  renderer.setPixelRatio(ratio);
  renderer.outputColorSpace=T.SRGBColorSpace;
  renderer.toneMapping=T.ACESFilmicToneMapping;
  renderer.toneMappingExposure=1.12;
  renderer.shadowMap.enabled=true;
  renderer.shadowMap.type=T.PCFShadowMap;
  host.appendChild(renderer.domElement);

  const room=new RoomEnvironment(), pmrem=new T.PMREMGenerator(renderer);
  scene.environment=pmrem.fromScene(room,0.08).texture;
  scene.environmentIntensity=0.44;
  room.dispose();
  pmrem.dispose();
  const gold=new T.Color(0xd9bc94), blue=new T.Color(0x647ea2);
  const warm=new T.Color(0xffe1c2), cool=new T.Color(0x89aafa);
  const sky=new T.HemisphereLight(0xffe3c0,0x98816d,0.95);
  scene.background=gold.clone();
  const haze=new T.FogExp2(gold,0.018);
  scene.fog=haze;
  scene.add(sky);
  const sun=new T.DirectionalLight(0xffce99,3.4);
  sun.position.set(32,14,23);
  sun.target.position.set(-4,0,-8);
  sun.castShadow=true;
  sun.shadow.mapSize.set(2048,2048);
  Object.assign(sun.shadow.camera,{left:-49,right:39,top:22,bottom:-27,near:1,far:107});
  sun.shadow.camera.updateProjectionMatrix();
  sun.shadow.normalBias=0.032;
  sun.shadow.bias=-0.00018;
  sun.shadow.radius=2.2;
  scene.add(sun,sun.target);

  const size=new T.Vector2();
  let composer:EffectComposer|undefined, fxaa:ShaderPass|undefined, cinema=false;
  let dusk=0;
  const resize=()=>{
    const width=Math.max(1,host.clientWidth), height=Math.max(1,host.clientHeight);
    renderer.setSize(width,height,false);
    camera.aspect=width/height;
    camera.fov=camera.aspect<0.8?66:55;
    camera.updateProjectionMatrix();
    composer?.setSize(width,height);
    renderer.getDrawingBufferSize(size);
    fxaa?.uniforms.resolution.value.set(1/size.x,1/size.y);
  };
  resize();
  window.addEventListener('resize',resize);
  return {
    setDusk(active:boolean,dt:number) {
      dusk=T.MathUtils.lerp(dusk,Number(active),1-Math.exp(-dt*4));
      (scene.background as T.Color).lerpColors(gold,blue,dusk);
      haze.color.copy(scene.background as T.Color);
      sky.color.lerpColors(warm,cool,dusk);
      sun.color.lerpColors(warm,cool,dusk);
      sun.intensity=T.MathUtils.lerp(3.4,0.82,dusk);
      scene.environmentIntensity=T.MathUtils.lerp(0.44,0.30,dusk);
    },
    setQuality(enabled:boolean) {
      cinema=enabled&&renderer.extensions.has('EXT_color_buffer_float');
      if(cinema&&!composer) {
        composer=new EffectComposer(renderer);
        const ao=new GTAOPass(scene,camera,1,1);
        ao.updateGtaoMaterial({radius:0.45,distanceExponent:1.5,thickness:0.9,samples:8});
        ao.updatePdMaterial({radius:3,samples:8});
        ao.blendIntensity=0.53;
        fxaa=new ShaderPass(FXAAShader);
        composer.addPass(new RenderPass(scene,camera));
        composer.addPass(ao);
        composer.addPass(new OutputPass());
        composer.addPass(fxaa);
        resize();
      }
      return cinema;
    },
    render() {
      if(cinema) composer!.render();
      else renderer.render(scene,camera);
    },
  };
}
