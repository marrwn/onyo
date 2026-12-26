use super::*;

impl TimerView {
    /// Re-process the wallpaper in the background if image or blur changed.
    pub(super) fn refresh_wallpaper(&mut self, cx: &mut Context<Self>) {
        // A host's wallpaper, when chosen, stands in for mine.
        let shared = self.room.as_ref().and_then(|r| r.wallpaper.clone());
        let key = shared.or_else(|| {
            let bg = &self.settings.read(cx).settings.background;
            match (bg.kind, &bg.image_path) {
                (BackgroundKind::Image, Some(path)) => Some((path.clone(), bg.blur)),
                _ => None,
            }
        });
        if key == self.wallpaper_key {
            return;
        }
        self.wallpaper_key = key.clone();
        let Some((source, blur)) = key.clone() else {
            self.wallpaper = None;
            self.frost = None;
            self.frost_img = None;
            *self.frost_crop.borrow_mut() = None;
            return;
        };

        let job = cx.background_executor().spawn(async move {
            // Made first, so the chosen blur wins if both share a file.
            let frost = wallpaper::prepare(source.as_ref(), 40).ok();
            let frost_img = frost.as_deref().and_then(wallpaper::load_bgra);
            wallpaper::prepare(source.as_ref(), blur).map(|path| {
                let color = wallpaper::dominant(&path);
                (path, color, frost, frost_img)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |view, cx| {
                // Ignore results that a newer choice has replaced.
                if view.wallpaper_key != key {
                    return;
                }
                match result {
                    Ok((path, color, frost, frost_img)) => {
                        view.frost = frost;
                        view.frost_img = frost_img;
                        *view.frost_crop.borrow_mut() = None;
                        view.wallpaper = Some(path);
                        view.settings.update(cx, |model, cx| {
                            model.wallpaper_color = color;
                            cx.notify();
                        });
                    }
                    Err(e) => {
                        eprintln!("wallpaper: {e}");
                        view.wallpaper = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
