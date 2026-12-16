# Rendering notes

The [CLI](../src/main.rs) prepares one mesh for each input emoji. The terminal, WebP exporter and MP4 exporter reuse the same meshes and the same frame renderer. A frame is a grid of printable ASCII bytes, so the output layer never needs the original artwork.

## Sampling the artwork

The [catalog reader](../src/emoji/mod.rs) treats each Unicode grapheme cluster as one lookup key. It removes the emoji presentation selector so both forms of a heart resolve to the same SVG. Only the selected SVG is decompressed. The renderer samples it on a 96 × 96 grid and converts the colors to straight-alpha RGBA.

The [geometry code](../src/geometry/mod.rs) stretches foreground contrast and reduces the brightness of cool colors. This helps distinguish, for example, blue tears on a yellow face. Regions with almost constant brightness get a common base tone so that tiny differences in a solid fill stay subtle.

## Turning a silhouette into a relief

Two grid sweeps estimate the distance to transparency. A horizontal or vertical step costs 1 and a diagonal costs √2. A one-pixel transparent border handles artwork that touches the image edge.

For each covered sample, let *r* be the distance inward from the rim in model units and *t* the mean foreground tone in its 3 × 3 neighborhood. The front surface has height

```text
z = depth × √(1 − exp(−4r)) × (0.84 + 0.16t)
```

Height rises quickly at the edge and levels off toward the center. Each grid square becomes two triangles, clipped at the half-opacity contour. The mirrored back shares the contour vertices with the front, including around holes. Summing the cross products of neighboring triangle edges gives area-weighted vertex normals.

This construction preserves the silhouette but cannot infer unseen geometry. A ring painted across a planet stays attached to the surface.

## Projection and lighting

The [renderer](../src/renderer/mod.rs) rotates vertices around the vertical axis. A fixed orthographic scale keeps thin objects from growing as they turn edge-on. In 2D mode the renderer sets depth to zero and uses the unlit foreground tone.

In 3D mode, the diffuse term depends on the angle between a normal and the light. A Blinn–Phong highlight uses the halfway direction between light and viewer.

```text
diffuse   = max(0, normal · light)
highlight = max(0, normal · halfway) ^ 18
intensity = (0.15 + 0.82 × tone) × (0.53 + 0.47 × diffuse) + 0.16 × highlight
```

The renderer adjusts contrast around 0.5, interpolates vertex intensities across each triangle and keeps the closest surface in a depth buffer. Each tall character cell averages two columns by four rows of samples. Empty samples contribute zero, softening the outline.

## Choosing a character

The default palette has 11 marks, from a dot to a capital M. The 25-symbol palette uses five groups with equal ink coverage within each group. The groups cover 8, 14, 20, 26 or 34 pixels in the 8 × 8 export font. A fixed pattern based on cell coordinates picks a character within a group. Holding the pattern steady avoids random flicker between frames.

The [shared rasterizer](../src/output/export.rs) doubles each bitmap row to form an 8 × 16 cell. A spacing value of 1 expands the cell to 10 × 20 without stretching the mark itself.

## Color

The mesh keeps the 96 × 96 artwork, converted once to [Oklab](https://bottosson.github.io/posts/oklab/), and each vertex records where it came from. In color mode the rasterizer also interpolates that position, so every sample looks up the exact texel beneath it. A cell's color is the opacity-weighted mean of its covered samples in Oklab, where red and yellow average to orange rather than brown. Lighting changes only the character, never the color. Monochrome rendering skips the lookup entirely.

The terminal receives 24-bit color when `COLORTERM` advertises it and on Windows, and the nearest xterm 256-color entry otherwise. A color code is sent only when the color changes.

## Timing a sequence

A single emoji makes one full turn in five seconds at normal speed. A sequence uses half-turns and starts with its first face toward the viewer. At 1× speed the first swap happens after 1.25 seconds, then every 2.5 seconds. The last half of the first face wraps around to the beginning.

In a 3D sequence the renderer eases the depth to zero over the last 30° before a swap. The next face regains its depth over the following 30°. This lets the image disappear at the seam without varying the angular speed.

## Export

[WebP](../src/output/webp.rs) loops with transparency. [MP4](../src/output/video.rs) encodes one silent H.264 cycle with a solid background opposite the text color. Both use the same frame timing.

MP4 stores color at half resolution. Each 2 × 2 block takes its color from the glyph pixels alone, so one-pixel strokes keep their saturation instead of mixing with the background. The sequence parameter set declares limited-range BT.709 so players convert colors consistently.

[Back to the README](../README.md)
