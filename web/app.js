"use strict";
const $ = id => document.getElementById(id);
const styleSelect = $("illusion-style");
let mode = "text", file = null, toastTimer;
const previewCanvas = $("preview-canvas");
const previewContext = previewCanvas.getContext("2d", {willReadFrequently:true});
let previewWidth = previewCanvas.width, previewHeight = previewCanvas.height;
let previewPixels = previewContext.createImageData(previewWidth, previewHeight);
let previewWords = new Uint32Array(previewPixels.data.buffer);
let previewMask = new Uint8Array(previewWidth * previewHeight), previewField = null;
let previewFrame = 0, previewPlaying = false, previewTick = 0, previewRequest = 0, previewUrl = null, previewEditTimer, previewToken = 0;
let previewVideo = null, videoDuration = 0, videoFrameCanvas = null, videoFrameContext = null;
function sizePreview(width, height) {
  if (width === previewWidth && height === previewHeight) return;
  previewCanvas.width = previewWidth = width;
  previewCanvas.height = previewHeight = height;
  previewPixels = previewContext.createImageData(width,height);
  previewWords = new Uint32Array(previewPixels.data.buffer);
  previewMask = new Uint8Array(width*height);
  videoFrameCanvas = null;
}

function formatClock(seconds) {
  const value = Math.max(0, Math.floor(Number(seconds) || 0));
  const hours = Math.floor(value / 3600), minutes = Math.floor(value % 3600 / 60), secs = value % 60;
  return hours ? `${hours}:${String(minutes).padStart(2,"0")}:${String(secs).padStart(2,"0")}` : `${String(minutes).padStart(2,"0")}:${String(secs).padStart(2,"0")}`;
}

function updateVideoTimeline(time = previewVideo?.currentTime || 0) {
  if (!videoDuration) return;
  $("preview-timeline").max = String(videoDuration);
  $("preview-timeline").value = String(Math.max(0, Math.min(videoDuration, time)));
  $("video-current-time").textContent = formatClock(time);
  $("video-total-time").textContent = formatClock(videoDuration);
}

const graphemeSegmenter = new Intl.Segmenter(undefined, {granularity:"grapheme"});

function wrapText(ctx, text, width) {
  const lines = [];
  for (const paragraph of text.split("\n")) {
    let line = "";
    for (const word of paragraph.trim().split(/\s+/)) {
      const next = line ? line+" "+word : word;
      if (ctx.measureText(next).width <= width) { line = next; continue; }
      if (line) lines.push(line);
      line = "";
      for (const {segment} of graphemeSegmenter.segment(word)) {
        if (line && ctx.measureText(line+segment).width > width) {
          lines.push(line);
          line = "";
        }
        line += segment;
      }
    }
    lines.push(line);
  }
  return lines;
}

function drawText(ctx, {width,height}) {
  const text = $("source-text").value.trim();
  if (!text) throw Error("Enter some text first.");
  // Fit complete words first. Only split a word if it would force tiny type.
  ctx.font = "900 100px Arial, sans-serif";
  const widest = Math.max(...text.split(/\s+/).map(word=>ctx.measureText(word).width));
  let size = Math.floor(Math.min(height*.68, Math.max(height*.09,width*90/widest))), lines;
  do {
    ctx.font = "900 "+size+"px Arial, sans-serif";
    lines = wrapText(ctx,text,width*.9);
    if (lines.length*size*1.06 <= height*.88) break;
  } while (--size > 1);
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillStyle = "white";
  lines.forEach((line,i)=>ctx.fillText(line,width/2,height/2+(i-(lines.length-1)/2)*size*1.06));
}

function textSurface() {
  const surface = document.createElement("canvas");
  surface.width = 1280;
  surface.height = 720;
  drawText(surface.getContext("2d"),surface);
  return surface;
}

function makeTextMask() {
  return fittedMask(textSurface(),1280,720,true);
}

function makeField(width, height) {
  return particleField({width, height, seed:42, style:styleSelect.value});
}

