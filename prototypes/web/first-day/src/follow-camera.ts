import type { Vector3 } from 'three';

const minFollowDistance=1.4;
const fallbackAngles=[0,Math.PI/3,-Math.PI/3,2*Math.PI/3,-2*Math.PI/3,Math.PI];

export function recoverFollowFraming(at:Vector3,target:Vector3,candidate:Vector3,yaw:number,clear:(eye:Vector3)=>void) {
  const originalDistance=at.distanceToSquared(target);
  if(originalDistance>=minFollowDistance**2) return false;
  for(const offset of fallbackAngles){
    const angle=yaw+offset;
    candidate.set(target.x+1.65*Math.sin(angle),target.y+1.35,target.z+1.65*Math.cos(angle));
    clear(candidate);
    if(candidate.distanceToSquared(target)>at.distanceToSquared(target)) at.copy(candidate);
    if(at.distanceToSquared(target)>=minFollowDistance**2) break;
  }
  return at.distanceToSquared(target)>originalDistance;
}
