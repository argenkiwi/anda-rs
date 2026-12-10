//! # anda
//!
//! Programs as graphs.
//!
//! - A [`Node`] is an atomic unit of domain logic: it takes an input and
//!   returns an output plus an *outcome*.
//! - Each node type declares its own outcome enum (e.g. `Done`, `Error`,
//!   `Cancel`), so a node can have one or more outcomes.
//! - A graph is keyed by an enum of node names (`K`). A factory function
//!   `fn(K) -> Routed<S, E, K>` matches on `K` and returns each node together
//!   with a *router* mapping every outcome of that node to [`Next::To`] another
//!   node or to [`Next::End`].
//! - A program ends when a router returns [`Next::End`].
//!
//! Because the factory and the routers are plain `match` expressions, the
//! compiler enforces that every node is defined, every outcome is routed and
//! every target is a declared node. Nothing is left implicit.
//!
//! All nodes in a graph share one state type `S`: each node receives the
//! current state as its input and returns the (possibly updated) state as its
//! output.
//!
//! ## Lazy instantiation
//!
//! The factory is called the first time a node is reached and the node is
//! kept for the lifetime of the [`Graph`] (so it is shared across runs of the
//! same graph). Nodes that are never reached are never constructed.
//!
//! ## Introspection
//!
//! [`Graph::describe`] returns a [`Description`]: every node with the edge
//! each of its outcomes takes. It needs the variants of the node-name enum and
//! of every outcome enum, which `#[derive(NodeId)]` and `#[derive(Outcome)]`
//! provide. [`Description::to_mermaid`] renders a diagram and
//! [`Description::validate`] reports unreachable nodes and nodes that can't
//! reach [`Next::End`]. Routers are called once per outcome, so they must be
//! pure. Describing constructs every node (without running it), unlike a run,
//! which only builds the nodes it reaches.
//!
//! ## Stepping and resuming
//!
//! [`Graph::run`] goes from the entry to [`Next::End`] in one go. To survive
//! interruptions (an evicted worker, a CPU budget, a deploy), drive the graph
//! a node at a time with a [`Cursor`]: the next node, its input state and the
//! number of steps run so far.
//!
//! - [`Graph::cursor`] creates a cursor at the entry node.
//! - [`Graph::step`] runs one node and returns a [`StepResult`].
//! - [`Graph::resume`] steps until the program ends, or until `max_steps`
//!   nodes have run or its `on_step` callback returns
//!   [`ControlFlow::Break`], and returns a [`Resumed`].
//!
//! Save the cursor in `on_step` (or between your own `step` calls, e.g. in
//! an async host) and pass it to `resume` on a new [`Graph`] to carry on.
//! Checkpoints only happen between completed nodes, so a crash mid-node
//! replays that node: each node runs *at least* once, and its side effects
//! should be idempotent. Only the state and position are checkpointed, not
//! fields a node keeps on `&mut self`. Enable the `serde` feature to
//! serialise [`Cursor`] and [`Exit`].
//!
//! ```
//! # use anda::{Graph, Next, Node, Outcome, NodeId, Routed, Resumed, StepResult};
//! # use std::ops::ControlFlow;
//! # struct Inc;
//! # #[derive(Clone, Copy, Debug, Outcome)] enum IncOutcome { Again, Done }
//! # impl Node<u32> for Inc {
//! #     type Outcome = IncOutcome;
//! #     fn run(&mut self, n: u32, _: &mut ()) -> (u32, IncOutcome) {
//! #         (n + 1, if n + 1 < 3 { IncOutcome::Again } else { IncOutcome::Done })
//! #     }
//! # }
//! # #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)] enum Id { Inc }
//! # fn node(_: Id) -> Routed<u32, (), Id> {
//! #     Routed::new(Inc, |o| match o { IncOutcome::Again => Next::To(Id::Inc), IncOutcome::Done => Next::End })
//! # }
//! let mut saved = None;
//! let start = Graph::new(Id::Inc, node).cursor(0);
//! let res = Graph::new(Id::Inc, node).resume(start, &mut (), Some(2), |r, _| {
//!     if let StepResult::Next { cursor, .. } = r {
//!         saved = Some(cursor.clone()); // e.g. write it to storage
//!     }
//!     ControlFlow::Continue(())
//! });
//! assert!(matches!(res, Resumed::Paused(_)));
//!
//! // Later, possibly in another process: carry on from the checkpoint.
//! let res = Graph::new(Id::Inc, node).resume(saved.unwrap(), &mut (), None, |_, _| ControlFlow::Continue(()));
//! let Resumed::Done(exit) = res else { unreachable!() };
//! assert_eq!((exit.state, exit.steps), (3, 3));
//! ```
//!
//! ## Async
//!
//! The `async` feature (no extra dependencies) adds async counterparts for
//! hosts whose I/O is async, such as workers-rs: [`AsyncNode`] (with
//! `async fn run`), [`AsyncRouted`] and [`AsyncGraph`], which has the same
//! `cursor`, `step`, `run`, `resume` and `describe` and reuses [`Cursor`],
//! [`StepResult`], [`Resumed`] and [`Exit`]. Sync nodes join an async graph
//! through [`AsyncRouted::sync`].
//!
//! [`AsyncGraph::resume`] awaits an `on_step` that can fail, e.g. a storage
//! write: on `Err` it stops and returns [`Interrupted`], holding the step that
//! ran but wasn't saved and the error.
//!
//! - Each node still runs *at least* once. Dropping a `resume` future
//!   mid-node is the same as a crash there: resume from the last saved cursor
//!   and the node runs again.
//! - The futures are not `Send`. On tokio, run graphs on a current-thread
//!   runtime or inside a `LocalSet`.
//!
//! ```
//! # #[cfg(feature = "async")] {
//! use anda::{AsyncGraph, AsyncNode, AsyncRouted, Next, NodeId, Outcome, Resumed, StepResult};
//! use std::ops::ControlFlow;
//!
//! struct Inc;
//! #[derive(Clone, Copy, Debug, Outcome)]
//! enum IncOutcome { Again, Done }
//!
//! impl AsyncNode<u32> for Inc {
//!     type Outcome = IncOutcome;
//!     async fn run(&mut self, n: u32, _env: &mut ()) -> (u32, IncOutcome) {
//!         let n = n + 1; // e.g. after awaiting a fetch
//!         (n, if n < 3 { IncOutcome::Again } else { IncOutcome::Done })
//!     }
//! }
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
//! enum Id { Inc }
//!
//! fn node(_: Id) -> AsyncRouted<u32, (), Id> {
//!     AsyncRouted::new(Inc, |o| match o {
//!         IncOutcome::Again => Next::To(Id::Inc),
//!         IncOutcome::Done => Next::End,
//!     })
//! }
//!
//! # fn block_on<F: Future>(f: F) -> F::Output {
//! #     let mut f = std::pin::pin!(f);
//! #     let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
//! #     loop { if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } }
//! # }
//! # block_on(async {
//! let mut saved = Vec::new(); // stands in for async storage
//! let mut graph = AsyncGraph::new(Id::Inc, node);
//! let start = graph.cursor(0);
//! let res = graph
//!     .resume(start, &mut (), None, async |r: &StepResult<u32, Id>, _: &mut ()| {
//!         if let StepResult::Next { cursor, .. } = r {
//!             saved.push(cursor.clone()); // e.g. storage.put(..).await?
//!         }
//!         Ok::<_, std::io::Error>(ControlFlow::Continue(()))
//!     })
//!     .await;
//! let Ok(Resumed::Done(exit)) = res else { unreachable!() };
//! assert_eq!((exit.state, saved.len()), (3, 2));
//! # });
//! # }
//! ```
//!
//! ## Reuse and side effects
//!
//! - To reuse a node across graphs with different state, make it generic over
//!   a trait describing only the state it needs (e.g.
//!   `impl<S: HasCount> Node<S> for Inc`) instead of a concrete state type.
//! - Side effects (I/O, clocks, randomness, network, storage, ...) go through
//!   an *environment* `E`, passed as `&mut E` to every node by
//!   [`Graph::run`]. anda doesn't define any effect traits: the application
//!   picks `E` (usually a type implementing its own effect traits) and nodes
//!   bound `E` by the effects they use. Pure graphs use `E = ()`. Tests swap
//!   in a scripted environment.
//!
//! ```
//! use anda::{Graph, Next, Node, Outcome, NodeId, Routed};
//!
//! struct Inc;
//! #[derive(Clone, Copy, Debug, Outcome)]
//! enum IncOutcome { Again, Done }
//!
//! impl Node<u32> for Inc {
//!     type Outcome = IncOutcome;
//!     fn run(&mut self, n: u32, _env: &mut ()) -> (u32, IncOutcome) {
//!         let n = n + 1;
//!         (n, if n < 3 { IncOutcome::Again } else { IncOutcome::Done })
//!     }
//! }
//!
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
//! enum Id { Inc }
//!
//! fn node(id: Id) -> Routed<u32, (), Id> {
//!     match id {
//!         Id::Inc => Routed::new(Inc, |o| match o {
//!             IncOutcome::Again => Next::To(Id::Inc),
//!             IncOutcome::Done => Next::End,
//!         }),
//!     }
//! }
//!
//! let exit = Graph::new(Id::Inc, node).run(0, &mut ());
//! assert_eq!(exit.state, 3);
//! assert_eq!(exit.outcome, "Done");
//! ```
//!
//! Forgetting to route an outcome is a compile error:
//!
//! ```compile_fail
//! # use anda::{Next, Node, Outcome, NodeId, Routed};
//! # struct N;
//! # #[derive(Clone, Copy, Debug, Outcome)] enum O { A, B }
//! # impl Node<()> for N { type Outcome = O; fn run(&mut self, s: (), _: &mut ()) -> ((), O) { (s, O::A) } }
//! # #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)] enum Id { N }
//! fn node(id: Id) -> Routed<(), (), Id> {
//!     match id {
//!         Id::N => Routed::new(N, |o| match o { O::A => Next::End }), // O::B is missing
//!     }
//! }
//! ```