function updateStyle() {
  $("style-description").textContent = styleSelect.selectedOptions[0].dataset.description;
  const sample = $("style-sample"), ctx = sample.getContext("2d");
  const {width, height} = sample;
  const image = ctx.createImageData(width,height);
  const field = makeField(width,height);
  field(new Uint32Array(image.data.buffer), new Uint8Array(width*height), 0);
  ctx.putImageData(image,0,0);

  // A pending source load will use the latest selection when it finishes.
  // Otherwise keep the current mask, frame and playback state.
  if (!previewField || previewCanvas.hidden) return;
  previewField = makeField(previewWidth,previewHeight);
  drawPreview();
  $("preview-overlay").hidden = true;
}

function drawPreview(frame = previewFrame) {
  if (!previewField) return;
  if (mode === "video" && previewVideo && previewVideo.readyState >= 2) {
    previewMask = fittedMask(previewVideo,previewVideo.videoWidth,previewVideo.videoHeight);
    updateVideoTimeline();
  }
  previewField(previewWords, previewMask, frame);
  previewContext.putImageData(previewPixels, 0, 0);
  $("frame-counter").innerHTML = `FRAME <b>${String(frame).padStart(3, "0")}</b>`;
}

function setPreviewControls(ready) {
  $("play-preview").disabled = !ready;
  updatePlayButton();
  $("step-back").disabled = !ready;
  $("step-forward").disabled = !ready;
  $("restart-preview").disabled = !ready;
}

function updatePlayButton() {
  const playing = previewPlaying;
  $("play-icon").textContent = playing ? "||" : ">";
  $("play-preview").setAttribute("aria-label", playing ? "Pause preview" : "Play preview");
  $("play-preview").title = playing ? "Pause preview" : "Play preview";
}

function showPreviewLoading(title, detail, status) {
  previewPlaying = false;
  cancelAnimationFrame(previewRequest);
  if (previewVideo) previewVideo.pause();
  $("preview-canvas").hidden = true;
  $("preview-overlay").hidden = false;
  $("preview-overlay").classList.add("loading");
  $("preview-overlay").querySelector("strong").textContent = title;
  $("preview-overlay").querySelector("span:last-child").textContent = detail;
  $("preview-state").textContent = status;
  $("video-timeline").hidden = true;
  setPreviewControls(false);
}

function showPreviewError(message) {
  previewPlaying = false;
  $("preview-canvas").hidden = true;
  $("preview-overlay").hidden = false;
  $("preview-overlay").classList.remove("loading");
  $("preview-overlay").querySelector("strong").textContent = "PREVIEW UNAVAILABLE";
  $("preview-overlay").querySelector("span:last-child").textContent = message;
  $("preview-state").textContent = "COULD NOT BUILD PREVIEW";
  $("video-timeline").hidden = true;
  setPreviewControls(false);
}

function showPreviewEmpty(title, detail, status) {
  previewField = null;
  previewCanvas.hidden = true;
  $("preview-overlay").hidden = false;
  $("preview-overlay").classList.remove("loading");
  $("preview-overlay").querySelector("strong").textContent = title;
  $("preview-overlay").querySelector("span:last-child").textContent = detail;
  $("preview-state").textContent = status;
  $("video-timeline").hidden = true;
  setPreviewControls(false);
}

function rebuildPreview(mask = makeTextMask(), status = "READY WHEN YOU ARE", detail = "Press Play when you’re ready to view movement.") {
  const token = ++previewToken;
  showPreviewLoading("BUILDING ILLUSION PREVIEW", "Rendering the motion field locally…", "RENDERING PREVIEW");
  requestAnimationFrame(() => setTimeout(() => {
    if (token !== previewToken) return;
    try {
      previewMask = mask;
      previewField = makeField(previewWidth,previewHeight);
      previewFrame = 0;
      drawPreview(0);
      previewCanvas.hidden = false;
      $("preview-overlay").classList.remove("loading");
      $("preview-overlay").hidden = false;
      $("preview-overlay").querySelector("strong").textContent = "ILLUSION READY";
      $("preview-overlay").querySelector("span:last-child").textContent = detail;
      $("preview-state").textContent = status;
      $("video-timeline").hidden = mode !== "video" || !videoDuration;
      if (mode === "video") updateVideoTimeline();
      setPreviewControls(true);
    } catch (error) {
      showPreviewError(error.message || "Try a different image or video format.");
    }
  }, 0));
}

