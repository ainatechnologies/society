export const home = { x0:-33.68, x1:-22.32, z0:-22.69, z1:-16.68, door:-28, opening:0.85, ceiling:2.93 };
export const cafe = { x0:4.82, x1:15.18, z0:-20.20, z1:-13.24, door:10, opening:1.12, ceiling:3.02 };
export const noticeboard = { x:8.02, z:-11.8 };
export const homeStart = { x:home.door, z:home.z1-2.65 };
export const defaultYaw = Math.PI;
export const streetYaw = -Math.PI/2;
export function isOnCarriageway(point: {z:number}) {
  return Math.abs(point.z)<7;
}
export function isInside(room: typeof home, point: {x:number;z:number}) {
  return point.x>room.x0 && point.x<room.x1 && point.z>room.z0 && point.z<room.z1;
}
