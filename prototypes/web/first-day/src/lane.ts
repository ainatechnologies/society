export const home = { x0:-33.68, x1:-22.32, z0:-22.69, z1:-16.68, door:-28, opening:0.85, ceiling:2.93 };
export const streetOrigin = -14;
export const cafeOrigin = { x:-7.05, z:-11.35 };
export const cafe = { x0:-10.14, x1:-4.68, z0:-13.79, z1:-8.25, door:-6.7, opening:0.57, ceiling:3.25 };
export const cafeDoorways = [{ x:-8.83, halfWidth:0.57 }, { x:cafe.door, halfWidth:cafe.opening }];
export const cafeCounterOffset = 2.1;
export const noticeboard = { x:-4.3, z:-7.9 };
export const homeStart = { x:home.door, z:home.z1-2.65 };
const cafeStart = {x:cafe.door,z:cafe.z1-2.65};
const streetStart = {x:-27,z:-4.5};
export const laneBounds = {x0:-34,x1:39,z0:-22.43,z1:8.15};
export const playerRadius = 0.25;
export const defaultYaw = Math.PI;
export const streetYaw = -Math.PI/2;
export function isOnCarriageway(point: {z:number}) {
  return Math.abs(point.z)<4.2;
}
export function isInside(room: typeof home, point: {x:number;z:number}) {
  return point.x>room.x0 && point.x<room.x1 && point.z>room.z0 && point.z<room.z1;
}
export function recoverPosition(point: typeof homeStart, blocked: (x:number,z:number,r:number)=>boolean) {
  const {x,z}=point;
  const {x0,x1,z0,z1}=laneBounds;
  const valid=(p:typeof point)=>p.x>=x0&&p.x<=x1&&p.z>=z0&&p.z<=z1&&!blocked(p.x,p.z,playerRadius);
  if(valid(point)) return point;
  const nearRoom=(room:typeof home)=>x>=room.x0-1.5&&x<=room.x1+1.5&&z>=room.z0-1.5&&z<=room.z1+1.5;
  const spawn=nearRoom(home)?homeStart:nearRoom(cafe)?cafeStart:streetStart;
  return {...(valid(spawn)?spawn:streetStart)};
}
