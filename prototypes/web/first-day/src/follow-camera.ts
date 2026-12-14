import type { Vector3 } from 'three';

const minFollowDistance=1.4;
const maxYawOffset=Math.PI/4;
const fallbackAngles=[0,maxYawOffset,-maxYawOffset];

export function recoverFollowFraming(at:Vector3,target:Vector3,candidate:Vector3,yaw:number,clear:(eye:Vector3)=>void) {
  const originalDistance=at.distanceToSquared(target);
  if(originalDistance>=minFollowDistance**2) return false;
  for(const offset of fallbackAngles){
    const angle=yaw+offset;
    candidate.set(target.x+1.65*Math.sin(angle),target.y+1.55,target.z+1.65*Math.cos(angle));
    clear(candidate);
    const dx=candidate.x-target.x,dz=candidate.z-target.z;
    const horizontal=Math.hypot(dx,dz);
    if(horizontal<1e-6||dx*Math.sin(yaw)+dz*Math.cos(yaw)<horizontal*Math.cos(maxYawOffset)-1e-9) continue;
    if(candidate.distanceToSquared(target)>at.distanceToSquared(target)) at.copy(candidate);
    if(at.distanceToSquared(target)>=minFollowDistance**2) break;
  }
  return at.distanceToSquared(target)>originalDistance;
}
