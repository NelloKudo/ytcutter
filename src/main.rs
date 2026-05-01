mod app;
mod trim_bar;
mod utils;

use gtk4::prelude::*;
use gtk4::Application;

const APP_ID: &str = "com.ytcutter.app";

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(app::build_ui);
    app.run()
}
