# The GPU cost of a frame on every chip

Task T146 of release 0.2. This spec makes the GPU work of a frame generic. The scanout buffers take a layout that the driver offers for its plane, on every driver. The frame does no GPU work that the picture does not need. A GPU time per frame shows in `neptronctl stats`. A plan measures the result on the Pi 4, the Pi 5 and the bench PC against RetroArch.

Status: design, decided. The owner answered the questions of section 9 on 2026-12-11.

## 0. Why

The owner does not want an optimization for one CPU or one GPU. The system must not run badly on other chips. RetroArch runs the same game with fewer missed frames.

T145 measured the bench PC (Intel HD 530, a 2560x1440 panel, Ikaruga on Flycast at 3x):

| GPU work of one frame | Linear buffers | X-tiled buffers |
| --- | --- | --- |
| The clear of the whole scanout buffer | 4.3 ms | 1.1 ms |
| The draw of the picture | 1.9 ms | not measured apart |
| Late gaps in 600 frames at 3x | 56 | 2 |

T145 fixed it for `i915` alone: X-tiled buffers, with a fall back to linear (`crates/neptron-kms/src/scanout.rs`, `docs/spec/kms.md`, "Buffers"). Every other driver keeps linear buffers. This spec replaces that rule with one rule for every driver, and removes work that no chip needs.

## 1. Sources

- Linux 6.18: `drivers/gpu/drm/drm_plane.c` (the `IN_FORMATS` blob, `struct drm_format_modifier_blob`, the default blob of LINEAR for a driver that gives no list), `include/uapi/drm/drm_fourcc.h` (the modifiers, and the AMD DCC planes: metadata in plane 1, a third plane with `DCC_RETILE`).
- Linux 6.18, `drivers/gpu/drm/i915/display/skl_universal_plane.c`, `skl_plane_check_fb()`: an interlaced mode takes only LINEAR or `I915_FORMAT_MOD_X_TILED` ("Y/Yf tiling not supported in IF-ID mode"). Y, Yf and every CCS layout are refused there. `skl_plane_caps()` gives the gen9 primary plane X, Y, Yf and the CCS layouts. `intel_fb.c`: a CCS layout has 2 planes (main and aux).
- Linux 6.18 and `raspberrypi/linux` `rpi-6.12.y`, `drivers/gpu/drm/vc4/vc4_plane.c`: the plane offers `VC4_T_TILED`, `SAND64`, `SAND128`, `SAND256` and LINEAR. T-tiled is for the RGB formats. On the Pi 5 (HVS6), `vc6_plane_mode_set()` takes only LINEAR, SAND128 and SAND256 and refuses T-tiled with `-EINVAL`, but the shared list still offers it. So the offer of a plane is not a proof: the test-only commit is.
- Linux 6.18, `amdgpu_dm_plane.c`: `IN_FORMATS` offers DCC layouts; a DCC buffer has 2 or 3 planes. `virtgpu_display.c`: no modifiers (`fb_modifiers_not_supported`), so no blob. `vkms_plane.c`: LINEAR only. `nouveau` `dispnv50`: block-linear layouts and LINEAR.
- Mesa 26.1, `src/gbm/backends/dri/gbm_dri.c`: `gbm_surface_create_with_modifiers` keeps the list; the driver picks at image creation. `iris_resource.c`, `select_best_modifier()`: CCS before Y before X before LINEAR, the order of the list does not count. `isl_drm.c`: a CCS layout has 2 or 3 planes on gen9 to gen11.
- Weston (`libweston/backend-drm/kms.c` `drm_plane_populate_formats`, `drm-gbm.c` `create_gbm_surface`, `fb.c` `drm_fb_addfb`): the full list of the plane goes to `gbm_surface_create_with_modifiers2`; a failure gives `gbm_surface_create` with no modifier. No filter. No retry after a failed test commit.
- wlroots (`backend/drm/drm.c` `init_plane`, `render/allocator/gbm.c` `create_buffer`, `types/output/swapchain.c`): the full list goes to `gbm_bo_create_with_modifiers`. A failed test commit makes the buffers again with the implicit layout ("retrying without modifiers"). No filter.
- mutter (`src/backends/native/meta-onscreen-native.c`, `data/61-mutter.rules`): the full list of the primary plane, and a udev rule that turns modifiers off on many i915 gen8 and gen9 devices (`mutter-device-disable-kms-modifiers`). This is the only modifier filter found in the five programs.
- kmscube (`common.c` `init_surface`, `drm-common.c` `drm_fb_get_from_bo`): one modifier from the command line, LINEAR by default; every plane of the buffer goes to `AddFB2WithModifiers`.
- RetroArch (`gfx/drivers_context/drm_ctx.c`, `gfx/common/drm_common.c`, `gfx/common/egl_common.c`): no `IN_FORMATS` and no modifiers. `gbm_surface_create` with `SCANOUT | RENDERING`, legacy `drmModeAddFB`, legacy page flips. So the driver picks an implicit layout: on i915 an X-tiled buffer. A core draws in RetroArch's own context; a second context of the same share group exists only when `use_hw_ctx` is set before the context is made (`egl_bind_hw_render`, `egl_create_context`), and the switch is an `eglMakeCurrent` with no fence and no `glFinish`. When RetroArch sets `use_hw_ctx` (its setting `video_shared_context`, or a core that asks for it) is not verified in its current code.
- Mesa `src/mesa/main/extensions_table.h` and `st_extensions.c`: `EXT_disjoint_timer_query` (ES 2 and later) and `ARB_timer_query` (desktop GL) need the gallium cap `query_timestamp`. `iris`: yes. `crocus`: gen6 and later. `v3d`: only with the kernel CPU queue and multisync (`DRM_V3D_PARAM_SUPPORTS_CPU_QUEUE`); the kernel version that added it is not verified.