function stopPreview(showStatic = true) {
  previewPlaying = false;
  cancelAnimationFrame(previewRequest);
  if (previewVideo) previewVideo.pause();
  $("play-preview").disabled = previewCanvas.hidden;
  updatePlayButton();
  $("preview-state").textContent = "PREVIEW PAUSED";
  if (showStatic) $("preview-overlay").hidden = false;
}

const FPS = 60;
function previewLength() {
  return Math.max(1, Math.round(FPS * Number(mode === "video" ? videoDuration : $(mode === "text" ? "duration" : "image-seconds").value)));
}

function previewLoop(now) {
  if (!previewPlaying) return;
  let next;
  if (mode === "video" && previewVideo) {
    if (previewVideo.ended) {
      stopPreview(false);
      $("preview-state").textContent = "VIDEO PREVIEW READY";
      return;
    }
    next = Math.min(previewLength()-1,Math.floor(previewVideo.currentTime*FPS));
  } else {
    // Keep fractional time across callbacks, including on 120/144 Hz displays.
    const elapsed = Math.floor((now-previewTick)*FPS/1000);
    if (elapsed > 0) previewTick += elapsed*1000/FPS;
    next = (previewFrame+Math.max(0,elapsed))%previewLength();
  }
  if (next !== previewFrame) {
    previewFrame = next;
    drawPreview();
  }
  previewRequest = requestAnimationFrame(previewLoop);
}

function startPreview() {
  if (!previewField || previewCanvas.hidden) return;
  previewPlaying = true; previewTick = performance.now();
  $("preview-overlay").hidden = true;
  $("preview-state").textContent = "MOTION PREVIEW / PLAYING";
  $("play-preview").disabled = false;
  updatePlayButton();
  if (mode === "video" && previewVideo) {
    if (previewVideo.ended) previewVideo.currentTime = 0;
    previewVideo.play().catch(error => {
      if (!previewPlaying) return;
      previewPlaying = false;
      showPreviewError(error.message || "Could not play this video preview.");
    });
  }
  previewRequest = requestAnimationFrame(previewLoop);
}

// Sample only source pixels. Letterbox bars must never vote for the background.
let matte = {};
function fittedMask(source, sw, sh, text = false) {
  if (!videoFrameCanvas) {
    videoFrameCanvas = document.createElement("canvas");
    videoFrameCanvas.width = previewWidth;
    videoFrameCanvas.height = previewHeight;
    videoFrameContext = videoFrameCanvas.getContext("2d", {willReadFrequently:true});
  }
  const scale = Math.min(previewWidth/sw,previewHeight/sh);
  const w = Math.max(1,Math.round(sw*scale)), h = Math.max(1,Math.round(sh*scale));
  const left = (previewWidth-w)>>1, top = (previewHeight-h)>>1;
  const ctx = videoFrameContext;
  ctx.clearRect(0,0,w,h);
  ctx.drawImage(source,0,0,w,h);
  const {data} = ctx.getImageData(0,0,w,h);
  if (!matte.transparent && !text) {
    for (let i=3; i<data.length; i+=4) {
      if (data[i]<128) { matte.transparent = true; break; }
    }
    if (!matte.background) matte.background = borderColor(data,w,h);
  }
  const [r,g,b] = matte.background || [0,0,0];
  previewMask.fill(0);
  for (let y=0,i=0; y<h; y++) for (let x=0; x<w; x++,i+=4) {
    previewMask[(y+top)*previewWidth+left+x] = text || matte.transparent
      ? data[i+3]>=128
      : Math.max(Math.abs(data[i]-r),Math.abs(data[i+1]-g),Math.abs(data[i+2]-b))>=96;
  }
  return previewMask;
}

