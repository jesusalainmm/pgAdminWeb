//! The SQL editor: reading what was typed (`script`) and running it on a connection of its own (`session`), and
//! reading the script files that are imported (`file`).

mod completion;
mod editable;
mod file;
mod lex;
mod script;
mod session;

pub use completion::{Completion, CompletionTable, completion};
pub use editable::Editable;
pub use file::{Unit, units};
pub use script::{Effect, Risk, Statement, redact, split};
pub use session::{
    CellChange, Changed, DEFAULT_ROWS, EditorSession, Explanation, Limits, MAX_ROWS, MAX_SCRIPT, Report, ResultColumn,
    StatementResult, TransactionState,
};
