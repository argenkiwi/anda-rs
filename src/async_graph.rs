//! Async nodes and graphs, behind the `async` feature. See the
//! [crate docs](crate#async) and [`AsyncGraph`].

use std::collections::HashMap;
use std::future::Future;
use std::hash::Hash;
use std::marker::PhantomData;
use std::ops::ControlFlow;
use std::pin::Pin;

use crate::{
    Cursor, Description, Edge, Exit, Flow, Next, Node, NodeId, NodeInfo, Outcome, Resumed,
    StepResult, edges_of, route, step_result,
};

/// An atomic unit of domain logic that can await, e.g. I/O through its
/// environment. The async counterpart of [`Node`].
///
/// The future `run` returns is not required to be `Send`: a run is strictly
/// sequential and holds `&mut E` across awaits, and async hosts such as
/// workers-rs are single-threaded. See [`AsyncGraph`] for running on tokio.
/// (An `async fn` in a public trait can't gain a `Send` bound later without a
/// breaking change, so a `Send` variant would be separate types.)
#[allow(async_fn_in_trait)] // deliberately !Send, see above
pub trait AsyncNode<S, E = ()> {
    /// The outcomes this node can produce, usually a field-less enum.
    type Outcome: Outcome;

    async fn run(&mut self, input: S, env: &mut E) -> (S, Self::Outcome);
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Type-erased node together with its router. `async fn` isn't
/// dyn-compatible, so `step` boxes its future (one allocation per step).
trait AsyncStep<S, E, K> {
    /// Runs the node and routes its outcome. `name_outcome` asks for the
    /// outcome's `Debug` form even when the program doesn't end.
    fn step<'a>(
        &'a mut self,
        input: S,
        env: &'a mut E,
        name_outcome: bool,
    ) -> BoxFuture<'a, (S, Flow<K>)>;
    fn edges(&self) -> Vec<Edge<K>>;
}

/// An [`AsyncNode`] with its router.
struct AsyncBound<S, E, K, N, R> {
    node: N,
    router: R,
    _marker: PhantomData<fn(S, &mut E) -> K>,
}

impl<S: 'static, E: 'static, K: 'static, N, R> AsyncStep<S, E, K> for AsyncBound<S, E, K, N, R>
where
    N: AsyncNode<S, E>,
    R: Fn(N::Outcome) -> Next<K>,
{
    fn step<'a>(
        &'a mut self,
        input: S,
        env: &'a mut E,
        name_outcome: bool,
    ) -> BoxFuture<'a, (S, Flow<K>)> {
        Box::pin(async move {
            let (output, outcome) = self.node.run(input, env).await;
            (output, route(&self.router, outcome, name_outcome))
        })
    }

    fn edges(&self) -> Vec<Edge<K>> {
        edges_of(&self.router)
    }
}

/// A sync [`Node`] with its router, run inside an async graph.
struct SyncBound<S, E, K, N, R> {
    node: N,
    router: R,
    _marker: PhantomData<fn(S, &mut E) -> K>,
}

impl<S: 'static, E: 'static, K: 'static, N, R> AsyncStep<S, E, K> for SyncBound<S, E, K, N, R>
where
    N: Node<S, E>,
    R: Fn(N::Outcome) -> Next<K>,
{
    fn step<'a>(
        &'a mut self,
        input: S,
        env: &'a mut E,
        name_outcome: bool,
    ) -> BoxFuture<'a, (S, Flow<K>)> {
        // Run on first poll, not now, like an async node.
        Box::pin(async move {
            let (output, outcome) = self.node.run(input, env);
            (output, route(&self.router, outcome, name_outcome))
        })
    }

    fn edges(&self) -> Vec<Edge<K>> {
        edges_of(&self.router)
    }
}

/// A node bundled with its router, as returned by an [`AsyncGraph`]'s node
/// factory.
pub struct AsyncRouted<S, E, K>(Box<dyn AsyncStep<S, E, K>>);