function borderColor(data,w,h) {
  const bins = new Uint32Array(4096);
  let best = 0, color;
  function vote(i) {
    const r = data[i], g = data[i+1], b = data[i+2];
    const key = (r>>4)*256+(g>>4)*16+(b>>4);
    if (++bins[key]>best) { best = bins[key]; color = [r,g,b]; }
  }
  for (let y=0; y<h; y++) { vote(y*w*4); vote((y*w+w-1)*4); }
  for (const row of [0,h-1]) for (let x=0; x<w; x++) vote((row*w+x)*4);
  return color;
}

function previewFile(candidate) {
  matte = {};
  if (previewVideo) previewVideo.pause();
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  const token = ++previewToken;
  const videoMode = mode === "video";
  showPreviewLoading(videoMode ? "DECODING VIDEO" : "READING PNG MASK", videoMode ? "Loading a clear frame from this video…" : "Preparing the image mask…", videoMode ? "LOADING VIDEO" : "LOADING IMAGE");
  previewUrl = URL.createObjectURL(candidate);
  const source = document.createElement(videoMode ? "video" : "img");
  if (videoMode) {
    previewVideo = source;
    videoDuration = 0;
    source.addEventListener("loadedmetadata", () => {
      if (previewVideo !== source || !Number.isFinite(source.duration)) return;
      videoDuration = source.duration;
      updateVideoTimeline();
    }, {once:true});
  }
  let consumed = false;
  const timeout = setTimeout(() => {
    if (consumed || token !== previewToken) return;
    consumed = true;
    showPreviewError("This preview is taking too long. Try a shorter clip or a common MP4/MOV format.");
  }, 30000);
  const ready = () => {
    if (consumed || token !== previewToken) return;
    try {
      const sw = source.videoWidth || source.naturalWidth, sh = source.videoHeight || source.naturalHeight;
      if (!sw || !sh) throw Error("This file has no readable video frame.");
      if (videoMode) {
        const scale = Math.min(768/sw,432/sh);
        sizePreview(Math.max(1,Math.round(sw*scale)),Math.max(1,Math.round(sh*scale)));
      }
      const mask = fittedMask(source,sw,sh);
      if (!mask.some(Boolean) && videoMode) {
        const nextTime = [0.1, 0.25, 0.5, 1, 2].find(time => time > source.currentTime + .02 && time < source.duration);
        if (nextTime !== undefined) {
          source.addEventListener("seeked", ready, {once:true});
          source.currentTime = nextTime;
          return;
        }
      }
      if (!mask.some(Boolean)) throw Error(videoMode ? "No silhouette found in the sampled frames. Use a clear, high contrast mask." : "No silhouette found. Use a transparent PNG or a high contrast mask.");
      consumed = true;
      clearTimeout(timeout);
      if (videoMode && source.currentTime > .02) {
        source.addEventListener("seeked", () => {
          if (previewVideo === source && mode === "video" && previewField) drawPreview(0);
        }, {once:true});
        source.currentTime = 0;
      }
      rebuildPreview(mask, videoMode ? "VIDEO PREVIEW READY" : "IMAGE PREVIEW READY", "The illusion preview is ready. Press Play to view it.");
    } catch (error) {
      consumed = true;
      clearTimeout(timeout);
      if (token === previewToken) showPreviewError(error.message || "Try a different image or video format.");
    }
  };
  const failed = () => {
    if (consumed || token !== previewToken) return;
    consumed = true;
    clearTimeout(timeout);
    showPreviewError(videoMode ? "This browser couldn’t decode the video. Try an MP4 or MOV file." : "Could not read this PNG. Try another image.");
  };
  if (videoMode) {
    source.muted = false; source.playsInline = true; source.preload = "auto";
    source.addEventListener("loadeddata", ready, {once:true});
  } else source.addEventListener("load", ready, {once:true});
  source.addEventListener("error", failed, {once:true});
  source.src = previewUrl;
  if (videoMode) source.load();
}

