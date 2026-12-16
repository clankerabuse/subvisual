const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const app = fs.readFileSync("web/app.js","utf8");
const layoutSource = app.slice(app.indexOf("const graphemeSegmenter"),app.indexOf("function drawFitted"));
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
function playbackHarness(loop) {
  const queue=[];
  const state={config:{fps:10,seconds:1},frame:0,mode:"text",playing:false};
  const elements={state:{classList:{add(){}}},play:{setAttribute(){}}, "play-icon":{}};
  const sandbox={state,$:id=>id==="loop"?{checked:loop}:elements[id],
    performance:{now:()=>0},requestAnimationFrame:fn=>(queue.push(fn),1),
    lastFrame:()=>9, pause:()=>{state.playing=false;},renderFrame(){},seekVideo(){}};
  vm.createContext(sandbox);
  vm.runInContext(app.slice(app.indexOf("function startPlayback"),app.indexOf("function togglePlay")),sandbox);
  sandbox.startPlayback();
  queue.shift()(1100);
  return state;
}
test("looping preview restarts at the beginning",()=>{
  const state=playbackHarness(true);
  assert.equal(state.playing,true);
  assert.equal(state.frame,1);
});
test("non-looping preview stops on the last frame",()=>{
  const state=playbackHarness(false);
  assert.equal(state.playing,false);
  assert.equal(state.frame,9);
});
