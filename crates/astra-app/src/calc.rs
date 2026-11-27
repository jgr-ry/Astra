//! The palette's calculator (astra-core `calc`): the page sends what was
//! typed and gets what it comes to; copying the result is done here, from
//! Rust's own reading of the same sum (the page never writes on the
//! clipboard by itself).

use astra_core::calc::{self, Answer};
use tauri::AppHandle;

/// What `text` comes to, when it is a sum or a unit conversion.
#[tauri::command]
pub fn calc_eval(text: String) -> Option<Answer> {
    calc::evaluate(&text)
}

/// Copies what `text` comes to (with a decimal comma when asked: the
/// interface's language uses one). False when it is no sum.
#[tauri::command]
pub async fn calc_copy(app: AppHandle, text: String, decimal_comma: bool) -> Result<bool, String> {
    let Some(a) = calc::evaluate(&text) else {
        return Ok(false);
    };
    crate::input::write_text(&app, calc::format_answer(&a, decimal_comma)).await
}
