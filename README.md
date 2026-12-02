# anda

**Programs as graphs: atomic nodes connected declaratively by their outcomes.**

[![Rust](https://img.shields.io/badge/rust-2024_edition-orange?logo=rust)](https://www.rust-lang.org/)

anda is a small, dependency-free Rust library for building programs as state machines. You write small, isolated **nodes**, declare where each of their **outcomes** leads, and the compiler checks that nothing is left unwired.

- **Exhaustive by construction**: every node is defined, every outcome is routed and every target exists, enforced by plain `match` expressions.
- **Reusable nodes**: write a node once, use it in graphs with different state.
- **Testable side effects**: I/O, clocks and randomness go through an environment you can swap for a scripted one.
- **Zero dependencies**: the whole library is a single file.

## Concepts

| Concept | Description |
| --- | --- |
| **Node** | An atomic unit of logic. Takes the state and an environment, returns the updated state and an *outcome*. |
| **Outcome** | A field-less enum declared by each node (e.g. `Done`, `Error`, `Cancel`). |
| **Router** | A `match` that maps every outcome of a node to `Next::To(node)` or `Next::End`. |
| **Graph** | Keyed by an enum of node names. A factory function `fn(K) -> Routed<S, E, K>` builds each node, on first use. |
| **State `S`** | Shared by all nodes in a graph. Each node receives it and returns it. |
| **Environment `E`** | Passed as `&mut E` to every node for side effects. Use `()` for pure graphs. |

## Quick start

anda isn't published on crates.io yet, so depend on it from Git:

```toml
[dependencies]
anda = { git = "https://github.com/argenkiwi/anda.git" }
```

```rust
use anda::{Graph, Next, Node, NodeId, Outcome, Routed};

struct Inc;

#[derive(Clone, Copy, Debug, Outcome)]
enum IncOutcome { Again, Done }

impl Node<u32> for Inc {
    type Outcome = IncOutcome;

    fn run(&mut self, n: u32, _env: &mut ()) -> (u32, IncOutcome) {
        let n = n + 1;
        (n, if n < 3 { IncOutcome::Again } else { IncOutcome::Done })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
enum Id { Inc }

fn node(id: Id) -> Routed<u32, (), Id> {
    match id {
        Id::Inc => Routed::new(Inc, |o| match o {
            IncOutcome::Again => Next::To(Id::Inc),
            IncOutcome::Done => Next::End,
        }),
    }
}

let exit = Graph::new(Id::Inc, node).run(0, &mut ());
assert_eq!(exit.state, 3);
assert_eq!(exit.outcome, "Done");
```

`Graph::run` returns an `Exit` with the final `state`, the `last_node`, the `outcome` that ended the program and the number of `steps` executed.

> [!IMPORTANT]
> Forgetting to route an outcome is a compile error, not a runtime surprise. Write routers as `match` expressions (not `_ =>` catch-alls) to keep that guarantee.

## Diagrams and validation

`Graph::describe()` returns the nodes and the edge each outcome takes. Render it with `to_mermaid()` and check it with `validate()`, which reports unreachable nodes and nodes with no path to `Next::End`. Both the node-name enum and every outcome enum need their derives (`#[derive(NodeId)]`, `#[derive(Outcome)]`).

```rust
let description = graph.describe();
assert!(description.validate().is_empty());
println!("{}", description.to_mermaid());
```

For a left-to-right layout or a title, use `to_mermaid_with(&MermaidOptions { direction: Direction::LeftRight, title: Some("Countdown".into()) })`.

`cargo run -p countdown -- --diagram` prints the countdown graph:

```mermaid
flowchart TD
    anda_entry(( )) --> n0
    n0["Start"]
    n1["Step"]
    n0 -->|"Empty / Valid"| n1
    n0 -->|"Invalid"| n0
    n0 -->|"IoError"| anda_end
    n1 -->|"Continue"| n1
    n1 -->|"Done"| anda_end
    anda_end([end])
```

## Reuse and side effects

**Reuse nodes across graphs** by making them generic over a trait that describes only the state they need, rather than a concrete state type:

```rust
impl<S: HasCount> Node<S> for Inc { /* ... */ }
```

**Keep side effects in the environment.** anda defines no effect traits: your application picks `E`, usually a type implementing its own traits (`Console`, `Clock`, ...), and nodes bound `E` by the effects they use. In tests, swap in a scripted environment to run a whole graph deterministically with no real I/O or sleeping.

## Examples

The workspace includes three runnable programs built from shared building blocks. Their behaviour is described in [`specs/`](specs/).

| Example | Shows | Run |
| --- | --- | --- |
| [`counter`](examples/counter) | Stages, transitions and a randomised loop | `cargo run -p counter` |
| [`doubler`](examples/doubler) | Reusing nodes in a graph with different state | `cargo run -p doubler` |
| [`countdown`](examples/countdown) | A deterministic end condition | `cargo run -p countdown` |

The countdown graph, from `examples/countdown/src/main.rs`:

```rust
fn node<E: Console + Clock + 'static>(id: Id) -> Routed<State, E, Id> {
    match id {
        Id::Start => Routed::new(StartNode, |o| match o {
            StartOutcome::Empty | StartOutcome::Valid => Next::To(Id::Step),
            StartOutcome::Invalid => Next::To(Id::Start),
            StartOutcome::IoError => Next::End,
        }),
        Id::Step => Routed::new(StepNode { delay: TICK }, |o| match o {
            StepOutcome::Continue => Next::To(Id::Step),
            StepOutcome::Done => Next::End,
        }),
    }
}
```

```text
           Invalid
          ┌──────┐
          ▼      │      Continue
       ┌───────┐ │     ┌──────┐
       │ START ├─┘     ▼      │
       └───┬───┘   ┌──────┐   │ Done
           └──────►│ STEP ├───┴──────► (end)
      Valid/Empty  └──────┘
```

### Project layout

```text
src/lib.rs            the library
examples/shared/      anda-shared: ports/ (effect traits), env/ (system and scripted
                      environments), nodes/ (reusable nodes)
examples/<graph>/     one crate per graph: main.rs, state.rs, nodes/ (graph-local nodes)
specs/                plain-language specifications for each example
```

A node starts graph-local and moves to `examples/shared` only once a second graph needs it.

## Development

Requires a recent Rust toolchain with edition 2024 support.

```sh
cargo test --workspace   # library, doc tests (including the compile_fail check) and examples
```

## Design notes

- Nodes are instantiated lazily on first visit and kept for the lifetime of the `Graph`, so they are shared across runs of the same graph.
- Routers are opaque closures, so `Graph::describe` evaluates each one once per outcome (using `Outcome::ALL`, from `#[derive(Outcome)]`) to recover the edges. Routers must therefore be pure. Describing builds every node, unlike a run.
- `Node::Outcome` must implement `Outcome` (derive it; it requires `Copy + Debug`). Its `Debug` form is recorded in `Exit::outcome` only when the program ends.
