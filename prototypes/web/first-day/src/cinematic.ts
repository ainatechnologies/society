import * as T from 'three';
import { HDRLoader } from 'three/addons/loaders/HDRLoader.js';
import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js';
import { GTAOPass } from 'three/addons/postprocessing/GTAOPass.js';
import { OutputPass } from 'three/addons/postprocessing/OutputPass.js';
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js';
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js';
import { FXAAShader } from 'three/addons/shaders/FXAAShader.js';

export function loadSky() {
  return new HDRLoader().loadAsync(import.meta.env.BASE_URL+'syferfontein_18d_clear_puresky_1k.hdr');
}

export function cinematic(host:HTMLElement,scene:T.Scene,camera:T.PerspectiveCamera,panorama:T.DataTexture) {
  const renderer=new T.WebGLRenderer({antialias:true,powerPreference:'high-performance'});
  const ratio=Math.min(window.devicePixelRatio,1.5);
  renderer.setPixelRatio(ratio);
  renderer.outputColorSpace=T.SRGBColorSpace;
  renderer.toneMapping=T.ACESFilmicToneMapping;
  renderer.toneMappingExposure=1.12;
  renderer.shadowMap.enabled=true;
  renderer.shadowMap.type=T.PCFShadowMap;
  host.appendChild(renderer.domElement);

  panorama.mapping=T.EquirectangularReflectionMapping;
  const pmrem=new T.PMREMGenerator(renderer);
  scene.environment=pmrem.fromEquirectangular(panorama).texture;
  scene.environmentIntensity=0.25;
  pmrem.dispose();
  const gold=new T.Color(0xded3b9), blue=new T.Color(0x3f557a);
  const warmSky=new T.Color(0xebebdf), warmSun=new T.Color(0xffe4bd), cool=new T.Color(0x8faeff);
  const sky=new T.HemisphereLight(warmSky,0x98816d,0.95);
  scene.background=panorama;
  scene.backgroundIntensity=0.8;
  const streetHaze=0.006;
  const haze=new T.FogExp2(gold,streetHaze);
  scene.fog=haze;
  scene.add(sky);
  const sun=new T.DirectionalLight(warmSun,2.85);
  sun.target.position.set(2,0,0);
  sun.position.copy(sun.target.position).add(new T.Vector3(-0.58,0.31,0.76).multiplyScalar(75));
  sun.castShadow=true;
  sun.shadow.mapSize.set(2048,2048);
  Object.assign(sun.shadow.camera,{left:-48,right:48,top:22,bottom:-27,near:1,far:145});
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
      haze.color.lerpColors(gold,blue,dusk);
      haze.density=T.MathUtils.lerp(streetHaze,0.018,dusk);
      scene.backgroundIntensity=T.MathUtils.lerp(0.8,0.24,dusk);
      renderer.toneMappingExposure=T.MathUtils.lerp(1.03,0.81,dusk);
      sky.color.lerpColors(warmSky,cool,dusk);
      sky.intensity=T.MathUtils.lerp(0.95,0.17,dusk);
      sun.color.lerpColors(warmSun,cool,dusk);
      sun.intensity=T.MathUtils.lerp(2.85,0.19,dusk);
      scene.environmentIntensity=T.MathUtils.lerp(0.25,0.08,dusk);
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