## 2. The scanout layout

### 2.1 The rule

1. **The offer.** At open, the backend reads the `IN_FORMATS` blob of the primary plane and takes the modifiers it lists for XRGB8888. A plane with no blob, or a driver without `DRM_CAP_ADDFB2_MODIFIERS`, gives no offer: the surface uses the linear usage flag, as today.
2. **The accept rule: one plane only.** A modifier is accepted when GBM says that a buffer of XRGB8888 with it has exactly one plane (`gbm_device_get_format_modifier_plane_count` is 1). Every other modifier is denied, and an unknown count (-1) is denied. `DRM_FORMAT_MOD_INVALID` is never accepted from a blob. LINEAR is always on the list when the plane offers it.
3. **The pick.** The list of accepted modifiers goes to `gbm_surface_create_with_modifiers`. GBM picks the best one that the GPU can render into, as Weston, wlroots and mutter let it. NEPTRON ranks nothing and names no driver. With `ScanoutLayout::Linear` the list is `[LINEAR]` on every driver, as today.
4. **The proof.** A layout is proven for a mode only by the test-only commit of that mode. The offer is not a proof (the Pi 5 offers T-tiled and refuses it).
5. **The walk.** When a test-only commit of a mode refuses the buffers, and their layout is not linear, the display tries other buffers for the same request, in this order, and keeps the first that passes:
   1. the accepted list without the refused modifier (GBM picks again: on i915, Y refused gives X);
   2. after each refused step, the accepted list without every modifier refused in this walk, while a surface of the walk is left for linear;
   3. `[LINEAR]` (the usage flag when the plane offers no LINEAR). The last surface of a walk is always this step, so a plane with many tiled layouts (nouveau offers 6 block-linear heights) still reaches linear.
   A step that GBM, the renderer or the first framebuffer refuses goes to the next step. A step that fails before a buffer exists (GBM, the renderer, the draw) goes straight to `[LINEAR]`: no modifier is known to remove. When no step passes, the display keeps the buffers it had, and the caller gets `DisplayError::ModeRefused` with the error of the first refusal. A refusal for another reason (a clock the driver cannot make) so changes nothing.
6. **The session keeps the layout it adopted.** A later progressive mode does not go back to the first layout. Buffers change only in the walk.
7. **Bounds.** A walk makes at most `WALK_SURFACES_MAX` (3) new surfaces: two tiled layouts and linear. A session adopts at most `LAYOUT_SURFACES_MAX` (4) surfaces after the first one at open; a refused step does not count, so a mode that the driver refuses for another reason does not use up the session. After that a refusal goes straight to the caller with no walk. Both are named constants.

The same walk runs for a failure at open (the GBM surface, the renderer on it, the first framebuffer), with the first test-only commit replaced by the step that failed. At open no buffer is known to have failed, so the walk goes to `[LINEAR]` at once. It replaces the linear fall back of T145 and its guards.

### 2.2 The walk keeps the GL contexts

T145 made a new renderer for the fall back, so it could run only before the first mode and before a core context existed. The walk makes only a new window surface:

- `neptron-kms` makes a new GBM surface on the same GBM device.
- `neptron-gfx` makes a new EGL window surface on it, on the same EGL display and with the same EGL config (XRGB8888), and makes the frontend context current with it (`GlesRenderer::replace_window`). The frontend context, its programs and textures, the core context, its framebuffer and the EGL image of the core picture stay. A core sees no change and gets no `context_reset`. This holds by design: only `CoreRender::create` calls `context_reset`, and the walk calls no core callback and does not touch `CoreRender`. `kms_check` has no libretro core (it draws with a stand-in on the core context), so it cannot count resets; it proves that the core context made before the walk still gives the reference picture after it.
- `set_mode` draws its black frame into the new surface, adds its framebuffer into a second table of `FB_SLOTS`, and sends the test-only commit.
- Passed: the real commit. When it returns, the old buffer is off the screen. The display then removes the old framebuffers, destroys the old EGL surface and the old GBM surface, and the second table becomes the table.
- Refused: the display removes the new framebuffer, makes the frontend context current with the old surface again, and destroys the new surfaces. The old mode and the old buffer stay on the wire.

At most one extra buffer is alive during a walk step (Mesa allocates a buffer of the surface at its first draw).

### 2.3 Why this rule

