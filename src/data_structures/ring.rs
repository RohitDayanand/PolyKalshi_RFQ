use core::fmt;
use core::mem::MaybeUninit;

/// Single-threaded FIFO ring buffer, capacity `N`.
///
/// This is the in-process stand-in for the real ingress queues. In production the
/// producers (network/feed threads) live elsewhere, so this becomes an SPSC lock-free
/// ring with the core thread as the sole consumer; `push`/`pop` keep the same shape.
pub struct Ring<T: Copy, const N: usize> {
    buf: [MaybeUninit<T>; N],
    head: usize,
    len: usize,
}

impl<T: Copy, const N: usize> Ring<T, N> {
    pub const fn new() -> Self {
        Self {
            buf: [const { MaybeUninit::uninit() }; N],
            head: 0,
            len: 0,
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the value back on overflow so the producer can apply backpressure.
    #[inline]
    pub fn push(&mut self, v: T) -> Result<(), T> {
        if self.len == N {
            return Err(v);
        }
        let tail = (self.head + self.len) % N;
        self.buf[tail].write(v);
        self.len += 1;
        Ok(())
    }

    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        // SAFETY: slot `head` is within the initialised window.
        let v = unsafe { self.buf[self.head].assume_init() };
        self.head = (self.head + 1) % N;
        self.len -= 1;
        Some(v)
    }
}

impl<T: Copy, const N: usize> Default for Ring<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Copy, const N: usize> fmt::Debug for Ring<T, N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ring")
            .field("len", &self.len)
            .field("capacity", &N)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_wraps_fifo() {
        let mut r: Ring<u32, 3> = Ring::new();
        for i in 0..3 {
            r.push(i).unwrap();
        }
        assert_eq!(r.push(9), Err(9));
        assert_eq!(r.pop(), Some(0));
        r.push(3).unwrap();
        assert_eq!(
            [r.pop(), r.pop(), r.pop(), r.pop()],
            [Some(1), Some(2), Some(3), None]
        );
    }
}
