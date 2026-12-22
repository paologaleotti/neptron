# The orchestrator

This file is for the orchestrator of the run. A task agent does not need it. `CLAUDE.md` holds the rules for every agent, and its rule numbers are used here.

## The flow of one task

1. Check the repository (see "Checks around a merge"). Set the task to `in_progress` on the board. Make the worktree with `cargo xtask worktree new <task>`.
2. Ask the owner the product questions of the task (rule 20). No implementer starts before the answers that shape the result. A large UI task has a design step first, and the owner approves the design before the implementation. The small details are yours.
3. Start the implementer with a short brief: the goal, the owned paths, the documents and the sections to read, what done looks like, and what the report must hold. Do not copy a document into the brief.
4. For a task that changes a screen, the first result of the implementer is the set of pictures from the real code (rule 21). Look at them and send them to the owner. Let the task continue when the look is right to you; do not wait for an answer.
5. The implementer finishes with the tests of its crates and clippy green. It does not run the gate of the task and it does not check each commit.
6. Start the review on the local diff against `main` (rule 7). The reviewer changes no file and runs no build.
7. The implementer applies the fixes, each in the commit it belongs to, and then runs the gate of the task one time on the final tree (rule 14).
8. Run `target/orchestrator/percommit0.sh`: T0 on each commit, one time.
9. Merge with `target/orchestrator/merge.sh <task>`. It rebases, runs T1 in the worktree only if the tree has no fresh passing report, and moves `main` forward (fast-forward only).
10. Update the board and the open points, run `cargo xtask rules`, and push `main` in one push. The build of `main` that keeps its `target/` warm runs in the background and does not block the push.

## One gate for one tree

A gate result belongs to a tree. The merge script takes the report of the worktree (`target/verify/report.json`) as the gate of the branch when all of these hold: the report says pass at tier 1 or higher, the report is newer than the last commit of the branch, the worktree is clean, and the rebase onto `main` moved nothing. In every other case the script runs T1 in the worktree before the merge. Because the merge is fast-forward only, the tree of `main` after the merge is the tree that passed.

A task with a gate above T2 (QEMU, T3) runs those commands one time, on the final tree, before the merge.

## What an agent cannot sign off alone

- The reviewer opens and approves each new and each changed golden.
- The orchestrator looks at the pictures of a change to a screen (rule 21).
- The owner approves a change to a safety limit or to a monitor preset, and a new or changed kernel patch.
- Only the owner gives a result on real hardware (`needs-hardware`).

## The archive at a release tag

In the push of a release tag, the orchestrator moves each settled entry of `docs/open-points.md` to `docs/archive/open-points.md`, word for word and with its id. An entry is settled when it is `closed`, or when it is `decided` and the code follows it. An entry with a later step that has no task stays. No id is lost: the ids of the two files together are the ids of before. The board has no archive yet, because `cargo xtask rules` reads every task id from `docs/taskboard.toml`.

## Checks around a merge

Before a task starts and before and after each merge: `core.bare` is false, the main checkout is clean, `main` is at the expected commit, and `git worktree list` shows only the expected worktrees.

## Rule 20 in full

Before a task starts, the orchestrator asks the owner the product questions of the task: what the user sees (a screen, a text, the picture, the sound, the controls) and which rule decides each case. Each question comes with its options and a recommendation. No implementer starts until the owner has answered the questions that shape the result.

A large UI task starts with a design step: a spec and mock pictures of the main cases. The design step lists its questions and writes no product code. The implementation starts only when the design is sound and the owner approves it.

During the work, the orchestrator decides the small details itself, from the approved design, the specs and the known rules of the owner: plug and play, intuitive, a helper never limits the player (`docs/spec/controls.md`, decision 11; this does not concern the monitor rails), and rule 23. It does not stop the task for each detail. It sends the owner the pictures of the main cases while the work goes on, for UI work and for anything important, and the owner can change a thing after. A question that changes the scope, the direction of the product or the order of the board, or that cannot be undone cheaply, goes to the owner first.

Choices that are internal to the code stay with the orchestrator and go in the report.

## Rule 21 in full

Look at the pictures. Before a change to what the screen shows merges (the picture of a game, a mode, an orientation, a menu layout), the orchestrator opens the pictures of its main cases itself, as a player sees them, and checks the shape and the position with numbers where the simulator gives them. A test frame for such a picture shows shape and direction; a noise pattern does not count. Such a change also gets a review. The screen simulator (`cargo xtask screen`) is the first gate: a change to the picture passes its stored cases and the orchestrator's look at its pictures before the owner tests it on a real CRT or panel, and a fault found on a real screen that the simulator did not show becomes a new simulator case.

For a screen task, the look comes first: the orchestrator sees the real pictures before the tests, the review and the gate, and the owner gets them at the same time and can change a thing after. "Do not wait for an answer" is about these pictures during the work. It does not replace the owner's approval of the design of a large UI task (rule 20).

## Rule 22 in full

Keep the board true. `docs/taskboard.toml` changes in the same push as the work: a task goes to `in_progress` when its agent starts and to `merged` in the push of its merge. Work that has no task gets one before it starts, and a leftover that a report names becomes a task or a line in an existing task in that same push. Nothing lives only in a report. The board is by release, not by build order:
    - Each task has a `release`: a version, or `later` for work with no release yet. The file lists each release with its state: `released`, `current` (exactly one) or `planned`.
    - A released version holds no open task. In the push of a release tag, each open task of that release moves to the current release or to `later`.
    - Only the open tasks of the current release have a `priority`, 1 first, with no gaps. The owner sets the order, and the orchestrator keeps the numbers current in the same push. The next task to start is the one with the lowest number whose needs are merged.
    - A new task gets the id `T` and three digits, in one sequence from `T101`. An id never changes and is never used again: it is in commits, specs and open points. The older prefixes are history.
    - A task name starts with what the user gets, in a few words, before any detail.
