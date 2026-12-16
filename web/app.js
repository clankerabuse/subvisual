"use strict";
const $ = id => document.getElementById(id);
let mode = "text", file = null, toastTimer;

function toast(message) {
  $("toast").textContent = message;
  $("toast").classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $("toast").classList.remove("show"), 3200);
}

function setMode(next) {
  mode = next;
  file = null;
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
  $("file-label").textContent = mode === "image" ? "Choose a transparent PNG" : "Choose a silhouette video";
  $("drop-title").textContent = mode === "image" ? "Choose an image" : "Choose a video";
  $("dropzone").querySelector("span:last-child").textContent = mode === "image" ? "or drop a PNG here" : "or drop a video here";
  $("file").accept = mode === "image" ? "image/png,.png" : "video/*,.mov,.mkv";
  $("export").disabled = false;
}

function loadFile(candidate) {
  if (!candidate || mode === "text") return;
  if (candidate.size > 100 * 1024 * 1024) { toast("Files must be 100 MB or smaller."); return; }
  if (mode === "image" && !candidate.name.toLowerCase().endsWith(".png")) { toast("Choose a transparent PNG."); return; }
  file = candidate;
  $("file-name").textContent = candidate.name;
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
  const button = $("export"), dialog = $("export-dialog");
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
$("export").addEventListener("click", createIllusion);
$("close-export").addEventListener("click", () => $("export-dialog").close());
$("export-dialog").addEventListener("cancel", event => { if ($("export").disabled) event.preventDefault(); });
setMode("text");
