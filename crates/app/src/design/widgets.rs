//! Small widgets used by more than one feature.
use gpui_kit::*;

use crate::shared::backend::{avatar_path, Person};

pub(crate) fn avatar(person: &Person, size: f32) -> AnyElement {
    let file = person
        .avatar
        .as_deref()
        .and_then(avatar_path)
        .filter(|p| p.exists());
    match file {
        Some(path) => img(path)
            .flex_none()
            .size(px(size))
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(size))
            .rounded_full()
            .bg(rgba(0x80808055))
            .text_size(px(size * 0.4))
            .child(
                person
                    .name
                    .chars()
                    .take(1)
                    .collect::<String>()
                    .to_uppercase(),
            )
            .into_any_element(),
    }
}
