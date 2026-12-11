use laravel::inertia;
use serde_json::json;

/// A message the next page shows as a toast. Flash data doesn't come back when the user navigates with the browser's back button.
pub fn success(message: &str) -> laravel::Result<()> {
    inertia::flash("toast", json!({ "kind": "success", "message": message }))
}

pub fn error(message: &str) -> laravel::Result<()> {
    inertia::flash("toast", json!({ "kind": "error", "message": message }))
}
