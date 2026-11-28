//! # anda
//!
//! Programs as graphs.
//!
//! - A [`Node`] is an atomic unit of domain logic: it takes an input and
//!   returns an output plus an *outcome*.
//! - Each node type declares its own outcome enum (e.g. `Done`, `Error`,
//!   `Cancel`), so a node can have one or more outcomes.
//! - A [`GraphBuilder`] declaratively binds `(node, outcome) -> node`.
//!   Bindings are directional.
//! - A program ends as soon as a node produces an outcome that isn't bound to
//!   any other node.
//!
//! All nodes in a graph share one state type `S`: each node receives the
//! current state as its input and returns the (possibly updated) state as its
//! output.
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
//! use anda::{GraphBuilder, Node};
//!
//! struct Inc;
//! #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
//! let mut g = GraphBuilder::new();
//! let inc = g.add("inc", Inc);
//! g.on(inc, IncOutcome::Again, inc) // IncOutcome::Done is unbound -> program ends
//!  .entry(inc);
//!
//! let exit = g.build().unwrap().run(0, &mut ());
//! assert_eq!(exit.state, 3);
//! assert_eq!(exit.outcome, "Done");
//! ```

use std::any::Any;
use std::collections::HashMap;
use std::fmt::{self, Debug};
use std::hash::Hash;
use std::marker::PhantomData;

/// An atomic unit of domain logic.
///
/// A node takes the program state as input and returns the (possibly
/// updated) state together with one of its outcomes. The graph uses the
/// outcome to decide which node runs next.
///
/// `E` is the environment through which the node performs side effects; see
/// the [crate docs](crate#reuse-and-side-effects).
pub trait Node<S, E = ()> {
    /// The outcomes this node can produce, usually a field-less enum.
    type Outcome: Copy + Eq + Hash + Debug + 'static;

    fn run(&mut self, input: S, env: &mut E) -> (S, Self::Outcome);
}

/// Untyped identifier of a node inside one graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(usize);

/// Typed handle to a node added to a [`GraphBuilder`].
///
/// The type parameter makes sure [`GraphBuilder::on`] only accepts outcomes
/// that belong to this node.
pub struct NodeHandle<N> {
    id: NodeId,
    _node: PhantomData<fn() -> N>,
}

impl<N> NodeHandle<N> {
    pub fn id(&self) -> NodeId {
        self.id
    }
}

impl<N> Clone for NodeHandle<N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N> Copy for NodeHandle<N> {}

impl<N> Debug for NodeHandle<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NodeHandle").field(&self.id.0).finish()
    }
}

impl<N> From<NodeHandle<N>> for NodeId {
    fn from(handle: NodeHandle<N>) -> Self {
        handle.id
    }
}

/// Type-erased node together with its outgoing edges.
trait Step<S, E> {
    fn name(&self) -> &'static str;
    /// Runs the node; returns the new state, the next node (if the outcome
    /// is bound) and the outcome's name.
    fn step(&mut self, input: S, env: &mut E) -> (S, Option<NodeId>, String);
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

struct Bound<S, E, N: Node<S, E>> {
    name: &'static str,
    node: N,
    edges: HashMap<N::Outcome, NodeId>,
    _marker: PhantomData<fn(S, &mut E) -> S>,
}

impl<S: 'static, E: 'static, N: Node<S, E> + 'static> Step<S, E> for Bound<S, E, N> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn step(&mut self, input: S, env: &mut E) -> (S, Option<NodeId>, String) {
        let (output, outcome) = self.node.run(input, env);
        let next = self.edges.get(&outcome).copied();
        (output, next, format!("{outcome:?}"))
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Errors detected when building a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// [`GraphBuilder::entry`] was never called.
    NoEntry,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::NoEntry => f.write_str("graph has no entry node"),
        }
    }
}

impl std::error::Error for BuildError {}

/// Declares nodes and the bindings between their outcomes.
pub struct GraphBuilder<S, E = ()> {
    nodes: Vec<Box<dyn Step<S, E>>>,
    entry: Option<NodeId>,
}

impl<S: 'static, E: 'static> Default for GraphBuilder<S, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: 'static, E: 'static> GraphBuilder<S, E> {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            entry: None,
        }
    }

    /// Adds a node and returns a typed handle to it. `name` is used in
    /// [`Exit`] for diagnostics.
    pub fn add<N: Node<S, E> + 'static>(&mut self, name: &'static str, node: N) -> NodeHandle<N> {
        let id = NodeId(self.nodes.len());
        self.nodes.push(Box::new(Bound {
            name,
            node,
            edges: HashMap::new(),
            _marker: PhantomData,
        }));
        NodeHandle {
            id,
            _node: PhantomData,
        }
    }

    /// Binds `outcome` of node `from` to node `to`. Binding the same
    /// `(from, outcome)` again replaces the earlier binding.
    pub fn on<N: Node<S, E> + 'static>(
        &mut self,
        from: NodeHandle<N>,
        outcome: N::Outcome,
        to: impl Into<NodeId>,
    ) -> &mut Self {
        let to = to.into();
        let bound = self.nodes[from.id.0]
            .as_any_mut()
            .downcast_mut::<Bound<S, E, N>>()
            .expect("NodeHandle does not belong to this GraphBuilder");
        bound.edges.insert(outcome, to);
        self
    }

    /// Sets the node the program starts from.
    pub fn entry(&mut self, node: impl Into<NodeId>) -> &mut Self {
        self.entry = Some(node.into());
        self
    }

    pub fn build(self) -> Result<Graph<S, E>, BuildError> {
        let entry = self.entry.ok_or(BuildError::NoEntry)?;
        Ok(Graph {
            nodes: self.nodes,
            entry,
        })
    }
}