// The "Async" section links to items that only exist with the feature.
#![cfg_attr(not(feature = "async"), allow(rustdoc::broken_intra_doc_links))]

extern crate self as anda;

#[cfg(feature = "async")]
mod async_graph;
mod describe;

pub use anda_derive::{NodeId, Outcome};
#[cfg(feature = "async")]
pub use async_graph::{AsyncGraph, AsyncNode, AsyncRouted, Interrupted};
pub use describe::{Description, Direction, Edge, MermaidOptions, NodeInfo, Problem};

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;
use std::ops::ControlFlow;

/// An enum of node outcomes. Derive it with `#[derive(Outcome)]`.
pub trait Outcome: Copy + Debug + 'static {
    /// Every variant, so a router can be evaluated once per outcome.
    const ALL: &'static [Self];
}

/// An enum of node names, the key of a graph. Derive it with
/// `#[derive(NodeId)]`.
pub trait NodeId: Copy + Eq + Hash + Debug + 'static {
    /// Every variant.
    const ALL: &'static [Self];
}

/// An atomic unit of domain logic.
///
/// A node takes the program state as input and returns the (possibly
/// updated) state together with one of its outcomes. The node's router uses
/// the outcome to decide which node runs next.
///
/// `E` is the environment through which the node performs side effects; see
/// the [crate docs](crate#reuse-and-side-effects).
pub trait Node<S, E = ()> {
    /// The outcomes this node can produce, usually a field-less enum.
    type Outcome: Outcome;

