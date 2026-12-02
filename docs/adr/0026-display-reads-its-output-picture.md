# 0026: A display can read the picture it presents

- Status: accepted
- Date: 2026-12-02
- Task: T115

## Context

The control protocol has `screenshot ui|output|scanout`. The frontend answers `unavailable` for each stage. A developer at a bench machine has only SSH, and needs to see what the screen shows.

The contracts of today:

- `Display::present(&Scene)` queues one flip. The backend composes the picture (the game with its filter, the UI over it) and gives the caller no pixels.
- On KMS the GLES renderer draws into the back buffer of a GBM surface and swaps. After the swap the content of the back buffer is undefined, so a read must come between the draw and the swap.
- `CoreRender::read_back` reads the image of a GPU core. It is the picture before the scene, not the output.
- `KmsDisplay::capture` reads the CRTC through a writeback connector. Only `vkms` has one in our targets, and the product commit routes no writeback connector (`KmsConfig::writeback` is off).

## Decision

1. `Display` gets the method `present_read(&Scene) -> Result<Result<OutputPicture, ReadError>, DisplayError>`. It queues the flip as `present` does, and reads the picture of that flip as the renderer composed it, at the size of the mode on the wire.
2. The outer result is the present. The inner result is the read. A failed read never stops the flip.
3. `OutputPicture { width, height, pixels }` holds XRGB8888 rows from the top, with no padding, as every renderer output of the workspace does. `ReadError` has `Unsupported` and `Failed { reason }`.
4. The default body presents and returns `ReadError::Unsupported`. So the window backend and every test display need no change.
5. The KMS backend reads the window surface after the draw and before the swap. The fake display of `neptron-testkit` reads the frame with the reference renderer.
6. The read stalls the GPU and allocates. It runs only on a request, never in a steady frame. The frontend asks for it only in a development build (the `control` feature).
7. `scanout` stays `unavailable`. A true read of the scanout buffer needs a writeback connector in the commit of the product, or a map of a GBM buffer that the driver may tile. Neither is clean inside the contracts.

## Consequences

- The `output` screenshot is what the renderer gave to the display, not a second render of the scene. On KMS it holds the GLES pixels, with the shader filter and the scanlines of the GPU.
- The caller of `present` does not change. Only the video engine calls `present_read`, for one frame, on a request.
- A capture costs one GPU stall and one allocation of the picture on the frame thread. That frame can be late.
- A new display backend that can read its picture overrides `present_read`. One that cannot keeps the default.

## Alternatives

- A second render of the scene with the CPU reference renderer: rejected. It is a second path that can differ from the GLES picture, and a GPU game picture would need a read of the core image first.
- A `read_last()` method after `present`: rejected. After the swap the back buffer of a window surface is undefined.
- A request flag on the display (`capture_next()`, then `take_capture()`): rejected. It puts state in the backend that the caller can forget, and one call says the same.
- A read of the scanout buffer through writeback for `scanout`: rejected for now. It changes the commit path of the product, and only `vkms` has the connector.
