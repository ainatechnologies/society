export const home = { x0:-33.68, x1:-22.32, z0:-22.69, z1:-16.68, door:-28, opening:0.85, ceiling:2.93 };
export const cafe = { x0:4.82, x1:15.18, z0:-20.20, z1:-13.24, door:10, opening:1.12, ceiling:3.02 };
export const noticeboard = { x:8.02, z:-11.8 };
export const homeStart = { x:home.door, z:home.z1-2.65 };
const cafeStart = {x:cafe.door,z:cafe.z1-2.65};
const streetStart = {x:-27,z:-4.5};
export const laneBounds = {x0:-40,x1:39,z0:-22.43,z1:19.5};
export const playerRadius = 0.25;
export const defaultYaw = Math.PI;
export const streetYaw = -Math.PI/2;
export function isOnCarriageway(point: {z:number}) {
  return Math.abs(point.z)<7;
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
