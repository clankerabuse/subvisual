# AGENTS.md — Subvisual

## Mission

Subvisual is a local-first, procedural optical illusion and hidden-image creation toolkit. Its defining feature is imagery or text that becomes perceptible during video playback but is difficult to recognize in any isolated frame. The project explores visual perception, not claims of subconscious persuasion.

Tagline: Create images that exist in perception, not just in pixels.

## Non-negotiable constraints

- No AI APIs, model inference, API keys, paid services, or required cloud backend.
- All generation and rendering must work locally using conventional algorithms.
- Keep user-provided text and images on-device by default.
- Make effects reproducible through explicit parameters and seeded randomness.
- Do not claim that hidden messages reliably influence behavior. Provide a photosensitivity warning and avoid high-contrast flashing defaults.

## First milestone: temporal illusions

Implement a motion-defined text mode inspired by the reference video: apparently random visual texture in a paused frame, with recognizable text emerging during playback. The reference's exact encoding algorithm is unverified; treat the following as an implementation hypothesis, not a reverse-engineered specification.

1. Rasterize user text or an imported silhouette into a binary mask.
2. Generate seeded random-dot or noise textures.
3. Introduce different temporal correlations or coherent motion inside and outside the mask, while matching their per-frame brightness, contrast, and texture statistics. Start with motion-defined figures (kinetic random-dot patterns).
4. Render a sequence at a configurable frame rate. Avoid drawing the text directly into the visible output.
5. Experiment with dot lifetime, displacement, density, noise scale, mask size, and motion contrast to balance playback legibility against still-frame concealment.
6. Verify the result by viewing playback, pausing at arbitrary frames, stepping frame-by-frame, and testing exported video. Compression can introduce visible artifacts or destroy the effect.

### MVP interface

- Text input, font, size, alignment, and optional image mask.
- Live preview with play, pause, restart, and frame stepping.
- Controls for seed, noise density, dot size, motion speed, duration, resolution, and FPS (30/60 as initial options).
- Reset controls and save/load parameter presets.
- Export PNG stills and a video file; prefer WebM initially if browser-based, with MP4 support where local encoding permits.
- Explicit playback warning and a non-flashing static preview before animation starts.

## Future effect modules

- Stereograms: depth-defined hidden imagery.
- Hybrid images and spatial-frequency masking: viewing-distance-dependent imagery.
- Afterimages and chromatic illusions: adaptation and color perception.
- Anamorphic images: viewpoint-dependent geometry.
- Visual steganography: hidden data, clearly distinguished from perceptual illusions.

Do not implement all modes before the temporal MVP works.

## Architecture (proposed, not mandated)

For a greenfield repository, prefer a browser-based TypeScript application using Canvas 2D for the initial renderer, with WebGL or WebGPU only when profiling justifies it. A local Python prototype using NumPy/Pillow is also acceptable for testing algorithms. Inspect existing repository conventions before choosing a stack. Do not add a server unless a concrete requirement warrants one.

Separate effect algorithms, parameter schemas, mask generation, playback, export, and UI. Each effect should expose metadata, defaults, validated parameters, and a deterministic frame renderer. Keep rendering independent of UI state and wall-clock time; derive frame time from frame index and FPS. Reuse buffers and avoid unnecessary per-frame allocations.

## Engineering workflow

- Read existing files and instructions before editing. Preserve unrelated user changes.
- Keep dependencies minimal, explain new dependencies, and prefer maintained open-source libraries.
- Implement small, testable increments. Do not invent completed features or report tests that were not run.
- Document setup, run, test, and export commands in README.md once the stack is selected.
- Add unit tests for seeded reproducibility, mask handling, parameter validation, and frame dimensions. Add integration tests for playback and export where feasible.
- Compare masked/unmasked still-frame luminance and contrast distributions and temporal correlations. These are diagnostic metrics, not proof of perceptual invisibility.
- Manually verify the effect on multiple frames and, when feasible, multiple displays and exported encodings. Record limitations honestly.
- Do not commit generated videos, large assets, secrets, or dependency caches by default.

## MVP acceptance criteria

A user can enter text, generate a reproducible temporal illusion entirely offline, perceive the intended text during playback, pause and inspect individual noise-like frames, adjust effect parameters, and export a playable video that retains the effect. The still-frame concealment and playback legibility must be evaluated empirically; neither is guaranteed for every viewer, display, or codec.
