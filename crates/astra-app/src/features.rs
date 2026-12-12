//! Settings › Features: each part of ASTRA can be switched off, and off means
//! off — its service stops (no polling, no network, no listeners) and its view
//! leaves the drop. Switching back on starts it again, live.

use std::sync::Arc;

use astra_core::config::FeaturesConfig;
use tauri::AppHandle;

use crate::AppCore;

pub fn apply(app: &AppHandle, core: &Arc<AppCore>, previous: &FeaturesConfig, next: &FeaturesConfig) {
    if previous.media != next.media {
        if next.media {
            crate::media::start(app, core.clone());
        } else {
            crate::media::stop(app);
        }
    }
    if previous.lyrics != next.lyrics {
        crate::lyrics::set_enabled(app, core, next.lyrics);
    }
    if previous.watching != next.watching || previous.media != next.media {
        crate::watching::apply(app, core);
    }
    if previous.agents != next.agents {
        crate::agents::set_enabled(next.agents);
    }
    if previous.chat != next.chat && !next.chat {
        crate::chat::stop();
    }
    // Selected text kept to act on goes with what acts on it.
    if !(next.selection && next.chat && next.palette) {
        crate::selection::forget_all();
    }
    if (previous.away || previous.morning) != (next.away || next.morning) {
        if next.away || next.morning {
            crate::away::start(app, core);
        } else {
            crate::away::stop();
        }
    }
    if previous.printer != next.printer {
        if next.printer {
            crate::printer::start(app, core);
        } else {
            crate::printer::stop(app);
        }
    }
    if previous.screen_time != next.screen_time {
        if next.screen_time {
            crate::screen_time::start(core);
        } else {
            crate::screen_time::stop();
        }
    }
    if previous.steam != next.steam {
        if next.steam {
            crate::steam::start(app, core);
        } else {
            crate::steam::stop(app);
        }
    }
    if previous.in_use != next.in_use {
        if next.in_use {
            crate::in_use::start(app, core);
        } else {
            crate::in_use::stop(app);
        }
    }
    if previous.dictation != next.dictation {
        if !next.dictation {
            crate::dictation::stop_all();
        }
        crate::dictation::status_changed(app, core);
    }
    if previous.wake_word != next.wake_word {
        if next.wake_word {
            crate::voice::apply(app, core);
        } else {
            crate::voice::stop_all(app, core);
        }
    }
    if previous.screen_look != next.screen_look {
        crate::input::apply(app, core);
    }
    if previous.integrations != next.integrations {
        crate::integrations::refresh_all();
        crate::live::refresh_all();
    }
    if previous.clipboard != next.clipboard
        || previous.palette != next.palette
        || previous.selection != next.selection
        || previous.chat != next.chat
    {
        crate::input::apply(app, core);
    }
    if previous.automations != next.automations {
        crate::automations::rules_changed();
    }
    if previous.notifications != next.notifications {
        crate::notifications::set_enabled(app, core, next.notifications);
    }
    if previous.screenshots != next.screenshots || previous.downloads != next.downloads {
        crate::recent::apply(app, core);
    }
    // Screenshots on the clipboard are read only with their actions on.
    if previous.screenshots != next.screenshots {
        crate::input::apply(app, core);
    }
    if previous.record != next.record {
        crate::record::apply(app, core);
    }
    if previous.phone != next.phone {
        crate::phone::apply(app, core);
    }
    if previous.airpods != next.airpods {
        crate::airpods::apply(app, core);
    }
    if previous.shortcuts != next.shortcuts || previous.remote != next.remote {
        crate::shortcuts::apply(app, core);
    }
    if previous.smart_home != next.smart_home {
        crate::smart_home::refresh();
    }
    if previous.presentation != next.presentation {
        if next.presentation {
            crate::presentation::start(app, core);
        } else {
            crate::presentation::stop();
        }
    }
    tracing::info!(target: "core", ?next, "features");
}