function toast(message) {
  $("toast").textContent = message;
  $("toast").classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $("toast").classList.remove("show"), 3200);
}

function setMode(next) {
  mode = next;
  file = null;
  clearTimeout(previewEditTimer);
  previewToken++;
  stopPreview(false);
  if (previewUrl) { URL.revokeObjectURL(previewUrl); previewUrl = null; }
  $("file").value = "";
  $("file-name").textContent = "";
  document.querySelectorAll(".tab").forEach(button => {
    const active = button.dataset.mode === mode;
    button.classList.toggle("active", active);
    button.setAttribute("aria-selected", String(active));
  });
  $("text-settings").hidden = mode !== "text";
  $("file-settings").hidden = mode === "text";
  $("image-duration").hidden = mode === "video";
  $("video-note").hidden = mode !== "video";
  $("video-timeline").hidden = true;
  previewVideo = null;
  videoDuration = 0;
  videoFrameCanvas = null;
  videoFrameContext = null;
  $("file-label").textContent = mode === "image" ? "PNG silhouette (transparent background preferred)" : "Silhouette video (MP4, MOV or WebM)";
  $("drop-title").textContent = mode === "image" ? "Choose a PNG mask" : "Choose a silhouette video";
  $("dropzone").querySelector("span:last-child").textContent = mode === "image" ? "CLICK TO BROWSE OR DROP A PNG" : "CLICK TO BROWSE OR DROP A VIDEO";
  $("file").accept = mode === "image" ? "image/png,.png" : "video/*,.mov,.mkv";
  $("export-button").disabled = false;
  sizePreview(768,432);
  if (mode === "text") rebuildPreview();
  else showPreviewEmpty("CHOOSE A SOURCE FILE", "Add a local mask to build its illusion preview.", "WAITING FOR A FILE");
}

function loadFile(candidate) {
  if (!candidate || mode === "text") return;
  if (candidate.size > 100 * 1024 * 1024) { toast("Files must be 100 MB or smaller."); return; }
  if (mode === "image" && !candidate.name.toLowerCase().endsWith(".png")) { toast("Choose a transparent PNG."); return; }
  file = candidate;
  $("file-name").textContent = candidate.name;
  previewFile(candidate);
}

function textMask() {
  const canvas = textSurface();
  return new Promise((resolve, reject) => canvas.toBlob(blob => blob ? resolve(blob) : reject(Error("Could not prepare text.")), "image/png"));
}

function outputSettings(id, kind) {
  const seconds = mode === "video" ? null : Number(mode === "text" ? $("duration").value : $("image-seconds").value);
  return {id, kind, seconds, style:styleSelect.value};
}