/// How a program ended.
#[derive(Debug)]
pub struct Exit<S> {
    /// Output of the last node that ran.
    pub state: S,
    /// Name of the last node that ran.
    pub last_node: &'static str,
    /// The unbound outcome that ended the program (its `Debug` form).
    pub outcome: String,
    /// How many node executions happened.
    pub steps: usize,
}

/// A built, runnable program.
pub struct Graph<S, E = ()> {
    nodes: Vec<Box<dyn Step<S, E>>>,
    entry: NodeId,
}

impl<S, E> Graph<S, E> {
    /// Runs from the entry node until a node produces an unbound outcome.
    /// Every node performs its side effects through `env`.
    pub fn run(&mut self, input: S, env: &mut E) -> Exit<S> {
        let mut current = self.entry;
        let mut state = input;
        let mut steps = 0;
        loop {
            let node = &mut self.nodes[current.0];
            let (output, next, outcome) = node.step(state, env);
            steps += 1;
            match next {
                Some(next) => {
                    state = output;
                    current = next;
                }
                None => {
                    return Exit {
                        state: output,
                        last_node: node.name(),
                        outcome,
                        steps,
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Done {
        Done,
    }

    /// Appends its tag to the trace.
    struct Tag(&'static str);
    impl<E> Node<Vec<&'static str>, E> for Tag {
        type Outcome = Done;
        fn run(&mut self, mut trace: Vec<&'static str>, _: &mut E) -> (Vec<&'static str>, Done) {
            trace.push(self.0);
            (trace, Done::Done)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Parity {
        Even,
        Odd,
    }

    struct CheckParity;
    impl Node<Vec<&'static str>> for CheckParity {
        type Outcome = Parity;
        fn run(&mut self, trace: Vec<&'static str>, _: &mut ()) -> (Vec<&'static str>, Parity) {
            let p = if trace.len().is_multiple_of(2) {
                Parity::Even
            } else {
                Parity::Odd
            };
            (trace, p)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    impl Node<(), Vec<&'static str>> for Log {
        type Outcome = Done;
        fn run(&mut self, _: (), log: &mut Vec<&'static str>) -> ((), Done) {
            log.push(self.0);
            ((), Done::Done)
        }
    }

    #[test]
    fn linear_graph_ends_on_unbound_outcome() {
        let mut g = GraphBuilder::<_, ()>::new();
        let a = g.add("a", Tag("a"));
        let b = g.add("b", Tag("b"));
        let c = g.add("c", Tag("c"));
        g.on(a, Done::Done, b).on(b, Done::Done, c).entry(a);
        let exit = g.build().unwrap().run(vec![], &mut ());
        assert_eq!(exit.state, vec!["a", "b", "c"]);
        assert_eq!(exit.last_node, "c");
        assert_eq!(exit.outcome, "Done");
        assert_eq!(exit.steps, 3);
    }

    #[test]
    fn self_loop_runs_until_unbound() {
        let mut g = GraphBuilder::new();
        let n = g.add("count", CountTo(1000));
        g.on(n, Loop::Again, n).entry(n);
        let exit = g.build().unwrap().run(0, &mut ());
        assert_eq!(exit.state, 1000);
        assert_eq!(exit.steps, 1000);
        assert_eq!(exit.outcome, "Finished");
    }

    #[test]
    fn branching_follows_outcome() {
        let build = || {
            let mut g = GraphBuilder::new();
            let check = g.add("check", CheckParity);
            let even = g.add("even", Tag("even"));
            let odd = g.add("odd", Tag("odd"));
            g.on(check, Parity::Even, even)
                .on(check, Parity::Odd, odd)
                .entry(check);
            g.build().unwrap()
        };
        assert_eq!(build().run(vec![], &mut ()).state, vec!["even"]);
        assert_eq!(build().run(vec!["x"], &mut ()).state, vec!["x", "odd"]);
    }

    #[test]
    fn missing_entry_is_an_error() {
        let mut g = GraphBuilder::<u32>::new();
        g.add("count", CountTo(1));
        assert_eq!(g.build().err(), Some(BuildError::NoEntry));
    }

    #[test]
    fn rebinding_replaces_previous_edge() {
        let mut g = GraphBuilder::<_, ()>::new();
        let a = g.add("a", Tag("a"));
        let b = g.add("b", Tag("b"));
        let c = g.add("c", Tag("c"));
        g.on(a, Done::Done, b).on(a, Done::Done, c).entry(a);
        let exit = g.build().unwrap().run(vec![], &mut ());
        assert_eq!(exit.state, vec!["a", "c"]);
    }

    #[test]
    fn entry_with_unbound_outcome_runs_once() {
        let mut g = GraphBuilder::<_, ()>::new();
        let a = g.add("a", Tag("a"));
        g.entry(a);
        let exit = g.build().unwrap().run(vec![], &mut ());
        assert_eq!(exit.state, vec!["a"]);
        assert_eq!(exit.last_node, "a");
        assert_eq!(exit.steps, 1);
    }

    #[test]
    fn environment_is_shared_across_nodes() {
        let mut g = GraphBuilder::new();
        let a = g.add("a", Log("a"));
        let b = g.add("b", Log("b"));
        g.on(a, Done::Done, b).entry(a);
        let mut log = Vec::new();
        g.build().unwrap().run((), &mut log);
        assert_eq!(log, vec!["a", "b"]);
    }
}