- No driver name and no chip in code. A new driver gets its best layout with no change, and a layout that a mode refuses is found by the kernel, not by a table.
- One plane keeps the commit path small: one handle, one pitch, one offset, `ADDFB2` with `DRM_MODE_FB_MODIFIERS`, as for X-tiled today. Compressed layouts with an aux plane (Intel CCS on gen9 to gen12, AMD DCC) are the layouts with known display faults: mutter turns modifiers off on gen8 and gen9 for them, i915 refuses CCS in interlace and on some planes, and amdgpu takes displayable DCC only on some generations. A compressed layout with one plane (Intel flat CCS on DG2 and later, ARM AFBC) is accepted: GL hides the compression, and the test-only commit proves the mode.
- No NEPTRON path maps a scanout buffer on the CPU. A screenshot and `present_read` read through GL before the swap (`draw_to_window_read`), and the writeback connector writes into a dumb buffer of its own. So any layout gives the same pixels to these paths. A future path that maps a scanout buffer must ask for linear buffers.
- Interlace and doublescan need no rule of their own. i915 refuses Y-tiled in interlace: the walk then takes X-tiled, the T145 layout. A driver that refuses a layout in a doublescan mode is handled the same way.

What each driver gets (expected, from the sources; the self-test report proves it on hardware). The accepted list depends on the Mesa of the machine: GBM gives the plane count of each layout, and a layout with no count is not accepted.

| Driver | Offer for XRGB8888 | Accepted | Expected pick |
| --- | --- | --- | --- |
| `i915` gen9 (bench PC) | LINEAR, X, Y, Yf, Y CCS, Yf CCS | LINEAR, X, Y, and Yf only when the Mesa of the machine gives Yf a plane count (iris gives none) | Y; X after a walk in an interlaced mode |
| `vc4` Pi 4 through `kmsro` | LINEAR, T-tiled, SAND | LINEAR, T-tiled | LINEAR if `v3d` cannot render T-tiled (not verified) |
| `vc4` Pi 5 (HVS6) | the same list | LINEAR, T-tiled | the same; a T-tiled pick fails the test and walks to LINEAR |
| `amdgpu` | LINEAR, tiled, DCC | LINEAR and the tiled layouts without DCC | a tiled layout |
| `nouveau` | LINEAR, block-linear | all, one plane each | block-linear |
| `virtio-gpu` | no blob | none | the usage flag, linear |
| `vkms` | LINEAR | LINEAR | LINEAR |

### 2.4 Monitor safety

- The layout changes no timing. Every mode still comes from a `ValidatedMode`, through `ModeRecord::from_validated`, and every modeset still has its test-only commit first. A walk step sends the same request with another framebuffer, test-only first. No step writes `MODE_ID`, `TV mode` or `ALLOW_MODESET` outside `set_mode`.
- The decisions are pure functions in `scanout.rs`: `accepted_modifiers(offer, planes, layout)`, `walk_step(adopted, refused, failed, after, walk_made, surfaces_made)`, `framebuffer_layout(modifier, adopted)`. `walk_step` takes the list of the walk's start, the modifiers that earlier steps of this walk refused, the modifier of the buffers that failed last (`None` before a buffer existed), the last step, the surfaces of this walk and the surfaces the session adopted, and gives the next step and its list, or `None`. The backend reads the blob and the plane counts and executes. The blob parser is pure too (bytes in, pairs out) and checks every offset and length against the blob size.
- A present still changes only the framebuffer, never the layout: a present uses a buffer of the adopted surface, whose layout passed the test-only commit of the mode on the wire.

### 2.5 Rejected

| Alternative | Why not |
| --- | --- |
| A list per driver (T145, extended to `vc4`, `amdgpu` and others) | Code for each chip; a new chip runs on linear until someone writes its line. The owner refuses it |
| Every modifier of the offer, aux planes too (Weston, wlroots, mutter) | A framebuffer path with up to 3 planes in the commit code; the CCS and DCC faults above; i915 refuses CCS in interlace |
| The implicit layout (RetroArch: `gbm_surface_create` and `ADDFB` with no modifier) | The driver picks a layout NEPTRON cannot name in the log or the report, and it is not proven for each mode. As a walk step (wlroots) it adds a third layout with no known behaviour; LINEAR is the one layout known in every mode |
| A deny list of modifiers per mode type (for example Y in interlace) | Driver knowledge in code. The test-only commit gives the same answer for every driver |
| A new renderer for the walk (T145) | Loses the core context, so it can run only before a game. A window surface is enough |
| Buffers per mode type made at open (one set for progressive, one for interlace) | Twice the memory on a Pi with a small CMA area, for a case that the walk covers once |

## 3. The work of a frame

### 3.1 The clear only where the picture does not cover

Today `begin_window` clears the whole window surface each frame: the full GBM buffer, which has the size of the largest mode, also where the plane never reads. Then the game quad and the UI quad draw over most of it.

The rule:

1. The frame touches only the visible part of the mode: the `w` by `h` area at the GL origin. The rest of the buffer is never read by the plane and is never cleared.
2. Inside it, the clear covers only the pixels that no quad draws: the visible area minus the game area and minus the UI area. Both quads are opaque (blending off, no `discard`), so a pixel they draw needs no clear. A quad edge that is not on a whole pixel rounds inward: a pixel counts as covered only when the quad covers it whole. A pixel cleared and drawn again costs a little; a pixel not cleared would show an old frame.
3. `uncovered(visible, [game, ui])` is a pure function in `cover.rs`: the area of the screen minus two rectangles, as at most 8 rectangles in bands, with no allocation. Each rectangle is one scissored `glClear`.
4. A picture that covers the whole mode (a full-screen game, or the menu, whose UI fills the screen) clears nothing.
5. Before the first draw of a frame, the renderer tells the driver that the old content of the colour buffer is not needed: `glDiscardFramebufferEXT` (`GL_EXT_discard_framebuffer`) on the window framebuffer, when the context has the extension. On a tile-based GPU (`v3d`) this stops a load of the old tiles from memory; on other GPUs it changes nothing. Without the extension the step is skipped.

