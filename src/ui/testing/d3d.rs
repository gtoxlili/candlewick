//! A Windows session uses a single D3D11 device. GPUI's test
//! platform calls the renderer factory per window, but gpui-fast installs
//! the dynamic texture backend on the first device. Keep all submitted
//! scenes, sprite atlases and price textures on that same device.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui_kit::{
    DevicePixels, PlatformAtlas, PlatformHeadlessRenderer, Result, Scene, Size, platform,
};
use image::RgbaImage;

#[derive(Clone)]
struct SharedTarget(Rc<RefCell<Box<dyn PlatformHeadlessRenderer>>>);

impl PlatformHeadlessRenderer for SharedTarget {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
    ) -> Result<RgbaImage> {
        self.0.borrow_mut().render_scene_to_image(scene, size)
    }

    fn render_scene(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
        self.0.borrow_mut().render_scene(scene, size)
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.0.borrow().sprite_atlas()
    }
}

pub(super) fn factory() -> impl Fn() -> Result<Option<Box<dyn PlatformHeadlessRenderer>>> {
    let renderer = platform::current_headless_renderer()
        .expect("offscreen D3D11 renderer")
        .expect("Windows needs GPUI Fast with headless-renderer");
    let target = SharedTarget(Rc::new(RefCell::new(renderer)));
    move || Ok(Some(Box::new(target.clone())))
}
