/// State capability: the program state has one numeric value that shared
/// nodes read and update.
///
/// Shared nodes are generic over `S: Value` rather than tied to one concrete
/// state type, so each graph can keep extra state of its own (e.g. the
/// doubler's `original`) without the shared nodes knowing about it.
pub trait Value {
    fn value(&self) -> i64;
    fn value_mut(&mut self) -> &mut i64;
}
