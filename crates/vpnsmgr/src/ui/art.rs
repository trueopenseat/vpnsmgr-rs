//! Drawing the official manager's icons and pictures, when the user wants
//! them (the "Show icons and pictures" setting).

use crate::art::Art;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(true);

/// Whether icons and pictures are shown.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set(show: bool) {
    ON.store(show, Ordering::Relaxed);
}

thread_local! {
    static CACHE: RefCell<HashMap<Art, Arc<Image>>> = RefCell::new(HashMap::new());
}

fn image(a: Art) -> Arc<Image> {
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(a)
            .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Png, a.png().to_vec())))
            .clone()
    })
}

/// The picture's size in pixels, from its PNG header.
pub fn size_of(a: Art) -> (f32, f32) {
    let b = a.png();
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as f32;
    (n(16), n(20))
}

/// A square icon, or nothing when pictures are off.
pub fn icon(a: Art, size: f32) -> Option<AnyElement> {
    on().then(|| img(image(a)).flex_none().size(px(size)).into_any_element())
}

/// A picture at its own size, at most `max_w` wide, or nothing when off.
pub fn picture(a: Art, max_w: f32) -> Option<AnyElement> {
    on().then(|| {
        let (w, h) = size_of(a);
        let scale = (max_w / w).min(1.0);
        img(image(a))
            .flex_none()
            .w(px(w * scale))
            .h(px(h * scale))
            .into_any_element()
    })
}

/// A dialog's content with one of the official pictures above it.
pub struct WithPicture(pub Art, pub AnyView);

impl Render for WithPicture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::component::v_flex()
            .gap_3()
            .children(picture(self.0, 520.))
            .child(self.1.clone())
    }
}

/// `content` with `pic` above it.
pub fn with_picture(pic: Art, content: AnyView, cx: &mut App) -> AnyView {
    cx.new(|_| WithPicture(pic, content)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[std::prelude::v1::test]
    fn sizes_come_from_the_png() {
        assert_eq!(size_of(Art::Hub), (48.0, 48.0));
        assert_eq!(size_of(Art::ManagerLogo), (486.0, 74.0));
    }
}
