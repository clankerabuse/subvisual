"use strict";
const $ = id => document.getElementById(id);
let mode = "text", file = null, toastTimer;
const previewCanvas = $("preview-canvas");
const previewContext = previewCanvas.getContext("2d", {willReadFrequently:true});
const previewWidth = previewCanvas.width, previewHeight = previewCanvas.height;
const previewPixels = previewContext.createImageData(previewWidth, previewHeight);
const previewWords = new Uint32Array(previewPixels.data.buffer);
let previewMask = new Uint8Array(previewWidth * previewHeight), previewField = null;
let previewFrame = 0, previewPlaying = false, previewTick = 0, previewRequest = 0, previewUrl = null, previewEditTimer, previewToken = 0;
let previewVideo = null, videoDuration = 0, videoFrameCanvas = null, videoFrameContext = null;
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

function makeTextMask() {
  const surface = document.createElement("canvas");
  surface.width = previewWidth; surface.height = previewHeight;
  const ctx = surface.getContext("2d");
  const text = $("source-text").value.trim();
  if (!text) return new Uint8Array(previewWidth * previewHeight);
  const maxWidth = previewWidth * .82;
  const words = text.split(/\s+/);
  let size = 92, lines = [];
  while (size >= 16) {
    ctx.font = `800 ${size}px Arial, sans-serif`;
    lines = []; let line = "";
    for (const word of words) {
      const candidate = line ? `${line} ${word}` : word;
      if (ctx.measureText(candidate).width <= maxWidth) line = candidate;
      else if (line) { lines.push(line); line = word; }
      else { lines.push(word); line = ""; }
    }
    if (line) lines.push(line);
    if (lines.every(part => ctx.measureText(part).width <= maxWidth) && lines.length * size * 1.05 < previewHeight * .8) break;
    size -= 2;
  }
  ctx.font = `800 ${size}px Arial, sans-serif`;
  ctx.textAlign = "center"; ctx.textBaseline = "middle"; ctx.fillStyle = "white";
  lines.forEach((line, i) => ctx.fillText(line, previewWidth / 2, previewHeight / 2 + (i - (lines.length - 1) / 2) * size * 1.05));
  const alpha = ctx.getImageData(0, 0, previewWidth, previewHeight).data;
  const mask = new Uint8Array(previewWidth * previewHeight);
  for (let i = 0; i < mask.length; i++) mask[i] = alpha[i * 4 + 3] > 100 ? 1 : 0;
  return mask;
}

