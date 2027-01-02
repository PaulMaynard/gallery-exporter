use std::{borrow::Cow, path::Path};

use iced::Task;
use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::{Error, Message, PickerMessage};

#[derive(Serialize, Deserialize, Default)]
struct Settings<'a> {
    template_file: Option<Cow<'a, Path>>,
    images_folder: Option<Cow<'a, Path>>,
}
const SETTINGS_FILE: &str = "settings.toml";

pub fn load_settings() -> Task<Message> {
    Task::future(async move {
        let settings = if fs::try_exists(SETTINGS_FILE)
            .await
            .is_ok_and(|exists| exists)
        {
            let settings = fs::read_to_string(SETTINGS_FILE).await?;
            toml::from_str(&settings)?
        } else {
            Settings::default()
        };
        Ok(settings)
    })
    .then(|res: Result<Settings, Error>| match res {
        Ok(settings) => Task::batch([
            if let Some(path) = settings.template_file {
                Task::done(Message::TemplateFile(PickerMessage::PickedFile(
                    path.into_owned(),
                )))
            } else {
                Task::none()
            },
            if let Some(path) = settings.images_folder {
                Task::done(Message::ImagesDir(PickerMessage::PickedFile(
                    path.into_owned(),
                )))
            } else {
                Task::none()
            },
        ]),
        Err(e) => Task::done(Message::ReportError(e.to_string())),
    })
}

pub fn save_settings(template_file: Option<&Path>, images_dir: Option<&Path>) -> Task<Message> {
    let settings = Settings {
        template_file: template_file.map(Cow::from),
        images_folder: images_dir.map(Cow::from),
    };
    let settings = match toml::to_string(&settings) {
        Ok(settings) => settings,
        Err(err) => return Task::done(Message::ReportError(err.to_string())),
    };
    Task::future(fs::write(SETTINGS_FILE, settings)).then(|res| match res {
        Ok(_) => Task::none(),
        Err(e) => Task::done(Message::ReportError(e.to_string())),
    })
}
