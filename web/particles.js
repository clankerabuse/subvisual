"use strict";

// Mirror src/bin/illusion/texture.rs. Both fields use the same pattern.
function particlePattern(style, short) {
  switch (style) {
    case "confetti": return {
      ink:[5,5,12], size:Math.max(5,short/58), density:.87,
      palette:[[38,145,211],[27,86,211],[25,65,201],[44,130,179],
        [211,30,19],[165,17,16],[249,193,64],[235,165,46]]
    };
    case "bubbles": return {
      ink:[4,15,36], size:Math.max(7,short/43), density:1.65, variants:4,
      palette:[[52,201,223],[65,169,235],[126,225,254],[81,227,198],
        [101,123,240],[182,148,252],[53,139,211],[87,185,253]]
    };
    case "starfield": return {
      ink:[14,9,37], size:Math.max(7,short/49), density:2.4, variants:5,
      palette:[[239,223,250],[137,165,254],[115,109,212],[185,142,251],
        [123,100,182],[220,149,224],[152,130,231],[96,130,217]]
    };
    case "pixel-rain": return {
      ink:[3,18,19], size:Math.max(7,short/38), density:2.1, variants:3,
      palette:[[22,212,120],[20,151,101],[61,230,137],[51,175,131],
        [115,245,172],[23,200,166],[76,216,84],[11,125,94]]
    };
    case "fireflies": return {
      ink:[22,9,16], size:Math.max(6,short/51), density:1.7, variants:3,
      palette:[[251,148,40],[255,215,85],[247,99,41],[252,181,43],
        [248,127,32],[255,230,134],[230,83,46],[243,170,61]]
    };
    default: throw Error("Unknown illusion style.");
  }
}

function confettiStamps(size) {
  const stamps = [], radius = Math.ceil(size*.65)+1;
  for (const length of [.89,1,1.11]) {
    for (let angle=0; angle<120; angle++) {
      const t = angle*Math.PI/120, c = Math.cos(t), s = Math.sin(t);
      const stamp = [];
      for (let y=-radius; y<=radius; y++) for (let x=-radius; x<=radius; x++) {
        const corner = size*.05;
        const a = Math.abs(x*c+y*s)-size*length*.5+corner;
        const b = Math.abs(y*c-x*s)-size*.126+corner;
        const dist = Math.min(Math.max(a,b),0)+Math.hypot(Math.max(a,0),Math.max(b,0))-corner;
        const alpha = Math.min(256,Math.round(256*(.5-dist/Math.max(size*.155,1.25))));
        if (alpha>0) stamp.push(x,y,alpha);
      }
      stamps.push(Int16Array.from(stamp));
    }
  }
  return stamps;
}

function particleStamps(style, size, variants) {
  if (style === "confetti") return confettiStamps(size);
  const stamps = [], radius = Math.ceil(size*.65)+1;
  const block = Math.round(size*.25), pitch = block+Math.max(1,Math.round(size*.07));
  for (let variant=0; variant<variants; variant++) {
    const stamp = [];
    for (let y=-radius; y<=radius; y++) for (let x=-radius; x<=radius; x++) {
      const d = Math.hypot(x,y);
      let opacity = 0;
      if (style === "bubbles") {
        const r = size*(.24+variant*.085);
        const rim = .5+size*.055-Math.abs(d-r);
        const glint = .5+size*.09-Math.hypot(x+r*.52,y+r*.52);
        opacity = Math.max(.78*Math.min(1,rim),glint,d < r ? .09 : 0);
      } else if (style === "starfield") {
        if (variant<3) opacity = .5+size*(.09+.04*variant)-d;
        else {
          const r = size*(.43+(variant-3)*.15);
          const edge = Math.max(Math.abs(x),Math.abs(y))+3.2*Math.min(Math.abs(x),Math.abs(y));
          opacity = .5+(r-edge)/3.35;
        }
      } else if (style === "pixel-rain") {
        const length = variant*pitch+block;
        const row = y+Math.floor(length/2), col = x+Math.floor(block/2);
        if (col>=0 && col<block && row>=0 && row<length && row%pitch<block)
          opacity = 1-.28*(variant-Math.floor(row/pitch));
      } else if (style === "fireflies") {
        const r = size*(.105+variant*.045), halo = Math.max(0,1-d/(3*r));
        opacity = Math.max(.5+r-d,.65*halo*halo);
      }
      const alpha = Math.round(256*Math.min(1,opacity));
      if (alpha>0) stamp.push(x,y,alpha);
    }
    stamps.push(Int16Array.from(stamp));
  }
  return stamps;
}

