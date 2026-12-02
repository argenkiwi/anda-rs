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

extern crate self as anda;

mod describe;

pub use anda_derive::{NodeId, Outcome};
pub use describe::{Description, Direction, Edge, MermaidOptions, NodeInfo, Problem};

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;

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
    To(K),
    /// The program ends; carries the outcome's `Debug` form.
    End(String),
}

/// Type-erased node together with its router.
trait Step<S, E, K> {
    fn step(&mut self, input: S, env: &mut E) -> (S, Flow<K>);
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
    fn step(&mut self, input: S, env: &mut E) -> (S, Flow<K>) {
        let (output, outcome) = self.node.run(input, env);
        let flow = match (self.router)(outcome) {
            Next::To(next) => Flow::To(next),
            // Only format the outcome when the program ends.
            Next::End => Flow::End(format!("{outcome:?}")),
        };
        (output, flow)
    }

    fn edges(&self) -> Vec<Edge<K>> {
        N::Outcome::ALL
            .iter()
            .map(|&o| Edge {
                outcome: format!("{o:?}"),
                to: (self.router)(o),
            })
            .collect()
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
#[derive(Debug)]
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
        let factory = self.factory;
        let mut current = self.entry;
        let mut state = input;
        let mut steps = 0;
        loop {
            let node = self
                .nodes
                .entry(current)
                .or_insert_with(|| factory(current));
            let (output, flow) = node.0.step(state, env);
            steps += 1;
            match flow {
                Flow::To(next) => {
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
        let out = Graph::new(Abc::A, node).describe().to_mermaid_with(&MermaidOptions {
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
