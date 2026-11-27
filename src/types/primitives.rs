//! Primitive domain newtypes. All are `Copy`, `#[repr(transparent)]`, and zero-cost.

use core::fmt;

macro_rules! newtype {
    ($(#[$m:meta])* $name:ident($inner:ty)) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(transparent)]
        pub struct $name(pub $inner);

        impl $name {
            #[inline]
            pub const fn get(self) -> $inner {
                self.0
            }
        }

        impl From<$inner> for $name {
            #[inline]
            fn from(v: $inner) -> Self {
                Self(v)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self.0)
            }
        }
    };
}

newtype!(
    /// Price in integer ticks. Never a float on the hot path.
    Px(i64)
);
newtype!(
    /// Quantity in integer lots. Signed so it can also hold net positions.
    Qty(i64)
);
newtype!(
    /// Dense instrument index; doubles as an index into fixed state arrays.
    InstrumentId(u32)
);
newtype!(
    /// Venue/client-assigned id of an incoming request for quote.
    RfqId(u64)
);
newtype!(
    /// Engine-assigned id of a quote we sent.
    QuoteId(u64)
);
newtype!(
    /// Counterparty requesting quotes.
    ClientId(u32)
);
newtype!(
    /// Monotonic timestamp in nanoseconds.
    Nanos(u64)
);

impl InstrumentId {
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl Nanos {
    #[inline]
    pub const fn saturating_add(self, d: Nanos) -> Nanos {
        Nanos(self.0.saturating_add(d.0))
    }
}

impl Qty {
    #[inline]
    pub const fn abs(self) -> Qty {
        Qty(self.0.abs())
    }
}

/// Trade direction, **always from our (the dealer's) perspective**.
/// `Buy` means we end up longer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    #[inline]
    pub const fn sign(self) -> i64 {
        match self {
            Side::Buy => 1,
            Side::Sell => -1,
        }
    }

    /// Signed quantity: `+qty` for Buy, `-qty` for Sell.
    #[inline]
    pub const fn signed(self, q: Qty) -> Qty {
        Qty(q.0 * self.sign())
    }
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Side::Buy => "BUY",
            Side::Sell => "SELL",
        })
    }
}
