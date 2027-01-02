#![windows_subsystem = "windows"]
use serde_json::{json, Value};
use std::{
    ptr::{null, null_mut},
    sync::mpsc::*,
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus as gp},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
mod cache;
mod diagnostics;
mod focus;
mod player;
mod progress_sync;
mod server;
use server::*;
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
use fynvi_core::{num, txt, Page, Res, Section};
mod glass;
mod paint;
mod settings;
mod style;
use paint::*;
mod ui;
use ui::*;
mod frame_clock;
mod native;
mod reader;
mod runtime;
mod scale;
mod update;
mod window;
fn main() {
    if update::launch().is_some() {
        return;
    }
    diagnostics::install();
    unsafe { window::launch() }
    player::drain_on_exit();
    timing::mark("exit", 0);
}
mod activity;
#[cfg(test)]
mod audit;
#[cfg(test)]
mod check;
mod cinema;
mod context;
mod deck;
mod desktop;
mod hub;
mod preview;
mod services;
mod session;
mod timing;
mod transport;
mod web;
