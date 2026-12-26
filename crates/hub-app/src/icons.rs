//! The icons of the apps on their cards.

use egui::{ColorImage, Context, Id, TextureHandle, TextureOptions};
use hub_core::catalog::AppId;

/// The icon file of `id` (a PNG).
fn file(id: AppId) -> &'static [u8] {
    match id {
        AppId::Ungine => include_bytes!("../assets/apps/ungine.png"),
        AppId::Musiton => include_bytes!("../assets/apps/musiton.png"),
        AppId::Ambiton => include_bytes!("../assets/apps/ambiton.png"),
        AppId::Soundify => include_bytes!("../assets/apps/soundify.png"),
        AppId::Timesaver => include_bytes!("../assets/apps/timesaver.png"),
        AppId::Knowlify => include_bytes!("../assets/apps/knowlify.png"),
        AppId::SysMon => include_bytes!("../assets/apps/sysmon.png"),
        AppId::Vaultiton => include_bytes!("../assets/apps/vaultiton.png"),
        AppId::Hub => include_bytes!("../assets/icon-256.png"),
    }
}

/// The picture of `id`; `None` if its file is damaged.
fn picture(id: AppId) -> Option<ColorImage> {
    let icon = eframe::icon_data::from_png_bytes(file(id)).ok()?;
    let size = [icon.width as usize, icon.height as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &icon.rgba))
}

/// The icon of `id`, read from its file only the first time.
pub fn icon(ctx: &Context, id: AppId) -> Option<TextureHandle> {
    let place = Id::unique(("app icon", id.key()));
    if let Some(known) = ctx.data(|d| d.get_temp(place)) {
        return Some(known);
    }
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    let icon = ctx.load_texture(id.key(), picture(id)?, options);
    ctx.data_mut(|d| d.insert_temp(place, icon.clone()));
    Some(icon)
}

#[cfg(test)]
mod tests {
    use hub_core::catalog::{catalog, HUB};

    use super::*;

    #[test]
    fn every_app_has_an_icon() {
        for app in catalog().iter().chain([&HUB]) {
            assert!(picture(app.id).is_some(), "{}", app.name);
        }
    }
}