    fn run(&mut self, input: S, env: &mut E) -> (S, Self::Outcome);
}

/// Where the program goes after a node produced an outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next<K> {
    /// Run the node with this name next.
    To(K),
    /// End the program.
    End,
}

/// What a type-erased node decided after running.
enum Flow<K> {
    /// Run `K` next; carries the outcome's `Debug` form if it was requested.
    To(K, Option<String>),
    /// The program ends; carries the outcome's `Debug` form.
    End(String),
}

/// Routes `outcome` with `router`. Only formats the outcome when the program
/// ends or `name_outcome` asks for it.
fn route<K, O: Outcome>(router: &impl Fn(O) -> Next<K>, outcome: O, name_outcome: bool) -> Flow<K> {
    match router(outcome) {
        Next::To(next) => Flow::To(next, name_outcome.then(|| format!("{outcome:?}"))),
        Next::End => Flow::End(format!("{outcome:?}")),
    }
}

/// Every outcome of `O` with the edge `router` sends it along.
fn edges_of<K, O: Outcome>(router: &impl Fn(O) -> Next<K>) -> Vec<Edge<K>> {
    O::ALL
        .iter()
        .map(|&o| Edge {
            outcome: format!("{o:?}"),
            to: router(o),
        })
        .collect()
}

/// The [`StepResult`] of running `node` (the `steps`-th execution, counting
/// it) with `output` and `flow`. `flow` must name its outcome.
fn step_result<S, K>(node: K, steps: usize, output: S, flow: Flow<K>) -> StepResult<S, K> {
    match flow {
        Flow::To(next, outcome) => StepResult::Next {
            cursor: Cursor {
                node: next,
                state: output,
                steps,
            },
            last_node: node,
            outcome: outcome.expect("outcome is named when requested"),
        },
        Flow::End(outcome) => StepResult::Done(Exit {
            state: output,
            last_node: node,
            outcome,
            steps,
        }),
    }
}

/// Type-erased node together with its router.
trait Step<S, E, K> {
    /// Runs the node and routes its outcome. `name_outcome` asks for the
    /// outcome's `Debug` form even when the program doesn't end.
    fn step(&mut self, input: S, env: &mut E, name_outcome: bool) -> (S, Flow<K>);
    fn edges(&self) -> Vec<Edge<K>>;
}

struct Bound<S, E, K, N, R> {
    node: N,
    router: R,
    _marker: PhantomData<fn(S, &mut E) -> K>,
}

impl<S, E, K, N, R> Step<S, E, K> for Bound<S, E, K, N, R>
where
    N: Node<S, E>,
    R: Fn(N::Outcome) -> Next<K>,
{
    fn step(&mut self, input: S, env: &mut E, name_outcome: bool) -> (S, Flow<K>) {
        let (output, outcome) = self.node.run(input, env);
        (output, route(&self.router, outcome, name_outcome))
    }

    fn edges(&self) -> Vec<Edge<K>> {
        edges_of(&self.router)
    }
}

