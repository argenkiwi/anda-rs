# Program Specifications

This program is a doubler application. It shows how nodes can be reused across related graphs that have different (divergent) state. It reuses `START` from the counter program, and it reuses the counter's tick node with a different operation.

## Nodes

### Start
- Shared with the counter program.
- Initial node of the application.
- Prompts the user to enter a starting number.
- If the input is empty, it transitions to `REMEMBER` using the default value.
- If the number entered is valid, it transitions to `REMEMBER`.
- If the number entered is invalid, it displays an error message and transitions to `START`.

### Remember
- Records the entered number as the original number, then transitions to `DOUBLE`.

### Double
- The counter's tick node, configured to double instead of increment.
- Prints the current number, waits for a second and doubles it.
- It randomly decides whether to transition to `DOUBLE` or to `DIFF`.
- If doubling would overflow, it leaves the number unchanged and transitions to `DIFF`.

### Diff
- Displays the difference between the final number and the original number, then terminates.

## Shared State

The shared state consists of:
- `original`: The number entered at the start. Only doubler-specific nodes use it.
- `current`: The number being doubled. Shared nodes see it as the state's value.
