//! Callback registration split by product workflow.

mod keyboard;
mod navigation;
mod outbound;
mod page_chrome;
mod product;
mod profiles;
mod runtime;
mod settings;
mod workbench;

use crate::surface::workbenches::Workbenches;
use crate::{AppWindow, SurfaceSnapshot, WorkerRequest};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub(super) fn register_callbacks(
    window: &AppWindow,
    requests: Sender<WorkerRequest>,
    latest: Arc<Mutex<Option<SurfaceSnapshot>>>,
    workbenches: Arc<Workbenches>,
) {
    page_chrome::register(window);
    keyboard::register(window);
    navigation::register(
        window,
        requests.clone(),
        Arc::clone(&latest),
        Arc::clone(&workbenches),
    );
    profiles::register(window, requests.clone(), Arc::clone(&latest));
    runtime::register(window, requests.clone(), Arc::clone(&latest));
    outbound::register(window, requests.clone(), Arc::clone(&latest));
    settings::register(window, requests.clone(), Arc::clone(&latest));
    product::register(window, requests.clone(), Arc::clone(&latest));
    workbench::register(window, requests, latest, workbenches);
}
