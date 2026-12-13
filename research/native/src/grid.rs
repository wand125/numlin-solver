use std::ops::{Index, IndexMut};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Grid<T> {
    height: usize,
    width: usize,
    data: Vec<T>,
}

impl<T> Grid<T> {
    #[inline]
    pub fn new(height: usize, width: usize, default_value: T) -> Self
    where
        T: Clone,
    {
        Self {
            height,
            width,
            data: vec![default_value; height * width],
        }
    }

    #[inline]
    pub fn height(&self) -> usize {
        self.height
    }

    #[inline]
    pub fn width(&self) -> usize {
        self.width
    }

    #[inline]
    pub fn data_mut(&mut self) -> &mut [T] {
        &mut self.data
    }

    pub fn flat_index(&self, p: (usize, usize)) -> usize {
        let (row, col) = p;
        debug_assert!(row < self.height && col < self.width, "Index out of bounds");
        row * self.width + col
    }
}

impl<T> Index<(usize, usize)> for Grid<T> {
    type Output = T;

    #[inline]
    fn index(&self, p: (usize, usize)) -> &Self::Output {
        &self.data[self.flat_index(p)]
    }
}

impl<T> IndexMut<(usize, usize)> for Grid<T> {
    #[inline]
    fn index_mut(&mut self, p: (usize, usize)) -> &mut Self::Output {
        let i = self.flat_index(p);
        &mut self.data[i]
    }
}

impl<T> Index<i32> for Grid<T> {
    type Output = T;

    #[inline]
    fn index(&self, idx: i32) -> &Self::Output {
        debug_assert!(
            idx >= 0 && (idx as usize) < self.data.len(),
            "Index out of bounds"
        );
        let idx = idx as usize;
        &self.data[idx]
    }
}

impl<T> IndexMut<i32> for Grid<T> {
    #[inline]
    fn index_mut(&mut self, idx: i32) -> &mut Self::Output {
        debug_assert!(
            idx >= 0 && (idx as usize) < self.data.len(),
            "Index out of bounds"
        );
        let idx = idx as usize;
        &mut self.data[idx]
    }
}
