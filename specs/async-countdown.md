# Program Specifications

This program is the countdown (see `countdown.md`) run as an async graph on tokio. It shows async nodes, a sync node joined to an async graph, and an async checkpoint after every node so an interrupted run carries on where it stopped.

## Nodes

### Start
- Shared with the counter and countdown programs (a sync node).
- Behaves as in `countdown.md`.

### Step
- An async node.
- Prints the remaining number.
- If it is zero or below, terminates.
- Otherwise awaits a one-second timer, decrements the number and transitions to `STEP`.

## Checkpoints

- After every node, the next node and the state are written to a JSON file in the system temp directory.
- When the program ends, the file is removed.
- On start, if the file exists, the program resumes from it instead of prompting, so stopping it mid-countdown (e.g. Ctrl-C) and running it again carries on the countdown. The node that was interrupted runs again.
- If a checkpoint can't be written, the program reports the error and exits with a non-zero status.

## Shared State

The shared state consists of:
- `remaining`: An integer representing the number left to count down.