The black frame of a modeset (`set_mode`, step 4) has no game and no UI, so it clears the whole visible area of the new mode, as today.

What it saves on the T145 bench: a turned picture (TATE) on a landscape panel has bars over 2/3 of the screen, so the clear does 2/3 of its work; a 4:3 picture on 16:9 does 1/4; the menu and a full-screen picture do none. A 320x240 mode in a 3840x576 buffer clears 76 800 pixels, not 2 211 840.

Rejected:

- **No clear in a steady frame with `EGL_EXT_buffer_age`**: a back buffer that is 2 or more frames old keeps black bars, so a clear is needed only after a change of the layout. But a driver that reports a buffer age must keep the old content, and a tile-based GPU then loads every tile from memory each frame: more work on the Pi than the clear it saves. It helps one kind of GPU and costs another.
- **Black bars by the plane**: a plane that covers only the picture, over a black CRTC background. Many drivers require the primary plane to cover the whole CRTC, and a change of the plane rectangle is a commit that needs a test. Not generic.
- **A shader that writes black outside the picture**: the same pixel work as the clear, and a second program variant.

### 3.2 One GPU hand-over or two

Today, per GL core frame (`crates/neptron-gfx/src/gles/ffi/core_gl.rs`, `docs/spec/hw-render.md` section 2.2): `begin` makes the core context current and waits (on the GPU) on the fence of the last present; `end` adds the core fence and releases the context; the present makes the frontend context current, waits on the core fence, draws, and adds the present fence. That is two `eglMakeCurrent` calls, two fences and two waits on the GPU per frame.

The order is not the cost. One texture holds the core picture, so the core must not draw frame N while the present of frame N-1 still reads it, and the present of frame N must wait for the core. RetroArch, with one context, has the same order, implicit in one command stream. Two contexts add only the switch: two context changes on the GPU, two fences (each one a flush), two waits. On iris that is a few tens of microseconds each (not measured). T145 measured the clear (4.3 ms, 1.1 ms) and the draw (1.9 ms); it did not measure the hand-over apart.

One context, as RetroArch by default, would risk:

- The core's GL state reaches the renderer: bound objects, blend, scissor, viewport, pixel store, the current program, vertex arrays. The renderer then must set every state it uses each frame, and a state it forgets shows as a wrong picture with one core only.
- A desktop GL core needs a desktop GL context, and the renderer is GLES 2 with GLSL ES 1.00 shaders. One context means a second renderer path for desktop GL.
- `hw_dirty` and `hw_fbo0` of the test core prove today that a dirty core changes no pixel (`hw-render.md` 7.3). That proof goes.

Decision: T146 keeps two contexts. The GPU time of section 4 measures the hand-over as its own number (`gap`, the GPU time from the end of the core's work to the start of the present). The hand-over becomes a task of its own only when the measured gap p50 is above `HANDOVER_GAP_LIMIT_NS` (500 000 ns, 3 % of a 60 Hz field) on a machine of the plan. A shared context of the same API (RetroArch's `use_hw_ctx` path) is the first candidate then, for GLES cores only.

## 4. The GPU time of a frame

### 4.1 What is measured

Four GPU timestamps per GL core frame, and two per frame with no GL core:

| Timestamp | Where | Context |
| --- | --- | --- |
| `core_start` | `CoreRender::begin`, after the fence wait | the core context |
| `core_end` | `CoreRender::end`, before the fence | the core context |
| `compose_start` | the start of the draw of a present, after the wait on the core fence | the frontend context |
| `compose_end` | after the last draw, before the swap | the frontend context |

From them, in nanoseconds:

- `core_ns` = `core_end - core_start`: the GPU work of the core.
- `compose_ns` = `compose_end - compose_start`: the clear and the draw of NEPTRON.
- `gap_ns` = `compose_start - core_end`: the hand-over.
- `span_ns` = `compose_end - core_start`: the GPU time of the frame, from the first command of the core to the last command of NEPTRON.

A frame with no GL core has `compose_ns` only.

Timestamps (`glQueryCounter` with `GL_TIMESTAMP`), not a time-elapsed query (`glBeginQuery(GL_TIME_ELAPSED)`), in the core context. A context has one active time-elapsed query at a time, so a core that times its own work would get `GL_INVALID_OPERATION`. A timestamp holds no query open and binds nothing. Both contexts are on one GPU, so their timestamps share one clock.

### 4.2 How it reads with no wait