impl<S: 'static, E: 'static, K: 'static> AsyncRouted<S, E, K> {
    /// Pairs the async `node` with `router`, which must handle every outcome
    /// of the node. Write the router as a `match` so the compiler checks that.
    pub fn new<N, R>(node: N, router: R) -> Self
    where
        N: AsyncNode<S, E> + 'static,
        R: Fn(N::Outcome) -> Next<K> + 'static,
    {
        Self(Box::new(AsyncBound {
            node,
            router,
            _marker: PhantomData,
        }))
    }

    /// Pairs a sync [`Node`] with `router`, so existing nodes can join an
    /// async graph. The node runs when the step's future is first polled.
    pub fn sync<N, R>(node: N, router: R) -> Self
    where
        N: Node<S, E> + 'static,
        R: Fn(N::Outcome) -> Next<K> + 'static,
    {
        Self(Box::new(SyncBound {
            node,
            router,
            _marker: PhantomData,
        }))
    }
}

/// [`AsyncGraph::resume`] stopped because `on_step` failed, e.g. a
/// checkpoint couldn't be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interrupted<S, K, X> {
    /// The step that ran but wasn't saved. Its node won't run again unless
    /// you resume from an older cursor, so no in-memory progress is lost.
    pub result: StepResult<S, K>,
    /// The error `on_step` returned.
    pub error: X,
}

/// A runnable program whose nodes can await. The async counterpart of
/// [`Graph`](crate::Graph), with the same lazy node cache, [`Cursor`],
/// [`StepResult`], [`Resumed`] and [`Exit`].
///
/// - Its futures are not `Send`, so on tokio run them on a current-thread
///   runtime (`#[tokio::main(flavor = "current_thread")]`) or inside a
///   `LocalSet`, not with `tokio::spawn`. On wasm hosts such as workers-rs
///   they run as they are.
/// - Each node runs *at least* once, as with the sync graph: checkpoints
///   happen only between completed nodes.
/// - Dropping a `run`, `step` or `resume` future before it completes (a
///   timeout, a cancelled request) is exactly a crash mid-node: resume from
///   the last saved cursor and the interrupted node runs again. There is no
///   other cancellation mechanism.
pub struct AsyncGraph<S, E, K> {
    entry: K,
    factory: fn(K) -> AsyncRouted<S, E, K>,
    /// Nodes instantiated so far.
    nodes: HashMap<K, AsyncRouted<S, E, K>>,
}

impl<S, E, K: Copy + Eq + Hash> AsyncGraph<S, E, K> {
    /// Creates a graph that starts at `entry`. `factory` builds the node with
    /// a given name, on first use.
    pub fn new(entry: K, factory: fn(K) -> AsyncRouted<S, E, K>) -> Self {
        Self {
            entry,
            factory,
            nodes: HashMap::new(),
        }
    }

