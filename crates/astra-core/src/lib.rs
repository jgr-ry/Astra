//! ASTRA Core — everything that does not need a window or a Windows API.
//!
//! The core owns configuration, the event bus, shared state, localisation and the
//! pure logic of the bodies (Bubble placement, snapping, springs). The Tauri app
//! and the Windows platform layer sit on top of it; the UI never talks to it
//! directly, only through the app's commands and presentation events.

pub mod aap;
pub mod actions;
pub mod agent_hooks;
pub mod agents;
pub mod ai;
pub mod ai_providers;
pub mod airpods;
pub mod airpods_ear;
pub mod airpods_left;
pub mod airpods_switch;
pub mod app_logo;
pub mod apple_music;
pub mod archive;
pub mod automations;
pub mod away;
pub mod backup;
pub mod bubble;
pub mod bus;
pub mod calc;
pub mod calendar;
pub mod call_controls;
pub mod calls;
pub mod chat;
pub mod config;
pub mod connect;
pub mod contacts;
pub mod dav_xml;
pub mod dev;
pub mod device_battery;
pub mod diff;
pub mod files;
pub mod geometry;
pub mod hearing;
pub mod i18n;
pub mod icloud;
pub mod integrations;
pub mod iphone;
pub mod iphone_sync;
pub mod library;
pub mod live;
pub mod lyrics;
pub mod media;
pub mod motion;
pub mod notif_ai;
pub mod otp;
pub mod palette;
pub mod parcels;
pub mod personality;
pub mod phone;
pub mod phone_link;
pub mod presentation;
pub mod printer;
pub mod proximity;
pub mod qr;
pub mod recent;
pub mod recording;
pub mod redact;
pub mod reminders;
pub mod remote;
pub mod screen_time;
pub mod screenshot;
pub mod shortcuts;
pub mod shots;
pub mod siri;
pub mod smart_home;
pub mod sound_file;
pub mod state;
pub mod steam;
pub mod timer;
pub mod tokens;
pub mod upload;
pub mod voice;
pub mod wallpaper;
pub mod watching;
pub mod weather;
pub mod webpush;
pub mod welcome;
pub mod whatsnew;
pub mod x509;

pub use bus::{Bus, Event, Source};
pub use state::StateStore;