- A ring of `GPU_TIME_RING` (4) query sets, made at the creation of each context (the frontend context at open, the core context in `CoreRender::create`, before `context_reset`, so the core gets its own names after them). No allocation after that.
- A frame writes into its slot. A slot is read 2 or more frames later, only when `GL_QUERY_RESULT_AVAILABLE` says so. A result that is not ready is left; when its slot comes round again, the result is lost. A lost composite loses its frame, which is counted once in `gpu_times_dropped`; so is a frame spoiled by a jump of the clock, a frame passed by a newer one while it waited for its core half, and a frame longer than `GPU_FRAME_TIME_MAX_NS` (1 s). A lost core half leaves its frame the composite time only, and is not counted. The frame thread never waits on a query.
- The core context reads its own slots in `CoreRender::begin`, while it is current, after it writes the end of a run left open, so no read asks for an end query that was never written. The slot of an open run waits for nothing until its end is written. The frontend context reads its slots in the present. The display joins the two halves by the frame number of the slot. A frame waits for a core half only when its present shows the picture of a core run of that frame: a core run with no present after it does not make the next frame (a black frame of a mode change) wait.
- A core that keeps a query buffer bound (`GL_QUERY_BUFFER_BINDING`, desktop GL 4.4 or `GL_ARB_query_buffer_object`) gets no read in its context: a read would write into its buffer. Its core slots come round unread, and its frames go with the composite time only.
- On GLES (`EXT_disjoint_timer_query`) each context reads `GL_GPU_DISJOINT_EXT` only in a read where a result is there, as the read clears the flag of the context, and in the core's context that is the core's flag too. A jump drops the results of that read and those of the next read, which were on their way during the jump. Desktop GL (`ARB_timer_query`) has no such flag.
- A context with neither extension measures nothing, and the method returns `None` (the Pi 3 with `vc4`, a `v3d` kernel without the CPU queue). The core context of a type with no timestamp leaves `core_ns`, `gap_ns` and `span_ns` as `None`.
- The query calls in the core context come after the core's `glGetError` count of `end`, and the read in `begin` checks no error, so a timer call never adds to the core's error count.

### 4.3 The contract

`neptron-backend`, appended (needs an ADR: a contract change):

```rust
/// The GPU times of one frame, in nanoseconds.
pub struct GpuFrameTime {
    pub frame: u64,
    pub core_ns: Option<u64>,
    pub compose_ns: u64,
    pub gap_ns: Option<u64>,
    pub span_ns: Option<u64>,
}

trait Display {
    /// The GPU times of the newest frame whose times arrived, or `None`.
    /// The same frame comes back until a newer one arrives. It reads
    /// nothing from the GPU.
    fn gpu_time(&self) -> Option<GpuFrameTime> { None }
}
```

The fake display and the window backend keep the default. `KmsDisplay` asks its renderer. The call takes `&self` because the session reaches the display through `VideoEngine::display()`, which lends it to read only. The renderer reads the timestamps in its own draws and core frames, so the call itself needs no GL. `frame` lets the session count each GPU frame once.

### 4.4 The frame times and the stats

- `FrameSample` (`crates/neptron-session/src/frame_times.rs`) gets `gpu_core_ns`, `gpu_compose_ns`, `gpu_gap_ns` and `gpu_span_ns`, all `Option<u64>`. The session calls `gpu_time()` once per loop frame, after the present, and puts the answer in the sample of that frame when its `frame` is newer than the last one taken. The GPU times are 2 or more frames old: they describe the GPU's frames, not the loop frame that holds them, and a spread over 600 frames does not care.
- `FrameTimesReport` gets the four spreads (`gpu_core`, `gpu_compose`, `gpu_gap`, `gpu_span`). `frame_times_line` prints them.
- No `late_gpu_span` (the span of the frames whose flip missed a field) in W3. The GPU times of a frame reach the session 2 or more loop frames after its flip, and their `frame` counts the draws of the display, which include the black frame of each mode change and the frames of the menu. The session's flips have no such number, so the join of a late flip and its GPU frame needs a new field in the contract: the number of the present that each GPU frame belongs to, given by `present`. Until then, `gpu_span` p99 against the field time, beside `late_gaps`, shows whether the GPU is the cause.
- `neptron-ipc`: `PROTOCOL_VERSION` 6, `GPU_TIMES_VERSION` = 6. `Stats` gets `gpu: Option<GpuStats>`, with `#[serde(default, skip_serializing_if = "Option::is_none")]`, `None` in a reply to an older request and when the display measures nothing. `GpuStats` holds `samples` (frames of the window with a GPU time) and the p50 and p99 of `core`, `compose`, `gap` and `span`, in nanoseconds. The values of `compose` are `u64`; the others are `Option<u64>`, `None` when no frame of the window had a GPU core. Append-only: no field is renamed or removed.
- `neptronctl stats` prints the reply as JSON, as it does for every other field: one more key, `gpu`, with these values. No `gpu` key means that the display measures nothing ("not measured").

## 5. The measurement plan

### 5.1 Machines and cases

| Machine | Output | Cases |
| --- | --- | --- |
| Bench PC, i3-6100T, HD 530 | the 2560x1440 panel; a CRT through VGA | A, B, C, D |
| Pi 4 | a 1080p panel on HDMI | A, B, C |
| Pi 5 (when a board is there) | a 1080p panel on HDMI | A, B, C |

- **A. A GL core, turned picture**: Ikaruga on Flycast at Native (TATE on a landscape panel: bars on 2/3 of the screen), the title and the attract scene, 600 frames.
- **B. A GL core, full width**: a Dreamcast game at Native with a 4:3 picture, 600 frames of a fixed scene.
- **C. A software core**: a Mega Drive game, 4:3, to measure the composite alone.
- **D. Interlace**: 480i on the CRT on the PC, the walk of section 2.1 (the log line and the modifier in `/sys/kernel/debug/dri/0/framebuffer`).

