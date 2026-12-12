//! The SQL editor: reading what was typed (`script`) and running it on a connection of its own (`session`).

mod completion;
mod editable;
mod lex;
mod script;
mod session;

pub use completion::{Completion, CompletionTable, completion};
pub use editable::Editable;
pub use script::{Effect, Risk, Statement, redact, split};
pub use session::{
    CellChange, Changed, DEFAULT_ROWS, EditorSession, Explanation, Limits, MAX_ROWS, MAX_SCRIPT, Report, ResultColumn,
    StatementResult, TransactionState,
};
