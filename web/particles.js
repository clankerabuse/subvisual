"use strict";
// A common tile keeps both layers in phase at the seam, even at different speeds.
function motionPlan(c) {
  const vertical=c.direction==="up" || c.direction==="down";
  const sign=c.direction==="left" || c.direction==="up" ? -1 : 1;
  const frames=c.fps*c.seconds, span=vertical?c.height:c.width;
  let divisor=c.speed, remainder=c.background_speed;
  while(remainder) [divisor,remainder]=[remainder,divisor%remainder];
  const travel=frames*divisor, cycles=Math.max(1,Math.round(travel/span));
  const period=Math.max(c.dot_size,Math.round(travel/cycles));
  function shift(frame,speed) {
    const turns=cycles*speed/divisor;
    return sign*(Math.floor((frame%frames)*turns*period/frames)%period);
  }
  return {vertical,period,shift,tw:vertical?c.width:period,th:vertical?period:c.height};
}

// Mirror src/particles.rs. Construct the field and rotated stamps only on edits.
function particleField(c) {
  const {width:w,height:h,density}=c, steps=96;
  const colors=[[56,155,215],[44,93,193],[232,79,58],[244,191,72],
    [38,117,181],[48,76,161],[183,53,52],[204,146,59]];
  const inks=colors.map(color=>Uint32Array.from({length:256},(_,alpha)=>{
    const [r,g,b]=[12,15,26].map((bg,k)=>bg+Math.floor((color[k]-bg)*alpha/255));
    return 0xff000000 | b<<16 | g<<8 | r;
  }));
  let seed=c.seed;
  function random(limit) {
    seed=(seed+0x9e3779b9)>>>0;
    let z=Math.imul(seed^(seed>>>16),0x7feb352d);
    z=Math.imul(z^(z>>>15),0x846ca68b);
    return ((z^(z>>>16))>>>0)%limit;
  }
  const max=Math.max(3,Math.floor(c.dot_size/2)), min=Math.max(3,Math.floor(max*3/5));
  const {vertical,tw,th,shift}=motionPlan(c);
  const occupied=new Uint8Array(tw*th), pieces=[], stamps=[], disks=[];
  for(let r=min;r<=max;r++) {
    const disk=disks[r]=[];
    for(let y=-r;y<r;y++) for(let x=-r;x<r;x++) {
      if((x+.5)**2+(y+.5)**2<=r*r) disk.push(y*w+x);
    }
    for(let angle=0;angle<steps;angle++) {
      const t=angle*2*Math.PI/steps, sin=Math.sin(t), cos=Math.cos(t);
      const stamp=stamps[r*steps+angle]=[];
      for(const offset of disk) {
        const row=Math.round(offset/w), x=offset-row*w+.5, y=row+.5;
        const u=(x*cos+y*sin)/r, v=(y*cos-x*sin)/r;
        let dist;
        switch(c.texture) {
          case "circles": dist=Math.sqrt(u*u+v*v)-.72; break;
          case "triangles": dist=Math.max(.866*Math.abs(u)+.5*v,-v)-.46; break;
          case "diamonds": dist=(Math.abs(u)+1.28*Math.abs(v)-.96)*.62; break;
          default: dist=Math.max(Math.abs(u)-.84,Math.abs(v)-.29);
        }
        const alpha=Math.min(255,Math.round((.5-dist*r)*255));
        if(alpha>0) stamp.push(offset-row*w,row,alpha);
      }
    }
  }
  // Pack the actual silhouettes on a repeating tile, including across its seam.
  const attempts=Math.max(1,Math.floor(tw*th*density*density/(900*max*max)));
  candidate: for(let n=0;n<attempts;n++) {
    const r=min+random(max-min+1), x=random(tw), y=random(th);
    const stamp=stamps[r*steps+random(steps)], ink=inks[random(inks.length)];
    for(let i=0;i<stamp.length;i+=3) {
      const index=((y+stamp[i+1]+th)%th)*tw+(x+stamp[i]+tw)%tw;
      if(occupied[index]) continue candidate;
    }
    for(let i=0;i<stamp.length;i+=3) {
      occupied[((y+stamp[i+1]+th)%th)*tw+(x+stamp[i]+tw)%tw]=1;
    }
    pieces.push({x,y,stamp,ink});
  }
  const bg=0xff1a0f0c;
  return (pixels,mask,frame)=>{
    pixels.fill(bg);
    // Background pieces take priority. Skip a colliding arrival as a unit.
    for(let foreground=0;foreground<=1;foreground++) {
      const offset=shift(frame,foreground?c.speed:c.background_speed);
      const dx=vertical?0:offset, dy=vertical?offset:0;
      for(const piece of pieces) {
        const {stamp,ink}=piece;
        const x0=(piece.x+dx+tw)%tw, y0=(piece.y+dy+th)%th;
        for(let y=y0;y<h;y+=th) placement: for(let x=x0;x<w;x+=tw) {
          if(mask[y*w+x]!==foreground) continue;
          if(foreground) for(let i=0;i<stamp.length;i+=3) {
            const px=x+stamp[i], py=y+stamp[i+1];
            if(px>=0 && px<w && py>=0 && py<h && pixels[py*w+px]!==bg) continue placement;
          }
          for(let i=0;i<stamp.length;i+=3) {
            const px=x+stamp[i], py=y+stamp[i+1];
            if(px>=0 && px<w && py>=0 && py<h) pixels[py*w+px]=ink[stamp[i+2]];
          }
        }
      }
    }
  };
}