### 5.2 An honest comparison with RetroArch

- **The same core build**: the core file of the NEPTRON image, copied into RetroArch's core folder. The same core options (renderer, internal resolution 1x, frame skip off), written into RetroArch's core options file.
- **The same mode**: RetroArch on KMS (`video_context_driver = "kms"`), `video_driver = "glcore"` on the PC, `"gl"` on a Pi; `video_fullscreen_x`, `video_fullscreen_y` and `video_refresh_rate` set to the mode NEPTRON uses; `video_vsync = true`, `video_threaded = false`, `video_frame_delay = 0`, no shader, `video_hard_sync = false`. The same aspect and integer scale as NEPTRON's placement.
- **The same scene**: a save state at the start of the scene, loaded in both, then 600 frames with no input.
- **The same measure, outside both programs**: the DRM usage per process in `/proc/<pid>/fdinfo/<fd>` (`drm-engine-render` and the other `drm-engine-*` keys, in ns, given by `i915`, `amdgpu` and `v3d`), read at the start and the end of the 600 frames: the GPU time per frame of each program. The page flips of each program from the trace event `drm:drm_vblank_event` and the vblank sequence: a gap of more than one vblank is a missed field. NEPTRON also gives its own numbers (`neptronctl stats`, the frame times line), which must agree with the external ones within 10 %.
- Each run is done 3 times; the median counts. The machine runs nothing else (the frontend and the launcher stopped for the RetroArch run).

### 5.3 What means done

On each machine and each case A to C, at Native:

1. NEPTRON misses no more fields than RetroArch, and none at all on the bench PC in case A (T145 measured 0 late gaps there).
2. NEPTRON's GPU time per frame (fdinfo) is at most 110 % of RetroArch's. Owner question Q1.
3. In case D, 480i shows a correct picture with the layout the walk adopted, and the log names it.
4. The GPU times in `neptronctl stats` agree with fdinfo within 10 %.

A machine that fails 1 or 2 gets a task with the GPU times of the stats, which name the part that is slow (core, compose or gap).

## 6. The stale texts (for the orchestrator)

A task does not edit `docs/definition`. The orchestrator changes:

- `docs/definition/07-hardware-support-matrix.md`, line 21, the last two sentences of "Intel interlace". New text: "NEPTRON asks for a buffer layout that the plane offers, and a mode that the kernel refuses with that layout gets X-tiled or linear buffers (`docs/spec/gpu-frame.md`), so 480i should work with no patch. It is the first thing to prove on your machine."
- `docs/definition/15-decisions-and-open-points.md`, line 55: "and does 480i work with linear buffers?" becomes "and does 480i work with the buffers that the layout walk adopts (X-tiled or linear)?".
- `data/hardware/matrix.toml`, the entry `intel_gen9`: the quirk `interlace_needs_linear_scanout` is false (i915 takes X-tiled in interlace) and no code reads it (only `crates/neptron-platform/tests/integration/matrix.rs` asserts it). The generic rule needs no quirk. Remove it from the entry, keep the enum value `Quirk::InterlaceNeedsLinearScanout` readable with a doc comment "no effect; the kernel's test-only commit decides the layout", and change the test. The matrix file is in the repository, not a user's file, so removing the name from the entry is allowed; the enum value stays so an older matrix still parses. `data/` and `crates/neptron-platform` are not in the paths of T146, so it is a line of the orchestrator's push or of W6.

ADR: one new ADR, "The GPU time of a frame in the display contract" (section 4.3, and the IPC protocol version 6). The layout rule changes no contract and no safety rule (every mode still goes through `ValidatedMode` and a test-only commit, and the commit path keeps one plane), so it needs no ADR; `docs/spec/kms.md` records it.

## 7. Work packages

In build order. The GPU time comes first, so each later package is measured against the one before.