/// A node bundled with its router, as returned by a graph's node factory.
pub struct Routed<S, E, K>(Box<dyn Step<S, E, K>>);

impl<S: 'static, E: 'static, K: 'static> Routed<S, E, K> {
    /// Pairs `node` with `router`, which must handle every outcome of the
    /// node. Write the router as a `match` so the compiler checks that.
    pub fn new<N, R>(node: N, router: R) -> Self
    where
        N: Node<S, E> + 'static,
        R: Fn(N::Outcome) -> Next<K> + 'static,
    {
        Self(Box::new(Bound {
            node,
            router,
            _marker: PhantomData,
        }))
    }
}

/// How a program ended.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Exit<S, K> {
    /// Output of the last node that ran.
    pub state: S,
    /// Name of the last node that ran.
    pub last_node: K,
    /// The outcome routed to [`Next::End`] (its `Debug` form).
    pub outcome: String,
    /// How many node executions happened.
    pub steps: usize,
}

/// A position between node steps: the next node to run, its input state and
/// how many node executions have completed so far.
///
/// A cursor is a checkpoint: save it between steps and pass it to
/// [`Graph::step`] or [`Graph::resume`], on this or a new [`Graph`], to carry
/// on from there. With the `serde` feature it is serialisable when `S` and
/// `K` are.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Cursor<S, K> {
    /// Name of the next node to run.
    pub node: K,
    /// Input state for `node`.
    pub state: S,
    /// How many node executions have completed so far.
    pub steps: usize,
}

/// The result of running one node with [`Graph::step`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepResult<S, K> {
    /// The program goes on from `cursor`.
    Next {
        /// Where the program continues.
        cursor: Cursor<S, K>,
        /// Name of the node that just ran.
        last_node: K,
        /// The outcome it produced (its `Debug` form).
        outcome: String,
    },
    /// The node's outcome was routed to [`Next::End`].
    Done(Exit<S, K>),
}

/// The result of [`Graph::resume`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resumed<S, K> {
    /// The program ended.
    Done(Exit<S, K>),
    /// The program paused before running the node at this cursor.
    Paused(Cursor<S, K>),
}

/// A runnable program.
pub struct Graph<S, E, K> {
    entry: K,
    factory: fn(K) -> Routed<S, E, K>,
    /// Nodes instantiated so far.
    nodes: HashMap<K, Routed<S, E, K>>,
}

impl<S, E, K: Copy + Eq + Hash> Graph<S, E, K> {
    /// Creates a graph that starts at `entry`. `factory` builds the node with
    /// a given name, on first use.
    pub fn new(entry: K, factory: fn(K) -> Routed<S, E, K>) -> Self {
        Self {
            entry,
            factory,
            nodes: HashMap::new(),
        }
    }

    /// Runs from the entry node until a router returns [`Next::End`].
    /// Every node performs its side effects through `env`.
    pub fn run(&mut self, input: S, env: &mut E) -> Exit<S, K> {
        let mut current = self.entry;
        let mut state = input;
        let mut steps = 0;
        loop {
            let (output, flow) = self.advance(current, state, env, false);
            steps += 1;
            match flow {
                Flow::To(next, _) => {
                    state = output;
                    current = next;
                }
                Flow::End(outcome) => {
                    return Exit {
                        state: output,
                        last_node: current,
                        outcome,
                        steps,
                    };
                }
            }
        }
    }

    /// A [`Cursor`] at the entry node, before any step has run.
    pub fn cursor(&self, input: S) -> Cursor<S, K> {
        Cursor {
            node: self.entry,
            state: input,
            steps: 0,
        }
    }

    /// Runs the single node at `cursor` and returns where the program goes
    /// next. The node is built on first use, as in [`run`](Graph::run).
    pub fn step(&mut self, cursor: Cursor<S, K>, env: &mut E) -> StepResult<S, K> {
        let Cursor { node, state, steps } = cursor;
        let (output, flow) = self.advance(node, state, env, true);
        step_result(node, steps + 1, output, flow)
    }

    /// Steps from `start` until the program ends or pauses.
    ///
    /// It pauses, returning [`Resumed::Paused`] with the cursor of the next
    /// node to run, when
    /// - this call has run `max_steps` nodes (`None` means no limit), or
    /// - `on_step` returns [`ControlFlow::Break`].
    ///
    /// `on_step` is called after every node, with its result and the
    /// environment, before the next node starts: save the checkpoint there,
    /// and read any pause request a node left in `env`. If the node just run
    /// ended the program, `resume` returns [`Resumed::Done`] whatever
    /// `on_step` returns.
    pub fn resume<F>(
        &mut self,
        start: Cursor<S, K>,
        env: &mut E,
        max_steps: Option<usize>,
        mut on_step: F,
    ) -> Resumed<S, K>
    where
        F: FnMut(&StepResult<S, K>, &mut E) -> ControlFlow<()>,
    {
        let mut cursor = start;
        let mut executed = 0;
        loop {
            if max_steps.is_some_and(|max| executed >= max) {
                return Resumed::Paused(cursor);
            }
            let res = self.step(cursor, env);
            executed += 1;
            let flow = on_step(&res, env);
            match res {
                StepResult::Done(exit) => return Resumed::Done(exit),
                StepResult::Next { cursor: next, .. } => cursor = next,
            }
            if flow.is_break() {
                return Resumed::Paused(cursor);
            }
        }
    }

