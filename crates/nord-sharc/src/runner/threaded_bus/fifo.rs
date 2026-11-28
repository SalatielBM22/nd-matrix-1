//! Fixed-capacity frame FIFO in front of every node of the [`ThreadedBus`](super::ThreadedBus):
//! the pre-allocated stand-in of the `VecDeque` of the single-thread bus. Owned by one worker at a
//! time, so it needs no atomics.
use crate::runner::audio_bus::Frame;

/// Circular buffer of frames.
pub struct FrameFifo {
    buf: Vec<Frame>,
    head: usize,
    len: usize,
}

impl FrameFifo {
    /// A FIFO of `cap` frames (at least 1).
    pub fn new(cap: usize) -> Self {
        Self {
            buf: vec![[0.0; 2]; cap.max(1)],
            head: 0,
            len: 0,
        }
    }

    /// Frames waiting.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Appends `frames`; `false` (and nothing appended) when they do not fit.
    pub fn push_slice(&mut self, frames: &[Frame]) -> bool {
        if self.len + frames.len() > self.buf.len() {
            return false;
        }
        for f in frames {
            let at = (self.head + self.len) % self.buf.len();
            self.buf[at] = *f;
            self.len += 1;
        }
        true
    }

    /// The oldest frame.
    pub fn pop(&mut self) -> Option<Frame> {
        if self.len == 0 {
            return None;
        }
        let f = self.buf[self.head];
        self.head = (self.head + 1) % self.buf.len();
        self.len -= 1;
        Some(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_leave_in_the_order_they_came_and_the_buffer_wraps() {
        let mut q = FrameFifo::new(3);
        assert!(q.len() == 0 && q.pop().is_none());
        assert!(q.push_slice(&[[1.0, 1.0], [2.0, 2.0]]));
        assert_eq!(q.pop(), Some([1.0, 1.0]));
        assert!(
            q.push_slice(&[[3.0, 3.0], [4.0, 4.0]]),
            "wraps past the end"
        );
        assert_eq!(q.len(), 3);
        let all: Vec<_> = std::iter::from_fn(|| q.pop()).collect();
        assert_eq!(all, vec![[2.0, 2.0], [3.0, 3.0], [4.0, 4.0]]);
    }

    #[test]
    fn a_push_that_does_not_fit_changes_nothing() {
        let mut q = FrameFifo::new(2);
        assert!(!q.push_slice(&[[0.0; 2]; 3]));
        assert_eq!(q.len(), 0);
        assert!(q.push_slice(&[[5.0; 2]; 2]));
        assert!(!q.push_slice(&[[6.0; 2]]));
        assert_eq!(q.len(), 2);
        assert_eq!(FrameFifo::new(0).buf.len(), 1, "clamped to a usable FIFO");
    }
}
