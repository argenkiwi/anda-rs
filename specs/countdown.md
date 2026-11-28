# Program Specifications

This program is a countdown. It shows a graph with a deterministic end condition, reusing `START` from the counter program with a node of its own.

## Nodes

### Start
- Shared with the counter program.
- Initial node of the application.
- Prompts the user to enter a number to count down from.
- If the input is empty, it transitions to `STEP` using the default value (0).
- If the number entered is valid, it transitions to `STEP`.
- If the number entered is invalid, it displays an error message and transitions to `START`.

### Step
- Prints the remaining number.
- If it is zero or below, terminates.
- Otherwise waits for a second, decrements the number and transitions to `STEP`.

## Shared State

The shared state consists of:
- `remaining`: An integer representing the number left to count down.
