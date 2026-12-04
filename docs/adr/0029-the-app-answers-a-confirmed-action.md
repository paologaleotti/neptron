# 0029: The app answers a confirmed action that ends while the run goes on

- Status: accepted
- Date: 2026-12-04
- Task: T134

## Context

An action row with a `Confirmation` shows a box with its `working` text after the player confirms, for example `Saving...` or `Resetting...`. The box takes only back.

Before this decision the UI closed the box when it saw the row gone, disabled, or with no question in a snapshot. The UI reads the snapshot at the start of a frame. The app sets the row busy when it sends the job, and can take the result of the job later in the same frame. Then the UI never sees the busy row, and the box stays until the player presses back. On the Linux CI runner a save onto a used slot hit this, because the state worker wrote the file before the end of the frame.

Other paths left the box open with the row enabled: a save request that the session refused (`Busy`, or a core that makes no state), and a controller reset that failed. The error went only to the log.

## Decision

1. `Snapshot` gets `action_done: Vec<ActionId>`: every action that ended in the frame while the run goes on, with success or with failure, in the order they ended. The app fills it for one `Screens::update`, then empties it with `clear`, so a steady frame makes no allocation.
2. The box after the confirm of an action row closes when `action_done` holds its action, when the player presses back, or when its page leaves the screen (for example when the quick menu closes). Nothing else closes it.
3. An answer closes only a box that was open at the start of the update. The router gives the answers to the first `follow` of an update only. A box that the actions of the same update open waits for a later snapshot, so the answer of an earlier action on the same row does not close it.
4. The box keeps the label of the row and the `working` text from the moment the player confirms. The row can be disabled, lose its question, or be missing while the page loads again.
5. The question before the confirm still closes when its row is gone, disabled, or has no question, so the player cannot confirm an action that is not available.
6. An action that ends the run (reboot, shut down, a written format request that reboots) gives no answer. Its box stays until the run ends.
7. The app answers a save state when the worker reports it saved or failed, a state request that the session refused, a controller reset (success and failure), a format request that failed or waits for the next start, and a power or format request that the run does not take.
8. The options screen does not change. A choice option sends a value, not an action. Its box closes when the option is in use or a new notice shows.

## Consequences

- One rule closes the box, and the app decides it from the result of the action. The UI keeps no knowledge of busy rows or of frame order.
- An action with a `working` text that ends while the run goes on must answer. With no answer, the box stays until back. A new such action needs a test that the shell answers it.
- Rows with no box answer through the same field: a save onto an empty slot, a load and an undo. The UI ignores an answer that no open box waits for.
- A refused save request now shows the notice of a failed save, with the reason of the session.

## Alternatives

- The app holds the busy row for one more frame: rejected. It copies two internals of the UI into the app (the read at the start of a frame, and the close on a disabled row), and it leaves the box open for a request that is refused or a reset that fails.
- One `Option<ActionId>`: rejected. Two actions can end in one frame, for example a refused replace of one slot while the save of another slot ends, and the second answer would hide the first.
- A counter of ended actions: rejected. It does not say which box closes.
- A close on any new notice, as the options screen does: rejected. A save that works shows no notice.
