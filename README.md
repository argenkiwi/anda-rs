# anda

**Programs as graphs: atomic nodes connected declaratively by their outcomes.**

[![Rust](https://img.shields.io/badge/rust-2024_edition-orange?logo=rust)](https://www.rust-lang.org/)

anda is a small, dependency-free Rust library for building programs as state machines. You write small, isolated **nodes**, declare where each of their **outcomes** leads, and the compiler checks that nothing is left unwired.

- **Exhaustive by construction**: every node is defined, every outcome is routed and every target exists, enforced by plain `match` expressions.
- **Reusable nodes**: write a node once, use it in graphs with different state.
- **Testable side effects**: I/O, clocks and randomness go through an environment you can swap for a scripted one.
- **Resumable**: checkpoint a run between nodes and carry on later, even in another process.
- **Zero dependencies by default**: the core library has none; the optional `serde` feature adds one.

## Concepts

| Concept | Description |
| --- | --- |
| **Node** | An atomic unit of logic. Takes the state and an environment, returns the updated state and an *outcome*. |
| **Outcome** | A field-less enum declared by each node (e.g. `Done`, `Error`, `Cancel`). |
| **Router** | A `match` that maps every outcome of a node to `Next::To(node)` or `Next::End`. |
| **Graph** | Keyed by an enum of node names. A factory function `fn(K) -> Routed<S, E, K>` builds each node, on first use. |
| **State `S`** | Shared by all nodes in a graph. Each node receives it and returns it. |
| **Environment `E`** | Passed as `&mut E` to every node for side effects. Use `()` for pure graphs. |
| **Cursor** | A checkpoint between nodes: the next node, its input state and the steps run so far. |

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

## Stepping and resuming

`Graph::run` goes from the entry to `Next::End` in one go. To survive interruptions (an evicted worker, a CPU budget, a deploy), drive the graph a node at a time with a `Cursor`:

- `graph.cursor(input)` creates a cursor at the entry node.
- `graph.step(cursor, &mut env)` runs one node and returns `StepResult::Next { cursor, last_node, outcome }` or `StepResult::Done(exit)`.
- `graph.resume(cursor, &mut env, max_steps, on_step)` steps until the program ends (`Resumed::Done(exit)`) or pauses cleanly (`Resumed::Paused(cursor)`).

`resume` pauses before the next node when:

| Trigger | Pauses when |
| --- | --- |
| `max_steps: Option<usize>` | this call has run that many nodes (`None` means no limit; `Some(0)` runs nothing) |
| `on_step` returns `ControlFlow::Break(())` | it runs after every node with the result and `&mut env`, so use it to save the cursor, or to honour a pause flag a node set in `env` or another thread set in an `AtomicBool` |

If the node that just ran ended the program, `resume` returns `Done` whatever `on_step` returns.

```rust
use std::ops::ControlFlow;
use anda::{Resumed, StepResult};

let mut graph = countdown_graph();
let start = load_checkpoint().unwrap_or_else(|| graph.cursor(State::default()));

match graph.resume(start, &mut env, Some(100), |r, _env| {
    match r {
        StepResult::Next { cursor, .. } => save_checkpoint(cursor),
        StepResult::Done(_) => clear_checkpoint(),
    }
    ControlFlow::Continue(())
}) {
    Resumed::Done(exit) => println!("finished: {}", exit.outcome),
    Resumed::Paused(_) => schedule_continuation(), // picks up from the saved cursor
}
```

A fresh `Graph` can resume any cursor: nodes are rebuilt lazily by the factory. `on_step` can't fail or await; for a checkpoint write that can, such as async storage in a worker, use [`AsyncGraph::resume`](#async).

Enable the `serde` feature to serialise `Cursor` and `Exit` (and derive `Serialize`/`Deserialize` on your state and node-name enum). A stored cursor that names an unknown node fails to deserialise, so it never reaches the graph.

```toml
anda = { git = "https://github.com/argenkiwi/anda.git", features = ["serde"] }
```

> [!IMPORTANT]
> Checkpoints happen only between completed nodes, so a crash mid-node replays that node from its saved cursor: each node runs **at least** once, not exactly once. Nodes a run may replay should have idempotent side effects.

> [!WARNING]
> Only the state `S` and the position are checkpointed. Fields a node changes on `&mut self` are lost when a new `Graph` resumes the cursor, so keep anything that must survive in `S`. After a node panics, resume from the last saved cursor on a new `Graph`.

## Async

For hosts whose I/O is async (workers-rs, tokio), enable the `async` feature. It adds no dependencies.

```toml
anda = { git = "https://github.com/argenkiwi/anda.git", features = ["async"] }
```

| Sync | Async |
| --- | --- |
| `Node` (`fn run`) | `AsyncNode` (`async fn run`) |
| `Routed::new(node, router)` | `AsyncRouted::new(async_node, router)`, or `AsyncRouted::sync(node, router)` to reuse a sync node |
| `Graph` | `AsyncGraph`: same `cursor`, `describe`, and `async` `step`, `run`, `resume` |

`Cursor`, `StepResult`, `Resumed` and `Exit` are shared. `AsyncGraph::resume` awaits its `on_step`, which returns `Result<ControlFlow<()>, X>`. If it returns `Err`, `resume` stops with `Interrupted { result, error }`: the step that ran but wasn't saved, plus the error, so no in-memory progress is lost.

```rust
async fn save(r: &StepResult<State, Id>, env: &mut Env) -> io::Result<ControlFlow<()>> {
    env.storage.put("checkpoint", r).await?;
    Ok(ControlFlow::Continue(()))
}

match graph.resume(start, &mut env, None, save).await {
    Ok(Resumed::Done(exit)) => println!("finished: {}", exit.outcome),
    Ok(Resumed::Paused(_)) => schedule_continuation(),
    Err(Interrupted { result, error }) => retry_save_later(result, error),
}
```

> [!IMPORTANT]
> The futures are not `Send`: a run holds `&mut env` across awaits, and the target hosts are single-threaded. On tokio, run graphs on a current-thread runtime (`#[tokio::main(flavor = "current_thread")]`) or inside a `LocalSet`, not with `tokio::spawn`.

Cancellation is just dropping the future. Dropping a `resume` future mid-node (a timeout, a cancelled request) is the same as a crash there: resume from the last saved cursor and that node runs again. As with the sync graph, each node runs at least once.

## Reuse and side effects

**Reuse nodes across graphs** by making them generic over a trait that describes only the state they need, rather than a concrete state type:

```rust
impl<S: HasCount> Node<S> for Inc { /* ... */ }
```

**Keep side effects in the environment.** anda defines no effect traits: your application picks `E`, usually a type implementing its own traits (`Console`, `Clock`, ...), and nodes bound `E` by the effects they use. In tests, swap in a scripted environment to run a whole graph deterministically with no real I/O or sleeping.

## Examples

The workspace includes four runnable programs built from shared building blocks. Each one's behaviour is described in its `SPECS.md` (for example [`examples/counter/SPECS.md`](examples/counter/SPECS.md)).

| Example | Shows | Run |
| --- | --- | --- |
| [`counter`](examples/counter) | Stages, transitions and a randomised loop | `cargo run -p counter` |
| [`doubler`](examples/doubler) | Reusing nodes in a graph with different state | `cargo run -p doubler` |
| [`countdown`](examples/countdown) | A deterministic end condition | `cargo run -p countdown` |
| [`async-countdown`](examples/async-countdown) | The countdown on tokio, with an async node, a sync node joined through the adapter, and a file checkpoint after every node (Ctrl-C, then run it again to resume) | `cargo run -p async-countdown` |

The countdown graph, from `examples/countdown/src/graph.rs`:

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
examples/<graph>/     one crate per graph: graph.rs (nodes and routing), main.rs (entry point),
                      SPECS.md (plain-language spec), state.rs, nodes/ (graph-local nodes)
```

A node starts graph-local and moves to `examples/shared` only once a second graph needs it.

## Development

Requires a recent Rust toolchain with edition 2024 support.

```sh
cargo test --workspace               # library, doc tests (including the compile_fail check) and examples
cargo test -p anda --features serde  # also the Cursor/Exit serialisation round trip
cargo test -p anda --all-features    # also the async graph
```

## Design notes

- Nodes are instantiated lazily on first visit and kept for the lifetime of the `Graph`, so they are shared across runs of the same graph.
- Routers are opaque closures, so `Graph::describe` evaluates each one once per outcome (using `Outcome::ALL`, from `#[derive(Outcome)]`) to recover the edges. Routers must therefore be pure. Describing builds every node, unlike a run.
- `Node::Outcome` must implement `Outcome` (derive it; it requires `Copy + Debug`). `Graph::run` records its `Debug` form in `Exit::outcome` only when the program ends; `Graph::step` records it on every step (`StepResult::Next::outcome`).

## Releases

Every pull request into `main` must carry exactly one label declaring its semver impact:

| Label | Effect on merge |
| --- | --- |
| `semver:patch` | `x.y.Z+1`, new release |
| `semver:minor` | `x.Y+1.0`, new release |
| `semver:major` | `X+1.0.0`, new release |
| `semver:none` | no version change, no release (docs, CI, tests) |

On merge, a workflow runs the tests, bumps the version in `Cargo.toml` and `anda-derive/Cargo.toml` (including the `anda-derive` dependency pin), commits it, tags `vX.Y.Z` and creates a GitHub Release with generated notes. The example crates keep their own version.