// Each particle has a permanent depth, size and trajectory. The mask only
// decides which centers are visible, even when a video cuts to another shot.
function particleField({width:w, height:h, seed, style="confetti"}) {
  function random() {
    seed = (seed + 0x9e3779b9) >>> 0;
    let z = Math.imul(seed ^ (seed >>> 16), 0x7feb352d);
    z = Math.imul(z ^ (z >>> 15), 0x846ca68b);
    return (z ^ (z >>> 16)) >>> 0;
  }
  const short = Math.min(w,h), speed = Math.max(1,Math.round(short/165));
  const {ink, palette, size, density, variants} = particlePattern(style,short);
  const background = 0xff000000 | ink[0] | ink[1]<<8 | ink[2]<<16;
  const margin = Math.ceil(size), span = w+2*margin, height = h+2*margin;
  const stamps = particleStamps(style,size,variants);

  const area = size*size*(style === "confetti" ? .252 : 1);
  const count = Math.round(2*density*span*height/area), pieces = [];
  for (let i=0; i<count; i++) {
    const color = palette[random()%palette.length], light = .68 + random()%38/100;
    const x = random()%span, y = random()%height;
    const spin = random()%7-3, subject = random()&1, stamp = random()%stamps.length;
    const [r,g,b] = color.map(v=>Math.min(255,Math.round(v*light)));
    pieces.push({x,y,spin,subject,stamp,rb:r|(b<<16),g});
  }
  return (pixels,mask,frame)=>{
    pixels.fill(background);
    const travel = frame*speed;
    let dx = travel, dy = 0;
    switch (style) {
      case "bubbles": dx = 0; dy = -travel; break;
      case "starfield": dy = -Math.floor(travel/2); break;
      case "pixel-rain": dx = 0; dy = travel; break;
      case "fireflies": {
        const phase = (frame%120)*2*Math.PI/120, radius = speed*120/(2*Math.PI);
        dx = Math.round(radius*Math.sin(phase));
        dy = Math.round(radius*(1-Math.cos(phase)));
        break;
      }
    }
    dx %= span;
    dy %= height;
    for (const p of pieces) {
      const x = (p.x+span+(p.subject?dx:-dx))%span-margin;
      const y = (p.y+height+(p.subject?dy:-dy))%height-margin;
      const mx = Math.max(0,Math.min(w-1,x)), my = Math.max(0,Math.min(h-1,y));
      if (mask[my*w+mx] !== p.subject) continue;
      let index = p.stamp;
      if (style === "confetti") {
        const angle = ((index+Math.floor(frame*p.spin/8))%120+120)%120;
        index = index-index%120+angle;
      }
      const stamp = stamps[index];
      for (let j=0; j<stamp.length; j+=3) {
        const px = x+stamp[j], py = y+stamp[j+1];
        if (px<0 || px>=w || py<0 || py>=h) continue;
        const i = py*w+px, dst = pixels[i], a = stamp[j+2], inv = 256-a;
        // Blend red and blue together in separate 16-bit lanes.
        const rb = ((dst&0xff00ff)*inv + p.rb*a) >>> 8;
        const green = ((dst>>>8)&255)*inv + p.g*a;
        pixels[i] = 0xff000000 | (rb&0xff00ff) | (green&0xff00);
      }
    }
  };
}
