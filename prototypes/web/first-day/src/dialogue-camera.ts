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