    /// Runs node `id`, building it first if needed.
    fn advance(&mut self, id: K, state: S, env: &mut E, name_outcome: bool) -> (S, Flow<K>) {
        let factory = self.factory;
        let node = self.nodes.entry(id).or_insert_with(|| factory(id));
        node.0.step(state, env, name_outcome)
    }
}

impl<S: 'static, E: 'static, K: NodeId> Graph<S, E, K> {
    /// Describes the graph's structure: every node and where each outcome
    /// leads. Builds every node with the factory (on throwaway instances,
    /// leaving the nodes cached for [`run`](Graph::run) untouched) but runs
    /// none. Calls each router once per outcome, so routers must be pure.
    pub fn describe(&self) -> Description<K> {
        Description {
            entry: self.entry,
            nodes: K::ALL
                .iter()
                .map(|&id| NodeInfo {
                    id,
                    edges: (self.factory)(id).0.edges(),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type Trace = Vec<&'static str>;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Outcome)]
    enum Done {
        Done,
    }

    /// Appends its tag to the trace.
    struct Tag(&'static str);
    impl<E> Node<Trace, E> for Tag {
        type Outcome = Done;
        fn run(&mut self, mut trace: Trace, _: &mut E) -> (Trace, Done) {
            trace.push(self.0);
            (trace, Done::Done)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Outcome)]
    enum Parity {
        Even,
        Odd,
    }

    struct CheckParity;
    impl Node<Trace> for CheckParity {
        type Outcome = Parity;
        fn run(&mut self, trace: Trace, _: &mut ()) -> (Trace, Parity) {
            let p = if trace.len().is_multiple_of(2) {
                Parity::Even
            } else {
                Parity::Odd
            };
            (trace, p)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Outcome)]
    enum Loop {
        Again,
        Finished,
    }

    struct CountTo(u32);
    impl Node<u32> for CountTo {
        type Outcome = Loop;
        fn run(&mut self, n: u32, _: &mut ()) -> (u32, Loop) {
            let n = n + 1;
            (
                n,
                if n < self.0 {
                    Loop::Again
                } else {
                    Loop::Finished
                },
            )
        }
    }

    /// Records every node's tag into the environment instead of the state.
    struct Log(&'static str);
    impl Node<(), Trace> for Log {
        type Outcome = Done;
        fn run(&mut self, _: (), log: &mut Trace) -> ((), Done) {
            log.push(self.0);
            ((), Done::Done)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
    enum Abc {
        A,
        B,
        C,
    }

    fn linear(id: Abc) -> Routed<Trace, (), Abc> {
        match id {
            Abc::A => Routed::new(Tag("a"), |Done::Done| Next::To(Abc::B)),
            Abc::B => Routed::new(Tag("b"), |Done::Done| Next::To(Abc::C)),
            Abc::C => Routed::new(Tag("c"), |Done::Done| Next::End),
        }
    }

    #[test]
    fn linear_graph_ends_on_end() {
        let exit = Graph::new(Abc::A, linear).run(vec![], &mut ());
        assert_eq!(exit.state, vec!["a", "b", "c"]);
        assert_eq!(exit.last_node, Abc::C);
        assert_eq!(exit.outcome, "Done");
        assert_eq!(exit.steps, 3);
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
    enum Solo {
        Count,
    }

    #[test]
    fn self_loop_runs_until_end() {
        fn node(_: Solo) -> Routed<u32, (), Solo> {
            Routed::new(CountTo(1000), |o| match o {
                Loop::Again => Next::To(Solo::Count),
                Loop::Finished => Next::End,
            })
        }
        let exit = Graph::new(Solo::Count, node).run(0, &mut ());
        assert_eq!(exit.state, 1000);
        assert_eq!(exit.steps, 1000);
        assert_eq!(exit.outcome, "Finished");
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
    enum Branch {
        Check,
        Even,
        Odd,
    }

    fn branching(id: Branch) -> Routed<Trace, (), Branch> {
        match id {
            Branch::Check => Routed::new(CheckParity, |o| match o {
                Parity::Even => Next::To(Branch::Even),
                Parity::Odd => Next::To(Branch::Odd),
            }),
            Branch::Even => Routed::new(Tag("even"), |Done::Done| Next::End),
            Branch::Odd => Routed::new(Tag("odd"), |Done::Done| Next::End),
        }
    }

    #[test]
    fn branching_follows_outcome() {
        let build = || Graph::new(Branch::Check, branching);
        assert_eq!(build().run(vec![], &mut ()).state, vec!["even"]);
        assert_eq!(build().run(vec!["x"], &mut ()).state, vec!["x", "odd"]);
    }

    #[test]
    fn entry_ending_immediately_runs_once() {
        fn node(id: Abc) -> Routed<Trace, (), Abc> {
            match id {
                Abc::A => Routed::new(Tag("a"), |Done::Done| Next::End),
                _ => unreachable!("never reached"),
            }
        }
        let exit = Graph::new(Abc::A, node).run(vec![], &mut ());
        assert_eq!(exit.state, vec!["a"]);
        assert_eq!(exit.last_node, Abc::A);
        assert_eq!(exit.steps, 1);
    }

    #[test]
    fn environment_is_shared_across_nodes() {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
        enum Ab {
            A,
            B,
        }
        fn node(id: Ab) -> Routed<(), Trace, Ab> {
            match id {
                Ab::A => Routed::new(Log("a"), |Done::Done| Next::To(Ab::B)),
                Ab::B => Routed::new(Log("b"), |Done::Done| Next::End),
            }
        }
        let mut log = Vec::new();
        Graph::new(Ab::A, node).run((), &mut log);
        assert_eq!(log, vec!["a", "b"]);
    }

    #[test]
    fn nodes_are_instantiated_lazily_and_once() {
        static BUILT: AtomicUsize = AtomicUsize::new(0);
        fn node(id: Branch) -> Routed<Trace, (), Branch> {
            BUILT.fetch_add(1, Ordering::SeqCst);
            branching(id)
        }
        let mut g = Graph::new(Branch::Check, node);
        // Check -> Even: Odd is never constructed.
        g.run(vec![], &mut ());
        assert_eq!(BUILT.load(Ordering::SeqCst), 2);
        // Second run reuses both nodes.
        g.run(vec![], &mut ());
        assert_eq!(BUILT.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn describe_lists_edges_per_outcome() {
        let d = Graph::new(Branch::Check, branching).describe();
        assert_eq!(d.entry, Branch::Check);
        let edge = |outcome: &str, to| Edge {
            outcome: outcome.to_string(),
            to,
        };
        assert_eq!(
            d.nodes,
            vec![
                NodeInfo {
                    id: Branch::Check,
                    edges: vec![
                        edge("Even", Next::To(Branch::Even)),
                        edge("Odd", Next::To(Branch::Odd))
                    ]
                },
                NodeInfo {
                    id: Branch::Even,
                    edges: vec![edge("Done", Next::End)]
                },
                NodeInfo {
                    id: Branch::Odd,
                    edges: vec![edge("Done", Next::End)]
                },
            ]
        );
        assert_eq!(d.validate(), vec![]);
    }

    #[test]
    fn describe_does_not_disturb_lazy_run_cache() {
        static BUILT: AtomicUsize = AtomicUsize::new(0);
        fn node(id: Branch) -> Routed<Trace, (), Branch> {
            BUILT.fetch_add(1, Ordering::SeqCst);
            branching(id)
        }
        let mut g = Graph::new(Branch::Check, node);
        g.describe();
        assert_eq!(BUILT.load(Ordering::SeqCst), 3);
        // The run still builds (and caches) only the nodes it reaches.
        g.run(vec![], &mut ());
        assert_eq!(BUILT.load(Ordering::SeqCst), 5);
        g.run(vec![], &mut ());
        assert_eq!(BUILT.load(Ordering::SeqCst), 5);
    }

    #[test]
    fn mermaid_options_set_direction_and_title() {
        fn node(_: Abc) -> Routed<Trace, (), Abc> {
            Routed::new(Tag("a"), |Done::Done| Next::End)
        }
        let out = Graph::new(Abc::A, node)
            .describe()
            .to_mermaid_with(&MermaidOptions {
                direction: Direction::LeftRight,
                title: Some("My \"graph\"".into()),
            });
        assert!(out.starts_with("---\ntitle: \"My #quot;graph#quot;\"\n---\nflowchart LR\n"));
    }

    #[test]
    fn mermaid_merges_parallel_edges_and_marks_end() {
        fn node(id: Branch) -> Routed<Trace, (), Branch> {
            match id {
                Branch::Check => Routed::new(CheckParity, |_| Next::To(Branch::Even)),
                Branch::Even => Routed::new(Tag("even"), |Done::Done| Next::End),
                Branch::Odd => Routed::new(Tag("odd"), |Done::Done| Next::End),
            }
        }
        assert_eq!(
            Graph::new(Branch::Check, node).describe().to_mermaid(),
            "flowchart TD\n\
             \x20   anda_entry(( )) --> n0\n\
             \x20   n0[\"Check\"]\n\
             \x20   n1[\"Even\"]\n\
             \x20   n2[\"Odd\"]\n\
             \x20   n0 -->|\"Even / Odd\"| n1\n\
             \x20   n1 -->|\"Done\"| anda_end\n\
             \x20   n2 -->|\"Done\"| anda_end\n\
             \x20   anda_end([end])\n"
        );
    }

    #[test]
    fn validate_reports_unreachable_nodes() {
        // Odd is never targeted.
        fn node(id: Branch) -> Routed<Trace, (), Branch> {
            match id {
                Branch::Check => Routed::new(CheckParity, |_| Next::To(Branch::Even)),
                Branch::Even => Routed::new(Tag("even"), |Done::Done| Next::End),
                Branch::Odd => Routed::new(Tag("odd"), |Done::Done| Next::End),
            }
        }
        assert_eq!(
            Graph::new(Branch::Check, node).describe().validate(),
            vec![Problem::Unreachable(Branch::Odd)]
        );
    }

    fn go<S, K>(_: &StepResult<S, K>, _: &mut impl Sized) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    #[test]
    fn cursor_and_step_advance_one_node_at_a_time() {
        let mut g = Graph::new(Abc::A, linear);
        let c0 = g.cursor(vec![]);
        assert_eq!(
            c0,
            Cursor {
                node: Abc::A,
                state: vec![],
                steps: 0
            }
        );
        let StepResult::Next {
            cursor: c1,
            last_node,
            outcome,
        } = g.step(c0, &mut ())
        else {
            panic!("expected Next");
        };
        assert_eq!((last_node, outcome.as_str()), (Abc::A, "Done"));
        assert_eq!(
            (c1.node, c1.steps, c1.state.clone()),
            (Abc::B, 1, vec!["a"])
        );
        let StepResult::Next { cursor: c2, .. } = g.step(c1, &mut ()) else {
            panic!("expected Next");
        };
        let StepResult::Done(exit) = g.step(c2, &mut ()) else {
            panic!("expected Done");
        };
        assert_eq!(exit, Graph::new(Abc::A, linear).run(vec![], &mut ()));
    }

    #[test]
    fn resume_on_a_new_graph_matches_an_uninterrupted_run() {
        fn node(_: Solo) -> Routed<u32, (), Solo> {
            Routed::new(CountTo(10), |o| match o {
                Loop::Again => Next::To(Solo::Count),
                Loop::Finished => Next::End,
            })
        }
        let expected = Graph::new(Solo::Count, node).run(0, &mut ());

        let mut g = Graph::new(Solo::Count, node);
        let Resumed::Paused(saved) = g.resume(g.cursor(0), &mut (), Some(4), go) else {
            panic!("expected a pause");
        };
        assert_eq!((saved.state, saved.steps), (4, 4));
        drop(g); // the "isolate" is evicted

        let res = Graph::new(Solo::Count, node).resume(saved, &mut (), None, go);
        assert_eq!(res, Resumed::Done(expected));
    }

    #[test]
    fn a_crash_mid_node_replays_it_from_the_last_checkpoint() {
        // B "crashes" (panics) the first time it runs.
        static B_RUNS: AtomicUsize = AtomicUsize::new(0);
        struct Flaky;
        impl Node<Trace> for Flaky {
            type Outcome = Done;
            fn run(&mut self, mut t: Trace, _: &mut ()) -> (Trace, Done) {
                if B_RUNS.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("evicted");
                }
                t.push("b");
                (t, Done::Done)
            }
        }
        fn node(id: Abc) -> Routed<Trace, (), Abc> {
            match id {
                Abc::B => Routed::new(Flaky, |Done::Done| Next::To(Abc::C)),
                _ => linear(id),
            }
        }

        let mut store: Option<Cursor<Trace, Abc>> = None;
        let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut g = Graph::new(Abc::A, node);
            g.resume(g.cursor(vec![]), &mut (), None, |r, _| {
                if let StepResult::Next { cursor, .. } = r {
                    store = Some(cursor.clone());
                }
                ControlFlow::Continue(())
            })
        }));
        assert!(crashed.is_err());
        let saved = store.expect("checkpoint after A");
        assert_eq!((saved.node, saved.steps), (Abc::B, 1));

        let Resumed::Done(exit) = Graph::new(Abc::A, node).resume(saved, &mut (), None, go) else {
            panic!("expected Done");
        };
        assert_eq!(exit.state, vec!["a", "b", "c"]);
        assert_eq!(exit.steps, 3);
        assert_eq!(B_RUNS.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn zero_max_steps_pauses_without_building_any_node() {
        static BUILT: AtomicUsize = AtomicUsize::new(0);
        fn node(id: Abc) -> Routed<Trace, (), Abc> {
            BUILT.fetch_add(1, Ordering::SeqCst);
            linear(id)
        }
        let mut g = Graph::new(Abc::A, node);
        let start = g.cursor(vec!["x"]);
        assert_eq!(
            g.resume(start.clone(), &mut (), Some(0), go),
            Resumed::Paused(start)
        );
        assert_eq!(BUILT.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn on_step_break_pauses_after_the_checkpoint() {
        let mut g = Graph::new(Abc::A, linear);
        let mut seen = vec![];
        let res = g.resume(g.cursor(vec![]), &mut (), None, |r, _| {
            let StepResult::Next { last_node, .. } = r else {
                return ControlFlow::Continue(());
            };
            seen.push(*last_node);
            if *last_node == Abc::B {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert_eq!(seen, vec![Abc::A, Abc::B]);
        assert_eq!(
            res,
            Resumed::Paused(Cursor {
                node: Abc::C,
                state: vec!["a", "b"],
                steps: 2
            })
        );
    }

    #[test]
    fn a_node_can_request_a_pause_through_env() {
        /// Environment with a pause flag a node can raise.
        #[derive(Default)]
        struct Budget {
            exhausted: bool,
        }
        struct Spend(&'static str);
        impl Node<Trace, Budget> for Spend {
            type Outcome = Done;
            fn run(&mut self, mut t: Trace, env: &mut Budget) -> (Trace, Done) {
                t.push(self.0);
                env.exhausted = self.0 == "a";
                (t, Done::Done)
            }
        }
        fn node(id: Abc) -> Routed<Trace, Budget, Abc> {
            match id {
                Abc::A => Routed::new(Spend("a"), |Done::Done| Next::To(Abc::B)),
                Abc::B => Routed::new(Spend("b"), |Done::Done| Next::To(Abc::C)),
                Abc::C => Routed::new(Spend("c"), |Done::Done| Next::End),
            }
        }
        let mut env = Budget::default();
        let mut g = Graph::new(Abc::A, node);
        let pause_when_exhausted = |_: &StepResult<Trace, Abc>, env: &mut Budget| {
            if env.exhausted {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let Resumed::Paused(c) = g.resume(g.cursor(vec![]), &mut env, None, pause_when_exhausted)
        else {
            panic!("expected a pause");
        };
        // A's work is kept; B hasn't run.
        assert_eq!((c.node, c.state.clone()), (Abc::B, vec!["a"]));
        let Resumed::Done(exit) = g.resume(c, &mut env, None, pause_when_exhausted) else {
            panic!("expected Done");
        };
        assert_eq!((exit.state, exit.steps), (vec!["a", "b", "c"], 3));
    }

    #[test]
    fn done_wins_over_a_break_on_the_final_step() {
        let mut g = Graph::new(Abc::A, linear);
        let res = g.resume(g.cursor(vec![]), &mut (), None, |_, _| {
            ControlFlow::Break(())
        });
        assert!(matches!(res, Resumed::Paused(Cursor { node: Abc::B, .. })));
        let last = Cursor {
            node: Abc::C,
            state: vec!["a", "b"],
            steps: 2,
        };
        let Resumed::Done(exit) = g.resume(last, &mut (), Some(1), |_, _| ControlFlow::Break(()))
        else {
            panic!("expected Done");
        };
        assert_eq!((exit.last_node, exit.steps), (Abc::C, 3));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn cursor_and_exit_round_trip_through_json() {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId, serde::Serialize, serde::Deserialize,
        )]
        enum Id {
            A,
            B,
        }
        let c = Cursor {
            node: Id::B,
            state: vec!["a".to_string()],
            steps: 1,
        };
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(json, r#"{"node":"B","state":["a"],"steps":1}"#);
        assert_eq!(
            serde_json::from_str::<Cursor<Vec<String>, Id>>(&json).unwrap(),
            c
        );
        // An unknown node name is rejected before it reaches the graph.
        assert!(
            serde_json::from_str::<Cursor<Vec<String>, Id>>(r#"{"node":"Z","state":[],"steps":0}"#)
                .is_err()
        );

        let e = Exit {
            state: 3u32,
            last_node: Id::A,
            outcome: "Done".to_string(),
            steps: 3,
        };
        let back: Exit<u32, Id> =
            serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn validate_reports_nodes_without_a_path_to_end() {
        // A <-> B forever; C ends but nothing reaches it.
        fn node(id: Abc) -> Routed<Trace, (), Abc> {
            match id {
                Abc::A => Routed::new(Tag("a"), |Done::Done| Next::To(Abc::B)),
                Abc::B => Routed::new(Tag("b"), |Done::Done| Next::To(Abc::A)),
                Abc::C => Routed::new(Tag("c"), |Done::Done| Next::End),
            }
        }
        assert_eq!(
            Graph::new(Abc::A, node).describe().validate(),
            vec![
                Problem::Unreachable(Abc::C),
                Problem::NoPathToEnd(Abc::A),
                Problem::NoPathToEnd(Abc::B),
            ]
        );
    }
}