    /// Runs from the entry node until a router returns [`Next::End`].
    /// Every node performs its side effects through `env`.
    pub async fn run(&mut self, input: S, env: &mut E) -> Exit<S, K> {
        let mut current = self.entry;
        let mut state = input;
        let mut steps = 0;
        loop {
            let (output, flow) = self.advance(current, state, env, false).await;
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
    /// next. The node is built on first use, as in [`run`](AsyncGraph::run).
    pub async fn step(&mut self, cursor: Cursor<S, K>, env: &mut E) -> StepResult<S, K> {
        let Cursor { node, state, steps } = cursor;
        let (output, flow) = self.advance(node, state, env, true).await;
        step_result(node, steps + 1, output, flow)
    }

    /// Steps from `start` until the program ends or pauses, awaiting
    /// `on_step` after every node.
    ///
    /// As with [`Graph::resume`](crate::Graph::resume), it returns
    /// [`Resumed::Paused`] with the cursor of the next node to run when this
    /// call has run `max_steps` nodes (`None` means no limit) or `on_step`
    /// returns `Ok(ControlFlow::Break(()))`, and [`Resumed::Done`] when a node
    /// ends the program, whatever `Ok` value `on_step` returns.
    ///
    /// `on_step` receives each result and the environment before the next
    /// node starts: await the checkpoint write there. If it returns `Err`,
    /// `resume` stops and returns [`Interrupted`] with that step's result
    /// (even when the program just ended, since that wasn't saved either) and
    /// the error.
    pub async fn resume<F, X>(
        &mut self,
        start: Cursor<S, K>,
        env: &mut E,
        max_steps: Option<usize>,
        mut on_step: F,
    ) -> Result<Resumed<S, K>, Interrupted<S, K, X>>
    where
        F: AsyncFnMut(&StepResult<S, K>, &mut E) -> Result<ControlFlow<()>, X>,
    {
        let mut cursor = start;
        let mut executed = 0;
        loop {
            if max_steps.is_some_and(|max| executed >= max) {
                return Ok(Resumed::Paused(cursor));
            }
            let res = self.step(cursor, env).await;
            executed += 1;
            let flow = match on_step(&res, env).await {
                Ok(flow) => flow,
                Err(error) => return Err(Interrupted { result: res, error }),
            };
            match res {
                StepResult::Done(exit) => return Ok(Resumed::Done(exit)),
                StepResult::Next { cursor: next, .. } => cursor = next,
            }
            if flow.is_break() {
                return Ok(Resumed::Paused(cursor));
            }
        }
    }

    /// Runs node `id`, building it first if needed.
    async fn advance(&mut self, id: K, state: S, env: &mut E, name_outcome: bool) -> (S, Flow<K>) {
        let factory = self.factory;
        let node = self.nodes.entry(id).or_insert_with(|| factory(id));
        node.0.step(state, env, name_outcome).await
    }
}

impl<S: 'static, E: 'static, K: NodeId> AsyncGraph<S, E, K> {
    /// Describes the graph's structure, exactly like
    /// [`Graph::describe`](crate::Graph::describe): builds every node on
    /// throwaway instances but runs none, and calls each router once per
    /// outcome.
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
    use crate::Graph;
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Poll, Waker};

    /// Polls `f` to completion with a no-op waker, returning its output and
    /// how many polls it took. No executor needed.
    fn block_on_counting<F: Future>(f: F) -> (F::Output, usize) {
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        let mut polls = 0;
        loop {
            polls += 1;
            if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return (v, polls);
            }
        }
    }

    fn block_on<F: Future>(f: F) -> F::Output {
        block_on_counting(f).0
    }

