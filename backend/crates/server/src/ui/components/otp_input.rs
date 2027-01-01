use maud::{Markup, html};

use crate::static_assets::asset_route;

/// Renders a hidden `code` field backed by a row of single-digit boxes, plus
/// the script that keeps them in sync. The boxes narrow where the row is
/// wider than the page: eight of them are, on a phone. `form_id` must be the id of the
/// enclosing `<form>` and must be unique on the page.
pub fn otp_code_input(digits: usize) -> Markup {
    let digit_class = "digit_input".to_string();

    html! {
        input type="hidden" name="otp_code" id="otp_code" {}
        div class="flex items-center justify-center gap-2" {
            @for i in 0..digits {
                input
                type="text"
                inputmode="numeric"
                pattern="[0-9]*"
                maxlength="1"
                autocomplete="one-time-code"
                data-mfa-digit=(i)
                class=(format!("{digit_class} h-12 w-10 min-w-0 rounded-lg border border-line-strong bg-surface-muted text-center text-xl font-semibold text-ink focus:border-primary focus:outline-none focus:ring-primary")) {}
            }
        }
        script src=(asset_route("js/otp_code.js")) {}
    }
}