| # | Package | Paths | Needs | Tests | Gate | Reviews |
| --- | --- | --- | --- | --- | --- | --- |
| W1 | Contract: the ADR, `GpuFrameTime`, `Display::gpu_time` with the default `None` | `docs/adr`, `crates/neptron-backend` | owner answers | the default returns `None`; the fake display returns `None` | T1 | one |
| W2 | GPU timestamps: the ring and its pure logic (slot, frame number, ready, disjoint, the join of the two halves) in `neptron-gfx`; the GL calls in `ffi.rs` and `core_gl.rs`; `KmsDisplay::gpu_time` | `crates/neptron-gfx`, `crates/neptron-kms` | W1 | pure: a slot not ready is skipped and counted, a disjoint frame is dropped, a core half and a compose half join by frame, no core gives `core_ns` `None`; `gles-compare`: the test core with timestamps changes no pixel, and `hw_dirty` still changes none; `kms-check` prints the times or "not measured" | T3 `gles-compare`, `kms-check` | two (`unsafe`, calls in the core context) |
| W3 | Stats: `FrameSample` and `FrameTimesReport` fields, the frame times line, `Stats::gpu` at protocol 6, `neptronctl stats` | `crates/neptron-session`, `crates/neptron-ipc`, `apps/neptron`, `apps/neptronctl` | W1 | spreads of the GPU fields; a v5 request gets no `gpu`; a v6 request gets it; a display with `None` gives `None`; serde round trip; the `neptronctl` output | T2 | one |
| W4 | The clear: `uncovered` in `cover.rs`, scissored clears of the visible area only, `glDiscardFramebufferEXT` when present | `crates/neptron-gfx` | W2 | pure: `uncovered` against a pixel mask on small screens for every placement of two rectangles, inward rounding, no output past 8 rectangles; `gles-compare` and the `kms-check` writeback: the same pixels as the reference renderer for a turned picture, a 4:3 picture, a full picture, the menu, the UI over the game, and the black frame of a modeset; goldens unchanged | T3 `gles-compare`, `kms-check` | one, and the orchestrator looks at the pictures (run rule 21) |
| W5 | The offer: the `IN_FORMATS` parser (pure, bounds checked), the plane count from GBM, `accepted_modifiers`, `framebuffer_layout` for any accepted one-plane modifier, the log line and the self-test report (`display.scanout_asked`, `display.scanout_modifier`) with a generic name (`vendor:code`) | `crates/neptron-kms` | W2 | parser fixtures for `i915` gen9, `vc4`, `amdgpu`, `nouveau`, `vkms`, and broken blobs (short, offsets past the end, a format index past the list); the accept rule (aux planes, -1, INVALID); `kms-check` on `vkms` reads `[LINEAR]` | T3 `kms-check` | two (commit path) |
| W6 | The walk: `walk_step` (pure), `GlesRenderer::replace_window`, the second framebuffer table, the walk in `set_mode` and at open; the T145 guards go; the walk cases of `kms_check` force a refusal of the test-only commit (`KmsDisplay::force_walk`), so the walk runs on `vkms` (LINEAR to LINEAR) with a mode on the wire and a GL core context alive. The matrix quirk and the stale texts of section 6 with the orchestrator | `crates/neptron-kms`, `crates/neptron-gfx`, `docs/spec/kms.md` | W5 | pure: each step, the bounds, a refusal on LINEAR does no walk, a walk with no pass keeps the old buffers; the walk cases of `kms-check`: the mode on the wire stays during the walk, the core picture through the writeback equals the reference after the walk with the core context made before it (no new context), the renderer refuses a second pending surface and a surface of another GBM device and draws after each, a refused step uses none of the session bound, the old framebuffers are gone (`/sys/kernel/debug/dri/0/framebuffer`) | T3 `kms-check`, `core-trace` | two (commit path, `unsafe`, monitor safety) |
| W5r | The row "Screen buffer" (section 9.1): the schema entry `display.scanout`, the page `ADVANCED_PAGE` under `Settings > Machine`, the app reads the key into `KmsConfig::scanout` at open, the open line names the setting | `crates/neptron-settings`, `crates/neptron-ui`, `apps/neptron`, `crates/neptron-kms` (the line) | W4 | schema: the key, its choices, its default, the global level only, the help text fits 2 lines of 34; the crawler finds the row; the app maps `linear` to `ScanoutLayout::Linear` and anything else to `Auto`; a scene and a golden of the page in landscape and portrait | T2 | one, and the orchestrator looks at the page |
| W7 | Measurements of section 5 | `docs/hardware-checklist.md` | W3, W4, W6 | the checklist lines below | needs-hardware | none |

### 7.1 What QEMU proves

- `vkms` with softpipe: the blob parser on a real blob (LINEAR only), the plane count of LINEAR, the walk cases (surfaces change, the contexts and the mode stay), the clear by pixels through the writeback, and the timestamps if softpipe has `query_timestamp` (not verified; otherwise the `None` path).
- It cannot prove a tiled layout, a walk from a refused tiled layout, the cost of a clear, a tile-based GPU, or a real GPU time. Those are W7.

### 7.2 Checklist lines (W7, all `needs-hardware`)

- **The layout on the bench PC.** Read the open line and `display.scanout_modifier`. Expect: a one-plane tiled layout (Y-tiled expected). Record: the list asked and the pick; `dmesg` with no "FIFO underrun" and no corruption over 10 minutes of case A (mutter turns modifiers off on gen9; this checks that a one-plane Y-tiled buffer is safe here).
- **480i on i915 after a walk.** Expect: the log line of the walk, X-tiled in `/sys/kernel/debug/dri/0/framebuffer`, a steady picture.
- **The layout on the Pi 4 and the Pi 5.** Expect: LINEAR, or a walk to LINEAR on the Pi 5 when T-tiled was picked. Record: the list and the pick.
- **The GPU times.** On each machine, `neptronctl stats` in case A. Expect: `gpu` present on the PC and the Pi 4 and 5 (if the `v3d` kernel has the CPU queue), not measured on the Pi 3. Record the p50 of `gap`; above 0.5 ms, a task for the hand-over (section 3.2).
- **The clear.** On the bench PC in case A, `compose` before and after W4. Expect: about 1/3 of the clear time of T145 is left.
- **Against RetroArch.** Cases A to C on each machine, by section 5.2. Expect: section 5.3.

## 8. Risks

