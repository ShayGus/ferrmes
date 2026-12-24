//! Some rules answer only for the arguments that a gateway usually has, for example for JSON that serde can hold. The
//! store runs the function of this package when such a rule has no answer.
//!
//! `test-kit/port.py` writes them from the list `test-kit/lists/spare.txt`:
//!
//! ```text
//! test-kit/venv/bin/python test-kit/port.py crates/spare/src/code --behind test-kit/lists/spare.txt
//! ```

mod code;

pub use code::NAMES;
