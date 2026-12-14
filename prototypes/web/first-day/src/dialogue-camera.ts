import * as T from 'three';

type Point = { x:number; z:number };

export function dialogueFraming(player:Point, speaker:Point, yaw:number) {
  const center={x:(player.x+speaker.x)/2,z:(player.z+speaker.z)/2};
  const dx=player.x-speaker.x, dz=player.z-speaker.z;
  const axis=Math.hypot(dx,dz)>0.01?Math.atan2(dx,dz):yaw+Math.PI/2;
  const positions=[0,0.45,-0.45,0.85,-0.85].flatMap(offset=>
    [1,-1].map(side=>{
      const angle=axis+side*Math.PI/2+offset;
      return {x:center.x+Math.sin(angle)*3.65,z:center.z+Math.cos(angle)*3.65};
    })
  );
  return {center,positions};
}

export function dialogueSightline(roots:T.Object3D[],ignoreContaining=(mesh:T.Mesh)=>false) {
  const opaque=new T.MeshBasicMaterial({side:T.DoubleSide});
  const meshes:T.Mesh[]=[];
  const containingBounds=new Map<T.Object3D,{bounds:T.Box3; inverse:T.Matrix4}>();
  for(const root of roots){
    root.updateWorldMatrix(true,true);
    root.traverse(node=>{
      if(!(node instanceof T.Mesh)||![node.material].flat().some(m=>!m.transparent)) return;
      const mesh=new T.Mesh(node.geometry,opaque);
      mesh.matrixWorld.copy(node.matrixWorld);
      meshes.push(mesh);
      if(ignoreContaining(node)){
        if(!mesh.geometry.boundingBox) mesh.geometry.computeBoundingBox();
        if(mesh.geometry.boundingBox) containingBounds.set(mesh,{bounds:mesh.geometry.boundingBox,inverse:mesh.matrixWorld.clone().invert()});
      }
    });
  }
  const ray=new T.Raycaster(), hits:T.Intersection[]=[], localOrigin=new T.Vector3();
  return (from:T.Vector3,to:T.Vector3,padding=0)=>{
    const direction=ray.ray.direction.subVectors(to,from);
    const distance=direction.length();
    if(distance<0.001) return 1;
    ray.ray.origin.copy(from);
    direction.divideScalar(distance);
    ray.far=distance;
    hits.length=0;
    ray.intersectObjects(meshes,false,hits);
    const hit=hits.find(({object})=>{
      const volume=containingBounds.get(object);
      return !volume||!volume.bounds.containsPoint(localOrigin.copy(from).applyMatrix4(volume.inverse));
    });
    return hit?Math.max(0,hit.distance-padding)/distance:1;
  };
}