- **Y-tiled on gen9.** The rule makes Y-tiled likely on the bench PC, where T145 proved X-tiled. mutter turns modifiers off on gen9 for reasons not checked here. The checklist line above looks for underruns and corruption. If one shows, the escape is data, not code: an open point proposes a deny list of modifiers in `data/hardware/matrix.toml` for an entry, read by the pure accept rule.
- **A walk in a game.** A mode change in a game with a GL core now can make new buffers. The core context does not change, but the code path is new. The walk cases of `kms_check` prove it on `vkms` with the core context of the test card.
- **Timestamps in the core context.** NEPTRON makes query objects in the core's context. A core that uses query names it did not generate (legacy GL allows this) could collide with them. No known core does it. `hw_dirty` style checks cover the state.
- **`v3d` without the CPU queue** has no timestamps: the Pi then shows `not measured`, and only fdinfo measures it.
- **The walk hides a refusal for another reason** for at most `WALK_SURFACES_MAX` (3) surfaces, a few milliseconds at a modeset; it uses none of the session bound.

## 9. Questions for the owner

**Decision: Owner, 2026-12-11.**

- Q1 (a): done means no more missed fields than RetroArch, and a GPU time per frame of at most 110 % of RetroArch's, on each machine and case (section 5.3).
- Q2 (b): a hidden advanced row "Screen buffer", with Auto and Linear (section 9.1).

### 9.1 The row "Screen buffer"

- **The key.** `display.scanout`, a choice of `auto` and `linear`, default `auto`. A schema entry of `neptron-settings`, at the global level only: the buffers belong to the machine, not to a game or a system. A value at a system or a game level is not read.
- **Where it sits.** `Settings > Machine` gets a last row `Advanced`, with the arrow, that opens a new page `ADVANCED_PAGE` in the generic page screen (screen id `advanced`). The page holds one row, `Screen buffer`. The row is "hidden" in this sense: it is not on the Display panel and not in the quick menu, so a player who does not look for it never meets it. It is a plain row of a page, so the crawler finds it, on the desktop window too. In a game the row stays enabled: it changes nothing until the next start.
- **The values.** `Auto` (the rule of section 2) and `Linear` (`ScanoutLayout::Linear`: `[DRM_FORMAT_MOD_LINEAR]` on every driver). `Linear` must be safe after open too: when the test-only commit of a mode refuses the linear buffers, the display walks over the tiled layouts of the `Auto` list, which it keeps from open (`setting_walk_step`: first every tiled layout, then without each refused one, and no linear step), and logs that the setting did not hold for this mode (`LINEAR_REFUSED_LINE`). The walk has the bounds of section 2.1. `Linear` must not leave a machine with no picture: when the open with `Linear` fails, the display opens once more with `Auto` (`open_retry_layout`) and logs one line with the first error. The open line then names no setting.
- **When it applies.** At the next open of the display: the next start of the frontend, after a reboot, a crash or a quit to the launcher. The app reads the key when it builds `KmsConfig::scanout`. A change in the menu does not make new buffers in the run: buffers made again in a run are the walk's job, and a menu row must not reach the commit path.
- **The help text** (2 lines of 34 characters in the portrait menu): "Linear can fix a faulty picture. It applies at the next start."

  ```text
  Linear can fix a faulty picture.
  It applies at the next start.
  ```

- **The log.** The open line (`scanout_line`) says `asked for [linear] by the setting display.scanout` when the row is Linear, so a report from a player shows it.
- **Work package W5r** (section 7). It needs nothing of W5 and W6: `ScanoutLayout::Linear` exists since T145. It is built after W4 and reviewed with W5.

The questions as they were asked:

**Q1. When is the speed equal to RetroArch's?**

- (a) NEPTRON misses no more fields than RetroArch, and its GPU time per frame is at most 110 % of RetroArch's, on each machine and case.
- (b) Only the missed fields count; the GPU time is a number to watch.
- (c) NEPTRON must be faster than RetroArch in GPU time on each machine.
- Recommendation: (a). A player sees missed fields; the GPU time is the margin for a busier scene.

**Q2. A way for the player to force linear buffers?**

A driver could show a fault with a tiled layout that no test-only commit finds (flicker, wrong pixels).

- (a) No setting. The escape is the matrix data and `kms_check --scanout linear` for a developer.
- (b) A hidden row in the system menu, "Screen buffer: Auto, Linear", for a player who sees such a fault.
- Recommendation: (a). The layout is a fact of the driver, not a choice of taste; a fault found becomes a matrix entry for every player of that chip.

## 10. Internal choices (not for the owner)

- One plane only, deny the rest (2.1, 2.3).
- The walk with a new window surface, not a new renderer (2.2).
- Timestamps, not time-elapsed queries; a ring of 4 (4.1, 4.2).
- Two contexts stay; the hand-over is measured (3.2).
- No buffer age (3.1).

## 11. Open points to record

- **A deny list of modifiers per matrix entry.** Question: does any chip need a layout denied that its test-only commit accepts? Default: no list. Where: `scanout.rs`, `accepted_modifiers`. How to change: a field of the matrix entry, read by the accept rule.
- **The hand-over.** Question: one context or a shared context for GLES cores? Default: two contexts. Where: `core_gl.rs`. How to change: a task when the gap p50 is above `HANDOVER_GAP_LIMIT_NS`.