function download(blob, name) {
  const url = URL.createObjectURL(blob), link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

async function createIllusion() {
  if (mode !== "text" && !file) { toast(mode === "image" ? "Choose a PNG first." : "Choose a video first."); return; }
  const button = $("export-button"), dialog = $("export-dialog");
  button.disabled = true;
  $("export-title").textContent = "Creating your illusion";
  $("export-message").textContent = mode === "video"
    ? "Rendering the full video on this computer. Keep this page open until the download starts."
    : "Rendering and encoding on this computer. Keep this page open until the download starts.";
  $("export-progress").hidden = false;
  $("close-export").hidden = true;
  dialog.showModal();

  let id;
  try {
    const kind = mode === "video" ? "video" : "png";
    const source = mode === "text" ? await textMask() : file;
    const uploaded = await fetch(`/api/assets?kind=${kind}`, {method:"POST", body:source});
    if (!uploaded.ok) throw Error(await uploaded.text());
    id = (await uploaded.json()).id;
    const response = await fetch("/api/export", {
      method:"POST", headers:{"Content-Type":"application/json"},
      body:JSON.stringify(outputSettings(id,kind))
    });
    if (!response.ok) throw Error(await response.text());
    download(await response.blob(), mode === "video" ? `${file.name.replace(/\.[^.]+$/, "")}-illusion.mp4` : "subvisual-illusion.mp4");
    $("export-title").textContent = "Your illusion is ready";
    $("export-message").textContent = "The MP4 has been downloaded. Playback does not start automatically.";
  } catch (error) {
    $("export-title").textContent = "Could not create the illusion";
    $("export-message").textContent = error.message || "Check that FFmpeg is installed and try again.";
  } finally {
    if (id) fetch(`/api/assets/${encodeURIComponent(id)}`, {method:"DELETE"}).catch(() => {});
    $("export-progress").hidden = true;
    $("close-export").hidden = false;
    button.disabled = false;
  }
}

document.querySelectorAll(".tab").forEach(button => button.addEventListener("click", () => setMode(button.dataset.mode)));
styleSelect.addEventListener("change", updateStyle);
$("file").addEventListener("change", event => loadFile(event.target.files[0]));
const dropzone = $("dropzone");
["dragenter", "dragover"].forEach(type => dropzone.addEventListener(type, event => { event.preventDefault(); dropzone.classList.add("dragging"); }));
["dragleave", "drop"].forEach(type => dropzone.addEventListener(type, event => { event.preventDefault(); dropzone.classList.remove("dragging"); }));
dropzone.addEventListener("drop", event => loadFile(event.dataTransfer.files[0]));
$("export-button").addEventListener("click", createIllusion);
$("source-text").addEventListener("input", () => {
  previewToken++;
  stopPreview(false);
  showPreviewLoading("UPDATING PREVIEW", "Rebuilding the mask from your text…", "UPDATING PREVIEW");
  clearTimeout(previewEditTimer);
  previewEditTimer = setTimeout(() => {
    if (!$("source-text").value.trim()) showPreviewEmpty("ADD TEXT TO PREVIEW", "Type a word or short phrase to create a mask.", "WAITING FOR TEXT");
    else rebuildPreview();
  }, 180);
});
$("play-preview").addEventListener("click", () => previewPlaying ? stopPreview(false) : startPreview());
$("restart-preview").addEventListener("click", () => {
  stopPreview(false);
  $("preview-overlay").hidden = true;
  previewFrame = 0;
  if (mode === "video" && previewVideo) seekVideo(0);
  else drawPreview(0);
  $("preview-state").textContent = "FRAME INSPECTION";
});
function stepPreview(amount) {
  stopPreview(false);
  $("preview-overlay").hidden = true;
  if (mode === "video" && previewVideo) {
    seekVideo((previewFrame + amount) / FPS);
    $("preview-state").textContent = "FRAME INSPECTION";
    return;
  }
  previewFrame = (previewFrame + amount + previewLength()) % previewLength();
  drawPreview(previewFrame);
  $("preview-state").textContent = "FRAME INSPECTION";
}
$("step-back").addEventListener("click", () => stepPreview(-1));
$("step-forward").addEventListener("click", () => stepPreview(1));
function seekVideo(time) {
  if (!previewVideo || !videoDuration) return;
  const target = Math.max(0, Math.min(previewLength()-1, Math.round(time*FPS))) / FPS;
  previewVideo.pause();
  updateVideoTimeline(target);
  const render = () => {
    if (mode !== "video" || !previewField || !previewVideo) return;
    previewFrame = Math.round(target * FPS);
    drawPreview(previewFrame);
    $("preview-overlay").hidden = true;
  };
  if (Math.abs(previewVideo.currentTime - target) < .005) render();
  else {
    previewVideo.addEventListener("seeked", render, {once:true});
    previewVideo.currentTime = target;
  }
}
$("preview-timeline").addEventListener("input", event => {
  if (previewPlaying) stopPreview(false);
  seekVideo(Number(event.target.value));
  $("preview-state").textContent = "FRAME INSPECTION";
});
$("close-export").addEventListener("click", () => $("export-dialog").close());
$("export-dialog").addEventListener("cancel", event => { if ($("export-button").disabled) event.preventDefault(); });
updateStyle();
setMode("text");
