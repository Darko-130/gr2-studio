# GR2 Studio rule sheet

**English** · [Deutsch](MECHANICS.de.md)

All addresses refer to the 64-bit library `granny2_x64.dll` (version 2.11.8, base 0x180000000).
"Header" means the supplied C header file, "samples" the GR2 files from the package.
Values without a source are marked *estimated* or *own choice*.

## 1. File frame (0x18002f6d0, 0x18002eb20, 0x18002d5f0, 0x18002d910, 0x18002d4e0)

| Offset | Content |
|---|---|
| 0 | Signature, 16 bytes; sets byte order and pointer width (table at file offset 0x8fc50) |
| 16 | Size of the header including the section table, packing form, 2 empty words |
| 32 | Version, total size, checksum, offset of the section table (counted from 32), number of sections |
| 52 | Reference to the root description (section, offset), reference to the root object |
| 68 | File layout tag, 4 free tags; from version 7 also the checksum of the text file and 3 empty words |

- Header: 72 bytes in version 7, 56 bytes in version 6. Then 44 bytes per section.
- Checksum (0x1800272a0): CRC-32 with polynomial 0xEDB88320, start and end inverted, over everything after the header. Confirmed on all samples.
- Section: compression method, offset, packed size, unpacked size, alignment, start of the 16-bit values, start of the 8-bit values, pointer table (offset, count), table of mixed number widths (offset, count).
- Pointer table: 12 bytes per entry = position in the section, target section, target offset.
- Table of mixed widths: 16 bytes = count, offset, reference to the description. Only needed when changing the byte order.
- 8 standard sections: main, rigid vertices, rigid indices, deformable vertices, deformable indices, textures, discardable (descriptions), not loaded.
- Type description: 32 bytes per field at 32 bits, 44 at 64 bits: kind, name, target type, count, 3 extra words, reserved. Fields follow each other without gaps.
- External texts (0x18005f1a0): if the checksum of the text file is not 0, the file holds numbers instead of text pointers; the matching `.gsd` carries the same checksum.
- Field names in the file differ from the header: `Transform`, `InverseWorldTransform`, `Map`, `AccumulationFlags`. `Indices16` is described as int16, but 0…65535 is meant. Source: static description from 0x1800b4300; this program's export matches it line by line.

## 2. Compression methods

| No. | Name | Status |
|---|---|---|
| 0 | none | read and write |
| 1 | Oodle0 | not supported, does not occur in any sample |
| 2 | Oodle1 | read, confirmed on all samples |
| 3, 4 | BitKnit, BitKnit2 | read, only tested with self-made data (no sample available) |

**Oodle1** (0x18004df90; step 0x180078ec0; models 0x18007f6b0, 0x18007f2e0, 0x18007f9e0, 0x18007fb40; range coder 0x180077f10, 0x180078350, 0x1800780b0, 0x180078080)
- 36-byte prefix: three stages (32-, 16-, 8-bit area) of three words each.
- 4 value models, chosen by output position modulo 4; 65 length models, chosen by the previous length.
- Long repeats: 128, 192, 256, 512 bytes (0x1800b8bd8).

**BitKnit** (0x180077bb0, 0x180075250, 0x180074f40, 0x180074680; models 0x1800770f0, 0x180077580)
- Magic word 0x75B1, blocks of 64 KiB, two interleaved rANS states, 15-bit frequencies.
- Adaptation every 0x400 symbols, step 0x1F, increments 0x2D5, 0x3D9, 0x3EC (0x180073f30, 0x1800741c0, 0x180074080).

## 3. Animation curves (format table 0x1800b08e8, 19 forms)

- Knot spacing of the 8/16-bit forms: `1 / float(stored 16 bits · 65536 as bit pattern)`.
- Rotations (forms 8 and 9: 0x180027390, 0x180027780): three values of 15 or 7 bits plus sign and position bits. `value · scale / (32767 or 127) + offset`; the fourth component follows from the length 1.
- 16 value ranges for rotations (0x180093590): scales √2, √2/2, √2/4, √2/8; entries 8–15 with the sign reversed.
- Further forms: 0x180005e80 (any dimension), 0x180009b80 (scaling), 0x18000c5e0 (position on a straight line).

