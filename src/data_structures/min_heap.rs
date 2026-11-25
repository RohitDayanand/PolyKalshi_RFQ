use core::fmt;

use super::{CapacityError, FixedVec};

/// Fixed-capacity binary min-heap.
pub struct MinHeap<T: Copy + Ord, const N: usize> {
    v: FixedVec<T, N>,
}

impl<T: Copy + Ord, const N: usize> MinHeap<T, N> {
    pub const fn new() -> Self {
        Self { v: FixedVec::new() }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.v.len()
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.v.is_empty()
    }

    #[inline]
    pub fn peek(&self) -> Option<&T> {
        self.v.first()
    }

    pub fn push(&mut self, x: T) -> Result<(), CapacityError> {
        self.v.push(x)?;
        let s = self.v.as_mut_slice();
        let mut i = s.len() - 1;
        while i > 0 {
            let p = (i - 1) / 2;
            if s[i] >= s[p] {
                break;
            }
            s.swap(i, p);
            i = p;
        }
        Ok(())
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.v.is_empty() {
            return None;
        }
        let top = self.v.swap_remove(0);
        let s = self.v.as_mut_slice();
        let n = s.len();
        let mut i = 0;
        loop {
            let (l, r) = (2 * i + 1, 2 * i + 2);
            let mut m = i;
            if l < n && s[l] < s[m] {
                m = l;
            }
            if r < n && s[r] < s[m] {
                m = r;
            }
            if m == i {
                break;
            }
            s.swap(i, m);
            i = m;
        }
        Some(top)
    }
}

impl<T: Copy + Ord, const N: usize> Default for MinHeap<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy + Ord + fmt::Debug, const N: usize> fmt::Debug for MinHeap<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MinHeap")
            .field("len", &self.len())
            .field("min", &self.peek())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_heap_sorts() {
        let mut h: MinHeap<u32, 16> = MinHeap::new();
        for x in [5, 1, 9, 3, 7, 2, 8] {
            h.push(x).unwrap();
        }
        let mut out = FixedVec::<u32, 16>::new();
        while let Some(x) = h.pop() {
            out.push(x).unwrap();
        }
        assert_eq!(&*out, &[1, 2, 3, 5, 7, 8, 9]);
    }
}
