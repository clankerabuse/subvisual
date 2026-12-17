# Subvisual

Turn a silhouette video into a motion illusion. During playback the shape moves against a field of colored strips. Pause and look for the same shape in a single frame.

**Photosensitivity warning** Moving patterns may cause discomfort or trigger seizures. The script never autoplays its output. Stop viewing if uncomfortable.

## Make an illusion

Install Rust with Cargo and put FFmpeg with libx264 on PATH. For WebM input, also install ffprobe and use an FFmpeg build with libvpx. The first build may download Rust dependencies. All video processing runs locally.

On Windows, drop a mask video onto **illusion.cmd** or run this from the project folder.

~~~powershell
.\illusion.cmd "C:\Videos\flight.mp4"
~~~

The script creates **flight-illusion.mp4** beside the input. To choose the destination, supply a second filename. Existing files are protected.

~~~powershell
.\illusion.cmd "flight.mov" "demo.mp4"
~~~

On any platform, use `cargo run --release --bin illusion -- flight.mov demo.mp4`. After building you can run the executable in `target/release` directly with the same filenames. No server, presets or API keys are involved.

### Preparing the mask

- Use white on black, black on white, a contrasting silhouette on a flat color, or a video with transparent surroundings. Keep the background visible along most of the first frame's border. Ordinary camera footage needs to be converted to a mask first.
- Make the subject large enough for several strips to fit across its narrow features. A 720p or larger source with smooth motion works well. Fine lines, rapid cuts and motion blur can make the shape harder to see.
- The output is silent 60 fps H.264. FFmpeg resamples the whole clip by timestamp, applies rotation and converts to square pixels with even dimensions. Each side must be 16–8192 pixels, up to 16,777,216 pixels total.

### How it works

The renderer uses alpha when it detects transparency. For opaque clips it samples the dominant border color once. The mask selects strip centers from two seeded fields. Both share the same color, size and angle distributions. Strips overlap in random order across the boundary so there is no drawn outline.

The background travels left at about eight pixels per frame at the supplied reference's scale. The foreground follows changes in the silhouette using smoothed row and column shifts. This preserves area as the shape flexes. The tracker limits leftward speed so a left-moving subject stays distinct. This is an approximation of the reference's motion. It cannot recover exact 3D movement from a silhouette.

Play the saved MP4 at normal speed, pause several times and step through adjacent frames. Recheck any version compressed by a sharing service. Display size, frame drops, compression and individual perception affect the result.

### Test the converter

~~~powershell
cargo test --bin illusion
cargo test --test illusion -- --ignored --nocapture
~~~

The second command requires FFmpeg with FFV1 and libx264, plus ffprobe. It encodes a moving mask, decodes the exported MP4 and compares luminance, contrast and motion correlations inside and outside the shape. It also checks timing, blank masks and overwrite protection. These measurements cannot prove a viewer will perceive the illusion.

<details>
<summary>Earlier studio and configurable renderer</summary>

## Start the web studio

Install Rust and Cargo. Install FFmpeg with the libx264 encoder and make sure it is on PATH for video export and video input.

~~~powershell
cargo run --release --bin subvisual-web
~~~

Open **http://127.0.0.1:8765** in your browser. Stop the server with Ctrl+C in the terminal.

The first build downloads Rust dependencies. The studio binds to the loopback interface and processes media on your computer. The browser reads selected files locally for preview. When you export, it sends the source to the local Rust process. Temporary export files are removed after rendering and the temporary workspace is removed on normal server shutdown. No cloud service or API key is required.

## Use the studio

Choose Text, Image or Video. Text and transparent PNG images use the selected duration. Video always renders to the end of the source. The studio uses the same colored-strip renderer as `illusion.cmd` and downloads an MP4 without autoplaying it.

The interface supports files up to 100 MB. Exports require FFmpeg with libx264; WebM input also requires ffprobe and libvpx. Video exports keep the source audio, encoded as AAC, and trim it to the rendered video duration. The video preview plays its audio when you press Play.

**Photosensitivity notice** Moving patterns can cause discomfort or trigger seizures. Preview cautiously and stop if uncomfortable. The studio does not autoplay.

## Command-line renderer

The CLI remains available for batch use.

~~~powershell
cargo run --release -- --input silhouette.png --output illusion.mp4
cargo run --release -- --input keyed.mp4 --video --key 00FF00 --tolerance 95 --output illusion.mp4
cargo run --release -- --input silhouette.png --still frame.png --frame 24
cargo run --release -- --help
~~~

Additional controls include --width, --height, --fps, --seconds, --seed, --texture, --dot-size, --speed and --density. For colored strips use `--texture confetti --dot-size 16 --direction right`. Other choices are `dots` (default), `circles`, `triangles` and `diamonds`. Width and height must be even. Existing output files are not overwritten.

## Rendering

Choose a travel direction for both layers (left by default). Mask speed starts at 4 px/frame and background speed at 1 px/frame. Try swapping them for a slower silhouette, or set background speed to zero to hold it still. Equal speeds hide the mask. The CLI accepts `--direction left --speed 4 --background-speed 1`.

Both layers sample the same seeded texture. The renderer fits whole passes into the clip for both speeds, so static masks loop smoothly. Short clips can show repeated patterns. Colored shapes are selected by center and pieces that would overlap the background are skipped. This can leave small gaps at the mask boundary, especially with large shapes.

The studio rasterizes text in the browser and sends the resulting mask, selected PNG, or source video to the local Rust process. The Rust process uses the same colored-strip renderer as `illusion.cmd`; FFmpeg decodes video and encodes the exported MP4.

The supplied reference video contains fine noise in sampled frames. Its original encoding method remains unverified. Playback legibility and concealment in paused frames depend on the viewer, display, parameters and codec. Check the exported video at normal speed and inspect several stills.

## Development and verification

~~~powershell
cargo test
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo test report_region_statistics -- --nocapture
node --test tests/studio.test.cjs
~~~

The local server uses Axum and Tokio for HTTP and background export, Serde for export requests, and tempfile for temporary workspaces. The interface uses plain HTML, CSS and Canvas 2D with no frontend build step. Assets are embedded in the server binary, so rebuild after editing files in the web directory.

Unit tests cover seeded rendering, dimensions, masking, validation and motion. The diagnostic compares first-frame luminance statistics and motion-aligned matches for a synthetic mask. It cannot establish perceptual invisibility.

PNG and keyed-video export paths were smoke-tested through the local API with FFmpeg. The interface was checked in a browser for source switching, frame stepping and the playback warning. Full visual evaluation across displays and codecs remains outstanding.

</details>