**Evaluation** (0x18001c6c0, 0x18001c4d0)
- Knot search (0x18000d410, 0x180035040): first knot after the time, at most the last one.
- Degree 0 to 3 as a B-spline; quadratic 0x18001a1b0, cubic 0x18001b320.
- Loop (0x18001beb0): the last knot counts as the first of the next round. The original moves duplicate end knots apart by 0.00001 s to avoid dividing by zero; here the special case gives the same value.
- Neighbouring rotations are placed in the same hemisphere before blending (0x180044680), and the result is brought to length 1.
- Bone track (0x18006b420): rotation, position, scale/shear. If the track is missing, the rest pose applies.

## 4. Skeleton and deformation

- Bone matrix (0x180001090) = translation · rotation · (scale including shear).
- World matrix = initial placement · parent chain. Without the initial placement, some samples are off by metres.
- At rest, the initial placement of the model counts. While an animation moves the root bone, the one of its track group counts instead: the root track already contains the model's. Applying both makes animals such as tiger, lion and horse lie on their side.
- Point = sum over up to 4 bones: weight · world matrix · inverse rest matrix · point. Weights are bytes, sum 255.
- Bone names are case-sensitive (example: "L_Toe" and "L_toe"); tracks are sorted bytewise.
- Axes (0x180014070): target = [right up back]target · [right up back]fileᵀ · (target units / file units), after subtracting the origin.
- Blender: right X, up Z, back −Y, 1 unit = 1 metre.

## 5. Textures

| Encoding | Content | Status |
|---|---|---|
| 1 | Raw data with free bit layout | read, write (RGBA, 8 bits) |
| 2 | S3TC: 0 and 1 = DXT1, 2 = DXT3, 3 = DXT5 | read |
| 3 | Bink (0x180015320) | not supported |
| 4 | YCoCg in DXT5: alpha = brightness, red = Co, green = Cg | read |

Texture coordinates count from the top in the file and from the bottom in Blender (v → 1 − v).

## 6. Export by this program

- Version 7, 32-bit, unpacked, tag 0x80000039, 8 sections, 456-byte header.
- Animations as degree-1 curves with floating-point values. Frames that lie on the straight line between their neighbours are dropped.
- Tolerances (*own choice*): position 0.00001 m, rotation 0.00002, scale 0.0001; at most 240 frames per segment.
- At most 4 weights per point; images are embedded uncompressed.

## 7. Window

- From the manual of the original viewer: tabs at the top, lists at the bottom, button bar on the right, status line; left mouse button = mode, middle = pan, wheel = zoom, Alt combinations, W A S D and R F; clicking an animation plays it, clicking a mesh toggles it.
- *Estimated*: field of view 45°, 0.008 rad per pixel when rotating, zoom 0.0022 per wheel unit, lighting.
- *Own choice*: colours and window frame, sample figure with three animations, saving as GR2, setting up the Blender add-on.

## 8. Tested

- 33 of 34 GR2 samples read, rewritten, read again: same content. File 34 needs a text file that is missing from the package.
- Rest pose of all skeletons against the stored inverse matrices: deviation at most 0.008 file units.
- Blender 4.0.2 on Linux, 8 sample cases: import differs from the Rust core by at most 0.00006 m, export and import round trip by at most 0.00002 m. A scene built in Blender by at most 0.0006 m (weights as bytes).
- Randomly damaged files: about 4200 attempts without a crash.

## 9. Open

- The original library was not run; whether it accepts the exported files has not been tested in practice.
- BitKnit, big-endian files and the add-on on Windows and in other Blender versions are untested.
- Not rebuilt: state machines (GState), most batch tools, Bink textures, Oodle0.

## Save for Blender (GLB) and images next to the file (*own addition, not in the original*)

- A GLB file contains all open figures and every animation that fits one of them. The same rule as for playback decides which track group applies.
- Motion is sampled at 30 frames per second, or at 60 for time steps below 0.03 s.
- A model with only one bone becomes a plain object without a skeleton.
- Missing textures are searched for: in the folder of the GR2 file, in "textures", "texture", "tex" and "images" below it, and along the path noted in the file. If there are several formats, the order is DDS, PNG, TGA, JPG, BMP.
- The alpha channel of the images is missing from the GLB file because in games it often holds gloss values, and Blender would darken the colours with it.
- When saving as GR2, such images stay out; as before, the file only contains their names.
