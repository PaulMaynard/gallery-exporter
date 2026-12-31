use std::{fs, path::PathBuf, sync::Arc, thread};

use egui::{DroppedFileHandle, Ui, WidgetText, mutex::Mutex};
use minijinja::{Environment, Value};
use rfd::FileDialog;

fn main() -> eframe::Result {
    env_logger::init(); // Log to stderr (if you run with `RUST_LOG=debug`).

    // Environment to hold templates
    let env = Arc::new(Mutex::new(Environment::new()));

    // Application state:
    let template_file: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    // Arc::new(Mutex::new(Some(PathBuf::from("sample/template.html"))));
    let images_dir: Arc<Mutex<Option<PathBuf>>> =
        Arc::new(Mutex::new(Some(PathBuf::from("sample/images"))));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([320.0, 240.0]),
        ..Default::default()
    };
    // This fuunction runs once every tick, so nothing in here can hold it up.
    eframe::run_ui_native("Template generator", options, move |ui, _frame| {
        egui::CentralPanel::default().show(ui, |ui| {
            file_selector(ui, "Template file: ", &template_file, || {
                FileDialog::new()
                    .add_filter("html", &["html"])
                    .set_directory(".")
                    .pick_file()
            });
            file_selector(ui, "Images folder: ", &images_dir, || {
                FileDialog::new().set_directory(".").pick_folder()
            });
            if ui.button("export").clicked() {
                let template_file = template_file.clone();
                let images_dir = images_dir.clone();
                let env = env.clone();
                thread::spawn(move || {
                    let template = fs::read_to_string(template_file.lock().as_ref().unwrap())
                        .expect("file not found");

                    let images: Vec<_> = fs::read_dir(images_dir.lock().as_ref().unwrap())
                        .expect("images not found")
                        .map(|file| {
                            let file = file.unwrap();
                            Value::from_pairs([
                                ("file", file.file_name().display().to_string()),
                                (
                                    "name",
                                    file.path().file_prefix().unwrap().display().to_string(),
                                ),
                            ])
                        })
                        .collect();

                    dbg!(&images);

                    let rendered = env
                        .lock()
                        .render_str(&template, Value::from_pairs([("images", images)]))
                        .unwrap();
                    let dir = images_dir
                        .lock()
                        .as_ref()
                        .unwrap()
                        .parent()
                        .unwrap()
                        .to_owned();

                    let out_file = FileDialog::new()
                        .add_filter("html", &["html"])
                        .set_file_name("index.html")
                        .set_directory(dir)
                        .save_file();

                    if let Some(out_file) = out_file {
                        fs::write(out_file, rendered).unwrap()
                    }
                });
            }
        });
    })
}

fn file_selector(
    ui: &mut Ui,
    label: impl Into<WidgetText>,
    file_handle: &Arc<Mutex<Option<PathBuf>>>,
    pick: impl FnOnce() -> Option<PathBuf> + Send + 'static,
) {
    ui.horizontal(|ui| {
        ui.input(|i| {
            if !i.raw.dropped_files.is_empty() {
                dbg!(&i.raw.dropped_files);
            }
        });
        let template_label = ui.label(label);
        if ui.button("Choose").labelled_by(template_label.id).clicked() {
            let file_handle = file_handle.clone();
            // Run the file picker on a separate thread so it doesn't freeze the ui
            thread::spawn(move || {
                let Some(file) = pick() else {
                    return;
                };
                *file_handle.lock() = Some(file);
            });
        }
        if let Some(file) = file_handle.lock().as_ref() {
            ui.label(file.file_name().expect("user error").to_string_lossy());
        } else {
            ui.label("no file");
        }
    });
}
