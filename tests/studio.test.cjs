const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const app = fs.readFileSync("web/app.js","utf8");
const layoutSource = app.slice(app.indexOf("const graphemeSegmenter"),app.indexOf("function textSurface"));
function layoutHarness(text,size) {
  const fields = {"source-text":{value:text},font:{value:"Arial"},align:{value:"center"},"text-size":{value:String(size)}};
  const sandbox = {$:id=>fields[id],Intl};
  vm.createContext(sandbox);
  vm.runInContext(layoutSource,sandbox);
  const drawn=[];
  const context={font:"",measureText(s) {
    const px=Number(this.font.match(/([\d.]+)px/)?.[1] || 10);
    return {width:Array.from(s).length*px*.6};
  },fillText(text,x,y){drawn.push({text,x,y,font:this.font});}};
  return {sandbox,context,drawn};
}
test("wraps words and preserves explicit lines",()=>{
  const {sandbox,context}=layoutHarness("",10);
  context.font="bold 10px Arial";
  assert.deepEqual(Array.from(sandbox.wrapText(context,"one two three\nfour",42)),["one two","three","four"]);
});
test("wraps long words without dropping characters",()=>{
  const {sandbox,context}=layoutHarness("",10);
  context.font="bold 10px Arial";
  const lines=Array.from(sandbox.wrapText(context,"abcdefghij",18));
  assert.equal(lines.join(""),"abcdefghij");
  assert.ok(lines.every(line=>context.measureText(line).width<=18));
});
test("larger sizes wrap and stay on the canvas",()=>{
  const {sandbox,context,drawn}=layoutHarness("A longer sentence that wraps across multiple lines",45);
  sandbox.drawText(context,{width:640,height:360});
  assert.ok(drawn.length>1);
  assert.ok(drawn.every(line=>line.y>0 && line.y<360));
  assert.equal(drawn.map(line=>line.text).join(" "),"A longer sentence that wraps across multiple lines");
});
function playbackHarness(mode, frame) {
  const queue=[], drawn=[];
  const sandbox={mode, previewFrame:frame, previewTick:0, previewPlaying:true,
    previewVideo:{ended:false,currentTime:.5},videoDuration:1,
    $:()=>({value:"1"}),requestAnimationFrame:fn=>queue.push(fn),
    stopPreview(){sandbox.previewPlaying=false;},drawPreview(){drawn.push(sandbox.previewFrame);}};
  vm.createContext(sandbox);
  vm.runInContext(app.slice(app.indexOf("const FPS"),app.indexOf("function startPreview")),sandbox);
  sandbox.previewLoop(1101);
  return {sandbox,queue,drawn};
}
test("looping preview wraps at the selected duration and keeps the displayed index",()=>{
  const {sandbox,queue,drawn}=playbackHarness("text",1);
  assert.equal(sandbox.previewFrame,7);
  queue.shift()(1118);
  assert.deepEqual(drawn,[7,8]);
  sandbox.stopPreview();
  queue.shift()(1150);
  assert.deepEqual(drawn,[7,8]);
});
test("video follows media time and stops when playback ends",()=>{
  const {sandbox,queue,drawn}=playbackHarness("video",0);
  assert.deepEqual(drawn,[30]);
  sandbox.previewVideo.ended=true;
  queue.shift()(1120);
  assert.equal(sandbox.previewPlaying,false);
  assert.equal(queue.length,0);
});
test("both fields move on a stationary mask and seeking reconstructs the same frame",()=>{
  const {particleField}=vm.runInNewContext(fs.readFileSync("web/particles.js","utf8")+";({particleField})");
  const field=particleField({width:192,height:108,seed:42});
  const mask=new Uint8Array(192*108), pixels=new Uint32Array(mask.length);
  for(const layer of [0,1]) {
    mask.fill(layer);
    field(pixels,mask,479);
    const before=pixels.slice();
    field(pixels,mask,480);
    let aligned=0, opposite=0;
    const dx=layer?1:-1;
    for(let i=1;i<mask.length-1;i++) {
      aligned+=before[i]===pixels[i+dx];
      opposite+=before[i]===pixels[i-dx];
    }
    assert.ok(aligned>opposite+mask.length*.4);
    field(pixels,mask,479);
    assert.deepEqual(pixels,before);
  }
});

const styles = ["confetti","bubbles","starfield","pixel-rain","fireflies"];
test("the style menu controls the preview and MP4 for every source",()=>{
  const html = fs.readFileSync("web/index.html","utf8");
  const menu = html.match(/<select id="illusion-style"[^>]*>([\s\S]*?)<\/select>/)[1];
  assert.deepEqual(Array.from(menu.matchAll(/option value="([^"]+)"/g),m=>m[1]),styles);
  const frames = [];
  const sandbox = {styleSelect:{}, $:()=>({value:"3"}), particleField:options=>frames.push(options)};
  vm.createContext(sandbox);
  vm.runInContext(app.slice(app.indexOf("function makeField"),app.indexOf("function updateStyle"))+
    app.slice(app.indexOf("function outputSettings"),app.indexOf("function download")),sandbox);
  for (const style of styles) {
    sandbox.styleSelect.value = style;
    sandbox.makeField(192,108);
    assert.equal(frames.at(-1).style,style);
    for (const mode of ["text","image","video"]) {
      sandbox.mode = mode;
      const settings = sandbox.outputSettings("asset",mode==="video"?"video":"png");
      assert.equal(settings.style,style);
      assert.equal(settings.seconds,mode==="video"?null:3);
    }
  }
});

test("each style has reproducible, opposing motion inside and outside the mask",()=>{
  const {particleField}=vm.runInNewContext(fs.readFileSync("web/particles.js","utf8")+";({particleField})");
  const width=192, height=108, options={width,height,seed:42};
  const mask=Uint8Array.from({length:width*height},(_,i)=>Number(i%width>=width/2));
  const pixels=new Uint32Array(mask.length);
  assert.throws(()=>particleField({...options,style:"invalid"}),/Unknown illusion style/);
  // Subject displacement from frame 495 to 497 at this resolution.
  const offsets={confetti:[2,0],bubbles:[0,-2],starfield:[2,-1],"pixel-rain":[0,2],fireflies:[1,1]};
  for (const style of styles) {
    const field=particleField({...options,style});
    field(pixels,mask,495);
    const before=pixels.slice();
    field(pixels,mask,497);
    const [dx,dy]=offsets[style];
    for (const layer of [0,1]) {
      const delta=(dx+dy*width)*(layer?1:-1);
      let aligned=0, opposite=0, n=0;
      for (let y=8;y<height-8;y++) for (let x=8;x<width/2-8;x++) {
        const i=y*width+x+layer*width/2;
        aligned+=before[i]===pixels[i+delta];
        opposite+=before[i]===pixels[i-delta];
        n++;
      }
      assert.ok(aligned>opposite+n*.2,style+" layer "+layer);
    }
    particleField({...options,style})(pixels,mask,495);
    assert.deepEqual(pixels,before);
    if (style==="confetti") {
      particleField(options)(pixels,mask,495);
      assert.deepEqual(pixels,before);
    }
  }
});
