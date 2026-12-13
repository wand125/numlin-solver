mod flow;
pub mod grid;
pub mod solver;
pub mod transform;
pub mod urls;
pub type Problem = grid::Grid<Option<i32>>;

mod independent;
