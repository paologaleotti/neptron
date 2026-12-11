# 0034: A display gives the GPU time of a frame

- Status: accepted
- Date: 2026-12-11
- Task: T146

## Context

A game that loses fields on one chip and not on another shows no reason today. The frame times of the session (`FrameTimes`) measure the CPU side: the call of the core, the present, the wait for the flip. The GPU work runs after these calls return, so the CPU times do not show it.

T145 found on the bench PC that the GPU work of a frame did not fit one field, with a GL timer query in a bench build only. The owner wants the system to run well on every chip, and wants a slow chip to show where its time goes, in `neptronctl stats`.

The GPU work is known only to the display: its renderer owns the GL contexts of the core and of the picture (`docs/spec/hw-render.md`).

## Decision

1. `Display` gets the method `gpu_time(&self) -> Option<GpuFrameTime>`. It gives the GPU times of the newest frame whose times arrived. The same frame comes back until a newer one arrives. Its default body returns `None`, so the window backend and every test display need no change. It takes `&self`, so a caller that holds the display only to read it (the video engine gives `display()`) can call it.
2. `GpuFrameTime` holds `frame`, a number that grows with each frame of the display, so a caller counts each frame once. It holds, in nanoseconds of the GPU clock: `core_ns` (the work of the core), `compose_ns` (the clear and the draw of the display), `gap_ns` (from the end of the core's work to the start of the display's work) and `span_ns` (the whole frame). The three values of the core are `Option`, `None` for a frame with no GPU core.
3. The call reads nothing from the GPU. The KMS backend reads GL timestamps 2 or more frames late, only when the result is available, and drops a frame that is not ready (`docs/spec/gpu-frame.md`, section 4).
4. The session puts the times in the frame times, and the control protocol gives them in `stats` from protocol version 6, as an optional field (append-only).

## Consequences

- `neptronctl stats` and the frame times line show the GPU time of the core, of the composite and of the hand-over. A slow chip then shows which part is slow.
- A display that cannot measure (no timer extension in its GL, the fake display, the window) gives `None`, and the reply of `stats` has no `gpu` field.
- The times of a frame describe a frame some frames before the one that reads them. A spread over the window of the frame times does not care.
- The KMS backend adds timestamp queries in the core's context. A core that uses query names it did not generate could collide with them; no known core does.
- A core on desktop GL 4.4 or with `GL_ARB_query_buffer_object` can leave a buffer bound on `GL_QUERY_BUFFER`. A read of a query result then writes into that buffer, not into the value of the reader. The backend reads `GL_QUERY_BUFFER_BINDING` before the reads in a context that has it, and reads nothing in a frame where a buffer is bound: that touches no state of the core, where an unbind and a bind again would change the core's binding for a moment and add two calls. The results wait for a later frame. A core that keeps a buffer bound gives no core times: when its core slots come round unread, each of its frames goes with the composite time only, so the display still gives the composite time.
- The jump of the GPU clock (`GL_GPU_DISJOINT_EXT`) is state of each context, and a read of it clears it. The extension does not say that a jump seen in one context shows in another, so the backend reads it in the context of the queries it reads: in the core's context it clears the core's flag. A core that reads the flag for its own timer queries can then miss a jump, and give one wrong time of its own. To keep this rare, the backend reads the flag only in a frame where a result is there. A jump drops the results of that read and those of the next read, which were on their way during the jump.
- A composite or a whole frame longer than 1 s (`GPU_FRAME_TIME_MAX_NS`) is dropped: it comes from a jump with no report or from a hang.

## Alternatives

- The GPU time only in a bench build, as in T145: rejected. The owner wants it on every chip a player has, and the bench build is not on those machines.
- The times inside `present` (a return value): rejected. The times arrive frames later, so `present` would return the times of another frame, and every caller of `present` would change.
- The DRM usage of the process from `/proc/self/fdinfo` (`drm-engine-*`): rejected for the stats. Not every driver gives it, it gives no split between the core and the composite, and it is file I/O, which the frame thread must not do. The measurement plan uses it from outside the process, to compare with RetroArch.
