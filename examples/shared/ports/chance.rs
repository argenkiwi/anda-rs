pub trait Chance {
    /// Returns `true` with the given probability (0.0..=1.0).
    fn roll(&mut self, probability: f64) -> bool;
}