    /// Returns `Pending` once, then `Ready`.
    struct YieldOnce(bool);
    impl Future for YieldOnce {
        type Output = ();
        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
            if self.0 {
                Poll::Ready(())
            } else {
                self.0 = true;
                cx.waker().wake_by_ref();
                Poll::Pending
            }
        }
    }

    fn yield_now() -> YieldOnce {
        YieldOnce(false)
    }

    async fn go<S, K, E>(_: &StepResult<S, K>, _: &mut E) -> Result<ControlFlow<()>, Infallible> {
        Ok(ControlFlow::Continue(()))
    }

    type Trace = Vec<&'static str>;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Outcome)]
    enum Done {
        Done,
    }

    /// Yields once, then appends its tag to the trace.
    struct Tag(&'static str);
    impl<E> AsyncNode<Trace, E> for Tag {
        type Outcome = Done;
        async fn run(&mut self, mut trace: Trace, _: &mut E) -> (Trace, Done) {
            yield_now().await;
            trace.push(self.0);
            (trace, Done::Done)
        }
    }

    /// The sync equivalent of [`Tag`].
    struct SyncTag(&'static str);
    impl<E> Node<Trace, E> for SyncTag {
        type Outcome = Done;
        fn run(&mut self, mut trace: Trace, _: &mut E) -> (Trace, Done) {
            trace.push(self.0);
            (trace, Done::Done)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
    enum Abc {
        A,
        B,
        C,
    }

    fn linear(id: Abc) -> AsyncRouted<Trace, (), Abc> {
        match id {
            Abc::A => AsyncRouted::new(Tag("a"), |Done::Done| Next::To(Abc::B)),
            Abc::B => AsyncRouted::new(Tag("b"), |Done::Done| Next::To(Abc::C)),
            Abc::C => AsyncRouted::new(Tag("c"), |Done::Done| Next::End),
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Outcome)]
    enum Loop {
        Again,
        Finished,
    }

    struct CountTo(u32);
    impl AsyncNode<u32> for CountTo {
        type Outcome = Loop;
        async fn run(&mut self, n: u32, _: &mut ()) -> (u32, Loop) {
            yield_now().await;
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

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, NodeId)]
    enum Solo {
        Count,
    }

    fn count_to_10(_: Solo) -> AsyncRouted<u32, (), Solo> {
        AsyncRouted::new(CountTo(10), |o| match o {
            Loop::Again => Next::To(Solo::Count),
            Loop::Finished => Next::End,
        })
    }

    #[test]
    fn linear_graph_ends_on_end() {
        let exit = block_on(AsyncGraph::new(Abc::A, linear).run(vec![], &mut ()));
        assert_eq!(exit.state, vec!["a", "b", "c"]);
        assert_eq!(exit.last_node, Abc::C);
        assert_eq!(exit.outcome, "Done");
        assert_eq!(exit.steps, 3);
    }

    #[test]
    fn pending_nodes_are_polled_again_until_ready() {
        let (exit, polls) =
            block_on_counting(AsyncGraph::new(Solo::Count, count_to_10).run(0, &mut ()));
        assert_eq!((exit.state, exit.steps), (10, 10));
        // Each of the 10 nodes was Pending once.
        assert_eq!(polls, 11);
    }

    #[test]
    fn sync_nodes_join_through_the_adapter() {
        fn node(id: Abc) -> AsyncRouted<Trace, (), Abc> {
            match id {
                Abc::B => AsyncRouted::sync(SyncTag("b"), |Done::Done| Next::To(Abc::C)),
                _ => linear(id),
            }
        }
        let exit = block_on(AsyncGraph::new(Abc::A, node).run(vec![], &mut ()));
        assert_eq!(
            exit,
            block_on(AsyncGraph::new(Abc::A, linear).run(vec![], &mut ()))
        );
    }

    #[test]
    fn the_sync_adapter_runs_its_node_only_when_polled() {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        struct Counted;
        impl Node<Trace> for Counted {
            type Outcome = Done;
            fn run(&mut self, t: Trace, _: &mut ()) -> (Trace, Done) {
                RUNS.fetch_add(1, Ordering::SeqCst);
                (t, Done::Done)
            }
        }
        fn node(_: Abc) -> AsyncRouted<Trace, (), Abc> {
            AsyncRouted::sync(Counted, |Done::Done| Next::End)
        }
        let mut g = AsyncGraph::new(Abc::A, node);
        drop(g.step(g.cursor(vec![]), &mut ()));
        assert_eq!(RUNS.load(Ordering::SeqCst), 0);
        block_on(g.step(g.cursor(vec![]), &mut ()));
        assert_eq!(RUNS.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn matches_the_sync_graph() {
        fn sync_node(id: Abc) -> crate::Routed<Trace, (), Abc> {
            match id {
                Abc::A => crate::Routed::new(SyncTag("a"), |Done::Done| Next::To(Abc::B)),
                Abc::B => crate::Routed::new(SyncTag("b"), |Done::Done| Next::To(Abc::C)),
                Abc::C => crate::Routed::new(SyncTag("c"), |Done::Done| Next::End),
            }
        }
        let mut g = AsyncGraph::new(Abc::A, linear);
        let mut s = Graph::new(Abc::A, sync_node);
        assert_eq!(block_on(g.run(vec![], &mut ())), s.run(vec![], &mut ()));
        let (ca, cs) = (g.cursor(vec![]), s.cursor(vec![]));
        assert_eq!(block_on(g.step(ca, &mut ())), s.step(cs, &mut ()));
        assert_eq!(g.describe(), s.describe());
    }

    #[test]
    fn nodes_are_instantiated_lazily_and_once() {
        static BUILT: AtomicUsize = AtomicUsize::new(0);
        fn node(id: Abc) -> AsyncRouted<Trace, (), Abc> {
            BUILT.fetch_add(1, Ordering::SeqCst);
            match id {
                Abc::A => AsyncRouted::new(Tag("a"), |Done::Done| Next::End),
                _ => linear(id),
            }
        }
        let mut g = AsyncGraph::new(Abc::A, node);
        block_on(g.run(vec![], &mut ()));
        block_on(g.run(vec![], &mut ()));
        assert_eq!(BUILT.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn describe_lists_edges_per_outcome() {
        let d = AsyncGraph::new(Abc::A, linear).describe();
        assert_eq!(d.entry, Abc::A);
        assert_eq!(
            d.nodes[2],
            NodeInfo {
                id: Abc::C,
                edges: vec![Edge {
                    outcome: "Done".into(),
                    to: Next::End
                }]
            }
        );
        assert_eq!(d.validate(), vec![]);
    }

    #[test]
    fn cursor_and_step_advance_one_node_at_a_time() {
        let mut g = AsyncGraph::new(Abc::A, linear);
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
        } = block_on(g.step(c0, &mut ()))
        else {
            panic!("expected Next");
        };
        assert_eq!((last_node, outcome.as_str()), (Abc::A, "Done"));
        assert_eq!(
            (c1.node, c1.steps, c1.state.clone()),
            (Abc::B, 1, vec!["a"])
        );
        let StepResult::Next { cursor: c2, .. } = block_on(g.step(c1, &mut ())) else {
            panic!("expected Next");
        };
        let StepResult::Done(exit) = block_on(g.step(c2, &mut ())) else {
            panic!("expected Done");
        };
        assert_eq!(
            exit,
            block_on(AsyncGraph::new(Abc::A, linear).run(vec![], &mut ()))
        );
    }

    #[test]
    fn resume_on_a_new_graph_matches_an_uninterrupted_run() {
        let expected = block_on(AsyncGraph::new(Solo::Count, count_to_10).run(0, &mut ()));

        let mut g = AsyncGraph::new(Solo::Count, count_to_10);
        let start = g.cursor(0);
        let Ok(Resumed::Paused(saved)) = block_on(g.resume(start, &mut (), Some(4), go)) else {
            panic!("expected a pause");
        };
        assert_eq!((saved.state, saved.steps), (4, 4));
        drop(g);

        let res =
            block_on(AsyncGraph::new(Solo::Count, count_to_10).resume(saved, &mut (), None, go));
        assert_eq!(res, Ok(Resumed::Done(expected)));
    }

    #[test]
    fn zero_max_steps_pauses_without_building_any_node() {
        static BUILT: AtomicUsize = AtomicUsize::new(0);
        fn node(id: Abc) -> AsyncRouted<Trace, (), Abc> {
            BUILT.fetch_add(1, Ordering::SeqCst);
            linear(id)
        }
        let mut g = AsyncGraph::new(Abc::A, node);
        let start = g.cursor(vec!["x"]);
        assert_eq!(
            block_on(g.resume(start.clone(), &mut (), Some(0), go)),
            Ok(Resumed::Paused(start))
        );
        assert_eq!(BUILT.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn on_step_break_pauses_after_the_checkpoint() {
        let mut g = AsyncGraph::new(Abc::A, linear);
        let mut seen = vec![];
        let start = g.cursor(vec![]);
        let res = block_on(g.resume(
            start,
            &mut (),
            None,
            async |r: &StepResult<Trace, Abc>, _: &mut ()| {
                let StepResult::Next { last_node, .. } = r else {
                    return Ok::<_, Infallible>(ControlFlow::Continue(()));
                };
                seen.push(*last_node);
                Ok(if *last_node == Abc::B {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                })
            },
        ));
        assert_eq!(seen, vec![Abc::A, Abc::B]);
        assert_eq!(
            res,
            Ok(Resumed::Paused(Cursor {
                node: Abc::C,
                state: vec!["a", "b"],
                steps: 2
            }))
        );
    }

    #[test]
    fn a_node_can_request_a_pause_through_env() {
        #[derive(Default)]
        struct Budget {
            exhausted: bool,
        }
        struct Spend(&'static str);
        impl AsyncNode<Trace, Budget> for Spend {
            type Outcome = Done;
            async fn run(&mut self, mut t: Trace, env: &mut Budget) -> (Trace, Done) {
                yield_now().await;
                t.push(self.0);
                env.exhausted = self.0 == "a";
                (t, Done::Done)
            }
        }
        fn node(id: Abc) -> AsyncRouted<Trace, Budget, Abc> {
            match id {
                Abc::A => AsyncRouted::new(Spend("a"), |Done::Done| Next::To(Abc::B)),
                Abc::B => AsyncRouted::new(Spend("b"), |Done::Done| Next::To(Abc::C)),
                Abc::C => AsyncRouted::new(Spend("c"), |Done::Done| Next::End),
            }
        }
        async fn pause_when_exhausted(
            _: &StepResult<Trace, Abc>,
            env: &mut Budget,
        ) -> Result<ControlFlow<()>, Infallible> {
            Ok(if env.exhausted {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            })
        }
        let mut env = Budget::default();
        let mut g = AsyncGraph::new(Abc::A, node);
        let start = g.cursor(vec![]);
        let Ok(Resumed::Paused(c)) =
            block_on(g.resume(start, &mut env, None, pause_when_exhausted))
        else {
            panic!("expected a pause");
        };
        assert_eq!((c.node, c.state.clone()), (Abc::B, vec!["a"]));
        let Ok(Resumed::Done(exit)) = block_on(g.resume(c, &mut env, None, pause_when_exhausted))
        else {
            panic!("expected Done");
        };
        assert_eq!((exit.state, exit.steps), (vec!["a", "b", "c"], 3));
    }

    #[test]
    fn done_wins_over_a_break_on_the_final_step() {
        let mut g = AsyncGraph::new(Abc::A, linear);
        async fn stop(
            _: &StepResult<Trace, Abc>,
            _: &mut (),
        ) -> Result<ControlFlow<()>, Infallible> {
            Ok(ControlFlow::Break(()))
        }
        let start = g.cursor(vec![]);
        let res = block_on(g.resume(start, &mut (), None, stop));
        assert!(matches!(
            res,
            Ok(Resumed::Paused(Cursor { node: Abc::B, .. }))
        ));
        let last = Cursor {
            node: Abc::C,
            state: vec!["a", "b"],
            steps: 2,
        };
        let Ok(Resumed::Done(exit)) = block_on(g.resume(last, &mut (), Some(1), stop)) else {
            panic!("expected Done");
        };
        assert_eq!((exit.last_node, exit.steps), (Abc::C, 3));
    }

    #[test]
    fn a_failing_on_step_hands_back_the_unsaved_step() {
        /// A checkpoint store that fails once its quota is used up.
        struct Store {
            saved: Vec<Cursor<Trace, Abc>>,
            quota: usize,
        }
        impl Store {
            async fn save(
                &mut self,
                r: &StepResult<Trace, Abc>,
            ) -> Result<ControlFlow<()>, &'static str> {
                yield_now().await; // e.g. a storage write
                if self.saved.len() == self.quota {
                    return Err("quota exceeded");
                }
                if let StepResult::Next { cursor, .. } = r {
                    self.saved.push(cursor.clone());
                }
                Ok(ControlFlow::Continue(()))
            }
        }

        let mut store = Store {
            saved: vec![],
            quota: 1,
        };
        let mut g = AsyncGraph::new(Abc::A, linear);
        let start = g.cursor(vec![]);
        let Err(Interrupted { result, error }) =
            block_on(g.resume(start, &mut (), None, async |r: &_, _: &mut ()| {
                store.save(r).await
            }))
        else {
            panic!("expected an interruption");
        };
        assert_eq!(error, "quota exceeded");
        // A's checkpoint was saved; B ran but its checkpoint wasn't.
        assert_eq!(store.saved.len(), 1);
        let StepResult::Next {
            cursor, last_node, ..
        } = result
        else {
            panic!("expected Next");
        };
        assert_eq!(last_node, Abc::B);
        assert_eq!(
            (cursor.node, cursor.state.clone()),
            (Abc::C, vec!["a", "b"])
        );

        // The end of the program is handed back too when it can't be saved.
        let res = block_on(g.resume(cursor, &mut (), None, async |r: &_, _: &mut ()| {
            store.save(r).await
        }));
        let Err(Interrupted {
            result: StepResult::Done(exit),
            ..
        }) = res
        else {
            panic!("expected an interrupted Done");
        };
        assert_eq!((exit.state, exit.steps), (vec!["a", "b", "c"], 3));
    }

    #[test]
    fn dropping_the_future_mid_node_replays_it_from_the_last_checkpoint() {
        // B never completes the first time it runs: its future is dropped.
        static B_RUNS: AtomicUsize = AtomicUsize::new(0);
        struct Stuck;
        impl AsyncNode<Trace> for Stuck {
            type Outcome = Done;
            async fn run(&mut self, mut t: Trace, _: &mut ()) -> (Trace, Done) {
                if B_RUNS.fetch_add(1, Ordering::SeqCst) == 0 {
                    std::future::pending::<()>().await;
                }
                t.push("b");
                (t, Done::Done)
            }
        }
        fn node(id: Abc) -> AsyncRouted<Trace, (), Abc> {
            match id {
                Abc::B => AsyncRouted::new(Stuck, |Done::Done| Next::To(Abc::C)),
                _ => linear(id),
            }
        }

        let mut store: Option<Cursor<Trace, Abc>> = None;
        {
            let mut g = AsyncGraph::new(Abc::A, node);
            let start = g.cursor(vec![]);
            let mut env = ();
            let fut = g.resume(
                start,
                &mut env,
                None,
                async |r: &StepResult<Trace, Abc>, _: &mut ()| {
                    if let StepResult::Next { cursor, .. } = r {
                        store = Some(cursor.clone());
                    }
                    Ok::<_, Infallible>(ControlFlow::Continue(()))
                },
            );
            let mut fut = std::pin::pin!(fut);
            let mut cx = Context::from_waker(Waker::noop());
            for _ in 0..10 {
                assert!(fut.as_mut().poll(&mut cx).is_pending());
            }
            // The future (and the graph) is dropped mid-B: a timeout, an eviction.
        }
        let saved = store.expect("checkpoint after A");
        assert_eq!((saved.node, saved.steps), (Abc::B, 1));

        let Ok(Resumed::Done(exit)) =
            block_on(AsyncGraph::new(Abc::A, node).resume(saved, &mut (), None, go))
        else {
            panic!("expected Done");
        };
        assert_eq!(exit.state, vec!["a", "b", "c"]);
        assert_eq!(exit.steps, 3);
        assert_eq!(B_RUNS.load(Ordering::SeqCst), 2);
    }
}
