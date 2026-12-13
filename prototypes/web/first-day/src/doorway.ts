import * as T from 'three';

type Vertex = { p:number[]; n:number[]; uv:number[] };
type Side = { axis:number; value:number; sign:number };
const interpolate = (a:number[], b:number[], t:number) => a.map((value,i) => value+(b[i]-value)*t);
function split(poly: Vertex[], side:Side): [Vertex[],Vertex[]] {
  const inside:Vertex[]=[], outside:Vertex[]=[];
  let a=poly[poly.length-1], da=(a.p[side.axis]-side.value)*side.sign;
  for(const b of poly) {
    const db=(b.p[side.axis]-side.value)*side.sign;
    if((da>=0)!==(db>=0)) {
      const t=da/(da-db);
      const v={p:interpolate(a.p,b.p,t),n:interpolate(a.n,b.n,t),uv:interpolate(a.uv,b.uv,t)};
      inside.push(v); outside.push(v);
    }
    (db>=0?inside:outside).push(b);
    a=b; da=db;
  }
  return [inside,outside];
}
export function carveOpening(root:T.Object3D, opening:T.Box3) {
  root.updateWorldMatrix(true,true);
  root.traverse(node => {
    if(!(node instanceof T.Mesh)) return;
    const g=node.geometry as T.BufferGeometry;
    const hole=opening.clone().applyMatrix4(node.matrixWorld.clone().invert());
    g.computeBoundingBox();
    if(!g.boundingBox?.intersectsBox(hole)) return;
    const pos=g.getAttribute('position'), normals=g.getAttribute('normal'), uv=g.getAttribute('uv'), index=g.index;
    if(!normals||!uv) return;
    const splitPlanes:Side[]=[];
    for(const [axis,name] of (['x','y','z'] as const).entries()) {
      splitPlanes.push({axis,value:hole.min[name],sign:1},{axis,value:hole.max[name],sign:-1});
    }
    const p:number[]=[],n:number[]=[],u:number[]=[];
    const emit=(poly:Vertex[]) => {
      for(let i=1;i<poly.length-1;i++) for(const v of [poly[0],poly[i],poly[i+1]]) {
        p.push(...v.p); n.push(...v.n); u.push(...v.uv);
      }
    };
    const read=(i:number) => {
      i=index?index.getX(i):i;
      return {p:[pos.getX(i),pos.getY(i),pos.getZ(i)],n:[normals.getX(i),normals.getY(i),normals.getZ(i)],uv:[uv.getX(i),uv.getY(i)]};
    };
    for(let i=0;i<(index?.count??pos.count);i+=3) {
      let poly=[read(i),read(i+1),read(i+2)];
      if(splitPlanes.some(s=>poly.every(v=>(v.p[s.axis]-s.value)*s.sign<0))) {emit(poly);continue;}
      for(const plane of splitPlanes) {
        if(poly.length<3) break;
        const [inside,outside]=split(poly,plane);
        emit(outside); poly=inside;
      }
    }
    const next=new T.BufferGeometry();
    next.setAttribute('position',new T.Float32BufferAttribute(p,3));
    next.setAttribute('normal',new T.Float32BufferAttribute(n,3));
    next.setAttribute('uv',new T.Float32BufferAttribute(u,2));
    node.geometry=next;
    g.dispose();
  });
}

export function openRoomDoor(street:T.Object3D, room:{door:number;opening:number;z1:number}, facadeName:string) {
  const facade=street.getObjectByName(T.PropertyBinding.sanitizeNodeName(facadeName));
  if(!facade) throw new Error(`Missing facade: ${facadeName}`);
  const {door,opening,z1}=room;
  carveOpening(facade,new T.Box3(new T.Vector3(door-opening,0.08,z1-0.48),new T.Vector3(door+opening,2.35,z1+0.46)));
}