function drawPreview(frame = previewFrame) {
  if (!previewField) return;
  if (mode === "video" && previewVideo && previewVideo.readyState >= 2) {
    if (!videoFrameCanvas) {
      videoFrameCanvas = document.createElement("canvas");
      videoFrameCanvas.width = previewWidth; videoFrameCanvas.height = previewHeight;
      videoFrameContext = videoFrameCanvas.getContext("2d", {willReadFrequently:true});
    }
    const scale = Math.min(previewWidth / previewVideo.videoWidth, previewHeight / previewVideo.videoHeight);
    const w = previewVideo.videoWidth * scale, h = previewVideo.videoHeight * scale;
    videoFrameContext.clearRect(0, 0, previewWidth, previewHeight);
    videoFrameContext.drawImage(previewVideo, (previewWidth - w) / 2, (previewHeight - h) / 2, w, h);
    previewMask = maskFromImageData(videoFrameContext.getImageData(0, 0, previewWidth, previewHeight));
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

function rebuildPreview(mask = makeTextMask(), status = "READY WHEN YOU ARE", detail = "Press START MOTION when you’re ready to view movement.") {
  const token = ++previewToken;
  showPreviewLoading("BUILDING ILLUSION PREVIEW", "Rendering the motion field locally…", "RENDERING PREVIEW");
  requestAnimationFrame(() => setTimeout(() => {
    if (token !== previewToken) return;
    try {
      previewMask = mask;
      previewField = particleField({width:previewWidth,height:previewHeight,fps:30,seconds:8,speed:4,background_speed:1,dot_size:14,seed:51837,density:34,texture:"confetti",direction:"left"});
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

function previewLoop(now) {
  if (!previewPlaying) return;
  if (!previewTick || now - previewTick >= 1000 / 30) {
    if (mode === "video" && previewVideo) {
      if (previewVideo.ended) {
        stopPreview(false);
        $("preview-state").textContent = "VIDEO PREVIEW READY";
        return;
      }
      previewFrame = Math.floor(previewVideo.currentTime * 30);
      drawPreview(previewFrame);
    } else drawPreview(previewFrame++ % 240);
    previewTick = now;
  }
  previewRequest = requestAnimationFrame(previewLoop);
}

function startPreview() {
  if (!previewField || previewCanvas.hidden) return;
  previewPlaying = true; previewTick = 0;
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

function maskFromImageData(imageData) {
  const {data,width,height} = imageData, mask = new Uint8Array(width * height);
  let border = 0, count = 0;
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) if (x < 3 || y < 3 || x >= width - 3 || y >= height - 3) {
    const i = (y * width + x) * 4; border += (data[i] * .2126 + data[i+1] * .7152 + data[i+2] * .0722); count++;
  }
  const background = border / count;
  for (let i = 0; i < mask.length; i++) {
    const p = i * 4, lum = data[p] * .2126 + data[p+1] * .7152 + data[p+2] * .0722;
    mask[i] = data[p+3] > 24 && (data[p+3] < 245 || Math.abs(lum - background) > 38) ? 1 : 0;
  }
  return mask;
}

function previewFile(candidate) {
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
      const surface = document.createElement("canvas"); surface.width = previewWidth; surface.height = previewHeight;
      const ctx = surface.getContext("2d", {willReadFrequently:true});
      const scale = Math.min(previewWidth / sw, previewHeight / sh), w = sw * scale, h = sh * scale;
      ctx.drawImage(source, (previewWidth - w) / 2, (previewHeight - h) / 2, w, h);
      const mask = maskFromImageData(ctx.getImageData(0, 0, previewWidth, previewHeight));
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
      rebuildPreview(mask, videoMode ? "VIDEO PREVIEW READY" : "IMAGE PREVIEW READY", "The illusion preview is ready. Press START MOTION to view it.");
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
  const canvas = document.createElement("canvas");
  canvas.width = 1280;
  canvas.height = 720;
  const context = canvas.getContext("2d");
  const text = $("source-text").value.trim();
  if (!text) throw Error("Enter some text first.");

  const margin = 90, maxWidth = canvas.width - margin * 2;
  const words = text.split(/\s+/);
  let size = 170, lines = [];
  while (size >= 28) {
    context.font = `700 ${size}px Arial, sans-serif`;
    lines = [];
    let line = "";
    for (const word of words) {
      const candidate = line ? `${line} ${word}` : word;
      if (context.measureText(candidate).width <= maxWidth) line = candidate;
      else if (line) { lines.push(line); line = word; }
      else { lines.push(word); line = ""; }
    }
    if (line) lines.push(line);
    if (lines.every(part => context.measureText(part).width <= maxWidth) && lines.length * size * 1.12 <= canvas.height * .78) break;
    size -= 4;
  }
  context.font = `700 ${size}px Arial, sans-serif`;
  context.textAlign = "center";
  context.textBaseline = "middle";
  context.fillStyle = "white";
  const lineHeight = size * 1.12;
  lines.forEach((line, i) => context.fillText(line, canvas.width / 2, canvas.height / 2 + (i - (lines.length - 1) / 2) * lineHeight));
  return new Promise((resolve, reject) => canvas.toBlob(blob => blob ? resolve(blob) : reject(Error("Could not prepare text.")), "image/png"));
}

function outputSettings(id, kind) {
  const seconds = mode === "video" ? null : Number(mode === "text" ? $("duration").value : $("image-seconds").value);
  return {id, kind, seconds};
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
    seekVideo(previewVideo.currentTime + amount / 30);
    $("preview-state").textContent = "FRAME INSPECTION";
    return;
  }
  previewFrame = (previewFrame + amount + 240) % 240;
  drawPreview(previewFrame);
  $("preview-state").textContent = "FRAME INSPECTION";
}
$("step-back").addEventListener("click", () => stepPreview(-1));
$("step-forward").addEventListener("click", () => stepPreview(1));
function seekVideo(time) {
  if (!previewVideo || !videoDuration) return;
  const target = Math.max(0, Math.min(videoDuration, time));
  previewVideo.pause();
  updateVideoTimeline(target);
  const render = () => {
    if (mode !== "video" || !previewField || !previewVideo) return;
    previewFrame = Math.floor(previewVideo.currentTime * 30);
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
setMode("text");
